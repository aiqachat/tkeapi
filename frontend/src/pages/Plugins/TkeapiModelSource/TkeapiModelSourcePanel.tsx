/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  App,
  Button,
  Checkbox,
  Dropdown,
  Empty,
  Grid,
  Input,
  Modal,
  Popconfirm,
  Popover,
  Progress,
  Segmented,
  Select,
  Space,
  Spin,
  Table,
  Tag,
  Tooltip,
  Typography,
} from 'antd';
import MobileCardList, {
  CardActions,
  CardRow,
  MobileCard,
} from '../../../components/MobileCardList';
import { listPagination, useListPager } from '../../../components/ListPagination';
import type { ColumnsType } from 'antd/es/table';
import {
  ApiOutlined,
  AppstoreOutlined,
  CheckCircleOutlined,
  ClockCircleOutlined,
  CloseCircleOutlined,
  CloudSyncOutlined,
  CloudUploadOutlined,
  CopyOutlined,
  DeleteOutlined,
  DollarOutlined,
  DownOutlined,
  EditOutlined,
  ExclamationCircleOutlined,
  EyeOutlined,
  FilterFilled,
  FilterOutlined,
  HistoryOutlined,
  InfoCircleOutlined,
  KeyOutlined,
  LockOutlined,
  PauseCircleOutlined,
  PlusOutlined,
  RiseOutlined,
  SafetyOutlined,
  SearchOutlined,
  ShopOutlined,
  StopOutlined,
  SwapOutlined,
  SyncOutlined,
  TeamOutlined,
  UndoOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { copyToClipboard } from '../../../utils/clipboard';
import { resolveCurrencySymbol, resolveSiteCurrency } from '../../../utils/currency';
import useSettingsStore from '../../../store/settings';
import { useThemeStore } from '../../../store/theme';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { formatRate as formatDiscountRate } from '../../../utils/timeMultipliers';
import {
  parseDiscountScheduleSlots,
  parseRemoteModelBilling,
  resolveUpstreamDiscountProfile,
  type RemoteModelDiscounts,
} from './billingPricing';
import PublishModelModal, {
  type LocalClassificationsBundle,
  type RemoteModelItem,
  type SourceModelBinding,
} from './PublishModelModal';
import ModelInspectModal from './ModelInspectModal';
import CopyToLocalModal from './CopyToLocalModal';
import SourceEditModal from './SourceEditModal';
import {
  DisableMirrorModal,
  MirrorManageDrawer,
} from './MirrorControlModal';
import {
  accessGroupNames,
  BINDING_ACCESS_SEGMENT_OPTIONS,
  buildUserLevelSelectOptions,
  createShadcnUiTokens,
  formatAutoSyncInterval,
  formatDiscount,
  formatMirrorAction,
  formatMirrorPhase,
  formatMoney,
  getAccessGroupsEmptyWarning,
  hasPositiveCreditLimit,
  isAutoRaiseBothEffective,
  isFormulaMarkupMode,
  isModelAllowedByToken,
  isPriceSyncMarkupMode,
  normalizeModelAutoSyncMinutes,
  PRICE_GUARD_LABELS,
  renderCompactPriceList,
  renderDiscountSchedulePopover,
  renderPriceEntriesPopover,
  resolveBindingDirectAccessState,
  statusDotColor,
  type ActiveMirrorInfo,
  type AutoRaiseBothMode,
  type BindingAccessMode,
  type DetailTab,
  type MirrorJobView,
  type MirrorStatusResponse,
  type PriceCurrencyFormatOptions,
  type RemotePriceHistoryItem,
  type SaleFilter,
  type TkeapiModelSource,
  type UserLevelOption,
} from './shared';

const { Text } = Typography;

const isIssueBinding = (b?: SourceModelBinding) =>
  Boolean(b && (b.cost_inverted === 1 || b.remote_missing === 1 || b.effective_access_mode === -1));

const SOURCE_SYNC_TONES: Record<
  string,
  { label: string; rgb: string; bgA: [number, number]; bdA: [number, number]; fg: [string, string] }
> = {
  ok: { label: '同步正常', rgb: '16, 185, 129', bgA: [0.16, 0.12], bdA: [0.32, 0.28], fg: ['#34d399', '#047857'] },
  partial: { label: '部分同步', rgb: '245, 158, 11', bgA: [0.16, 0.12], bdA: [0.32, 0.3], fg: ['#fbbf24', '#b45309'] },
  error: { label: '同步失败', rgb: '239, 68, 68', bgA: [0.16, 0.1], bdA: [0.32, 0.26], fg: ['#f87171', '#dc2626'] },
};

interface DeleteSourcePreview {
  source_id: number;
  source_name: string;
  total_bindings: number;
  shared_models_count: number;
  orphan_models: Array<{
    local_model_id: number;
    local_mid: string;
    model_id: string;
    name: string;
    is_listed: number;
    from_library: boolean;
  }>;
  running_async_tasks: number;
  external_config_refs: number;
  has_remote_llm_token: boolean;
  mirror_enabled?: boolean;
}

type LocalClassFilterValue = number | 'unset' | null;

interface LocalClassFilterOption<T extends number | string = number | 'unset'> {
  value: T;
  label: string;
  count: number;
}

const getBindingAccessBucketKey = (b: SourceModelBinding): string => {
  const mode = b.effective_access_mode ?? 0;
  if (mode === -1) return 'broken';
  if (mode === 1) return `allow:${(b.effective_user_groups || []).join(',')}`;
  if (mode === 2) return `exclude:${(b.effective_exclude_user_groups || []).join(',')}`;
  return 'all';
};

const matchesLocalClassFilter = (
  id: number | null | undefined,
  filter: LocalClassFilterValue,
): boolean => {
  if (filter === null) return true;
  if (filter === 'unset') return id === null || id === undefined;
  return id === filter;
};

/** 汇总本站官方服务商/模型类型筛选项（交叉统计已绑定数量，有数据的排前，并保留未设置与字典兜底项） */
const buildLocalClassOptions = (
  catalog: LocalClassificationsBundle['providers'],
  bindings: SourceModelBinding[],
  getId: (b: SourceModelBinding) => number | null | undefined,
  getName: (b: SourceModelBinding) => string,
  matchesPeer: (b: SourceModelBinding) => boolean,
  selected: LocalClassFilterValue,
): LocalClassFilterOption[] => {
  const counts = new Map<number, number>();
  const fallbackNames = new Map<number, string>();
  let unsetCount = 0;
  for (const b of bindings) {
    if (!matchesPeer(b)) continue;
    const id = getId(b);
    if (id === null || id === undefined) {
      unsetCount += 1;
      continue;
    }
    counts.set(id, (counts.get(id) || 0) + 1);
    const name = getName(b).trim();
    if (name && !fallbackNames.has(id)) fallbackNames.set(id, name);
  }

  const seen = new Set<number>();
  const rows: Array<LocalClassFilterOption & { order: number }> = [];
  catalog.forEach((item, idx) => {
    seen.add(item.id);
    rows.push({
      value: item.id,
      label: item.name,
      count: counts.get(item.id) || 0,
      order: idx,
    });
  });
  counts.forEach((count, id) => {
    if (seen.has(id)) return;
    const label = fallbackNames.get(id) || `#${id}`;
    rows.push({ value: id, label, count, order: 100000 + id });
  });

  const nonEmpty = rows
    .filter((r) => r.count > 0)
    .sort((a, b) => b.count - a.count || a.order - b.order);
  const empty = rows.filter((r) => r.count === 0).sort((a, b) => a.order - b.order);

  const result: LocalClassFilterOption[] = nonEmpty.map(({ order: _o, ...opt }) => opt);
  if (unsetCount > 0 || selected === 'unset') {
    result.push({ value: 'unset', label: '未设置', count: unsetCount });
  }
  for (const { order: _o, ...opt } of empty) {
    result.push(opt);
  }
  return result;
};

const TkeapiModelSourcePanel: React.FC = () => {
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { message } = App.useApp();
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs);

  const { settings } = useSettingsStore();
  const storeSiteCurrency = useMemo(() => resolveSiteCurrency(settings), [settings]);
  const [sources, setSources] = useState<TkeapiModelSource[]>([]);
  const [siteCurrencyCode, setSiteCurrencyCode] = useState('');
  const [siteCurrencySymbol, setSiteCurrencySymbol] = useState('');
  const [selectedSourceId, setSelectedSourceId] = useState<number | null>(null);
  const [loadingList, setLoadingList] = useState(true);
  const [syncingAll, setSyncingAll] = useState(false);
  const [syncingActive, setSyncingActive] = useState(false);
  const [refreshingModelKeys, setRefreshingModelKeys] = useState<Set<string>>(() => new Set());

  // Selected source models & resale bindings state (inline full-page view)
  const [models, setModels] = useState<RemoteModelItem[]>([]);
  const [bindings, setBindings] = useState<SourceModelBinding[]>([]);
  const [localClassifications, setLocalClassifications] = useState<LocalClassificationsBundle>({
    providers: [],
    api_providers: [],
    types: [],
  });
  const [userLevels, setUserLevels] = useState<UserLevelOption[]>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [detailTab, setDetailTab] = useState<DetailTab>('models');
  const [modelKeyword, setModelKeyword] = useState('');
  const [modelProvider, setModelProvider] = useState('all');
  const [modelCategory, setModelCategory] = useState('all');
  const [saleFilter, setSaleFilter] = useState<SaleFilter>('all');
  const [onlyCustomDiscount, setOnlyCustomDiscount] = useState(false);
  const [priceCurrencyMode, setPriceCurrencyMode] = useState<'site' | 'source'>('site');
  const [localProviderFilter, setLocalProviderFilter] = useState<LocalClassFilterValue>(null);
  const [localTypeFilter, setLocalTypeFilter] = useState<LocalClassFilterValue>(null);
  const [accessBucketFilter, setAccessBucketFilter] = useState<string | null>(null);
  const [selectedModelKeys, setSelectedModelKeys] = useState<React.Key[]>([]);
  const modelsPager = useListPager(20);

  // Publish / pricing modal state
  const [publishModalOpen, setPublishModalOpen] = useState(false);
  const [publishModalMode, setPublishModalMode] = useState<'publish' | 'pricing'>('publish');
  const [publishTargetModels, setPublishTargetModels] = useState<RemoteModelItem[]>([]);
  const [unpublishing, setUnpublishing] = useState(false);
  const [batchToggling, setBatchToggling] = useState(false);
  const [batchUserGroupModalOpen, setBatchUserGroupModalOpen] = useState(false);
  const [batchUserGroupMode, setBatchUserGroupMode] = useState<BindingAccessMode>(3);
  const [batchUserGroupIds, setBatchUserGroupIds] = useState<string[]>([]);
  const [batchUserGroupSaving, setBatchUserGroupSaving] = useState(false);

  // Selected source price history state (inline tab)
  const [historyModelKey, setHistoryModelKey] = useState('');
  const [historyChangeType, setHistoryChangeType] = useState('all');
  const [historyItems, setHistoryItems] = useState<RemotePriceHistoryItem[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyLoadedForId, setHistoryLoadedForId] = useState<number | null>(null);
  const [inspectModel, setInspectModel] = useState<RemoteModelItem | null>(null);
  const [copyLocalModel, setCopyLocalModel] = useState<RemoteModelItem | null>(null);

  // Delete source confirm modal state (with impact preview & running task gate)
  const [deleteTarget, setDeleteTarget] = useState<TkeapiModelSource | null>(null);
  const [deletePreview, setDeletePreview] = useState<DeleteSourcePreview | null>(null);
  const [deletePreviewLoading, setDeletePreviewLoading] = useState(false);
  const [forceDeleteRunningTasks, setForceDeleteRunningTasks] = useState(false);
  const [revokeRemoteToken, setRevokeRemoteToken] = useState(false);
  const [deletingSource, setDeletingSource] = useState(false);

  // Bind / Edit modal state
  const [modalOpen, setModalOpen] = useState(false);
  const [editingSource, setEditingSource] = useState<TkeapiModelSource | null>(null);
  const [riskExpanded, setRiskExpanded] = useState(false);

  // Origin Mirror (源站镜像) state
  const [activeMirror, setActiveMirror] = useState<ActiveMirrorInfo | null>(null);
  const [activeMirrorJob, setActiveMirrorJob] = useState<MirrorJobView | null>(null);
  const [lastFinishedMirrorJob, setLastFinishedMirrorJob] = useState<MirrorJobView | null>(null);
  const [disableMirrorOpen, setDisableMirrorOpen] = useState(false);
  const [mirrorDrawerOpen, setMirrorDrawerOpen] = useState(false);
  const [togglingExcluded, setTogglingExcluded] = useState(false);

  const modelsReqSeq = useRef(0);
  const historyReqSeq = useRef(0);
  const deletePreviewReqSeq = useRef(0);
  const activeSourceIdRef = useRef<number | null>(null);
  const modelsSectionRef = useRef<HTMLDivElement | null>(null);

  const selectedSource = useMemo(
    () => sources.find((s) => s.id === selectedSourceId) || sources[0] || null,
    [sources, selectedSourceId],
  );
  activeSourceIdRef.current = selectedSource?.id ?? null;

  const buildModelRefreshKey = (sourceId: number | undefined, m: RemoteModelItem): string =>
    `${sourceId ?? 0}:${m.mid || m.model_id}`;

  const matchSameRemoteModel = (a: RemoteModelItem, b: RemoteModelItem): boolean => {
    if (a.mid && b.mid) {
      return a.mid.trim().toLowerCase() === b.mid.trim().toLowerCase();
    }
    return a.model_id.trim().toLowerCase() === b.model_id.trim().toLowerCase();
  };

  const bindingsMap = useMemo(() => {
    const map = new Map<string, SourceModelBinding>();
    for (const b of bindings) {
      if (b.remote_mid) map.set(b.remote_mid, b);
    }
    return map;
  }, [bindings]);

  const snapshotByMid = useMemo(() => {
    const map = new Map<string, RemoteModelItem>();
    for (const m of models) {
      if (m.mid) map.set(m.mid, m);
    }
    return map;
  }, [models]);

  type MissingReason = 'delisted' | 'billing_invalid' | 'whitelist';

  const resolveMissingReason = useCallback(
    (b: SourceModelBinding): MissingReason => {
      const remote = b.remote_mid ? snapshotByMid.get(b.remote_mid) : undefined;
      if (!remote) return 'delisted';
      if (remote.billing_invalid) return 'billing_invalid';
      if (!isModelAllowedByToken(selectedSource?.llm_token_allowed_models, remote.model_id)) {
        return 'whitelist';
      }
      return 'delisted';
    },
    [snapshotByMid, selectedSource?.llm_token_allowed_models],
  );

  const MISSING_REASON_META: Record<
    MissingReason,
    { label: string; shortLabel: string; tip: string }
  > = {
    delisted: {
      label: '上游已下架',
      shortLabel: '上游已下架',
      tip: '该模型已从上游站点下架或移除，系统已自动停止转发；如不再售卖请点击移除，若上游恢复上架刷新即可恢复',
    },
    whitelist: {
      label: '密钥未授权',
      shortLabel: '不在白名单',
      tip: '当前调用密钥未授权该模型，已自动停止转发；请到源站「令牌管理」放行模型后刷新，或点击移除',
    },
    billing_invalid: {
      label: '上游计费无效',
      shortLabel: '计费无效',
      tip: '上游站点未给该模型配置有效计费规则，已自动停止转发；待上游修复后刷新可恢复，或点击移除',
    },
  };

  // 上游快照已消失但本站仍存在绑定的模型（合成展示行，避免「异常/已上架」筛选漏项导致无法清理）
  const delistedVirtualModels = useMemo<RemoteModelItem[]>(() => {
    const list: RemoteModelItem[] = [];
    for (const b of bindings) {
      if (b.remote_mid && !snapshotByMid.has(b.remote_mid)) {
        list.push({
          mid: b.remote_mid,
          model_id: b.remote_model_id || b.local_model_key || b.remote_mid,
          display_name: b.local_model_name || b.remote_model_id || b.local_model_key,
          billing: null,
          discounts: null,
        });
      }
    }
    return list;
  }, [bindings, snapshotByMid]);

  const allCatalogModels = useMemo(
    () => (delistedVirtualModels.length > 0 ? [...models, ...delistedVirtualModels] : models),
    [models, delistedVirtualModels],
  );

  const riskSummary = useMemo(() => {
    const delisted: SourceModelBinding[] = [];
    const whitelist: SourceModelBinding[] = [];
    const billingInvalid: SourceModelBinding[] = [];
    const inverted: Array<{ binding: SourceModelBinding; model: RemoteModelItem }> = [];
    const brokenWhitelist: SourceModelBinding[] = [];
    const items: Array<{
      key: string;
      binding: SourceModelBinding;
      reasonLabel: string;
      reasonKind: MissingReason | 'inverted' | 'broken_whitelist';
      model?: RemoteModelItem;
    }> = [];

    for (const b of bindings) {
      if (b.remote_missing === 1) {
        const reason = resolveMissingReason(b);
        if (reason === 'delisted') delisted.push(b);
        else if (reason === 'whitelist') whitelist.push(b);
        else billingInvalid.push(b);
        items.push({
          key: `miss-${b.id}`,
          binding: b,
          reasonKind: reason,
          reasonLabel:
            reason === 'delisted'
              ? '上游已下架'
              : reason === 'whitelist'
                ? '密钥未授权'
                : '上游计费无效',
          model: b.remote_mid ? snapshotByMid.get(b.remote_mid) : undefined,
        });
      } else if (b.cost_inverted === 1) {
        const remote = b.remote_mid ? snapshotByMid.get(b.remote_mid) : undefined;
        if (remote) {
          inverted.push({ binding: b, model: remote });
        }
        items.push({
          key: `inv-${b.id}`,
          binding: b,
          reasonKind: 'inverted',
          reasonLabel: '成本倒挂',
          model: remote,
        });
      } else if (b.is_active === 1 && b.effective_access_mode === -1) {
        brokenWhitelist.push(b);
        items.push({
          key: `ug-${b.id}`,
          binding: b,
          reasonKind: 'broken_whitelist',
          reasonLabel: '白名单失效',
          model: b.remote_mid ? snapshotByMid.get(b.remote_mid) : undefined,
        });
      }
    }

    return { delisted, whitelist, billingInvalid, inverted, brokenWhitelist, items };
  }, [bindings, resolveMissingReason, snapshotByMid]);

  const loadModelsForSource = useCallback(async (sourceId: number, forceRefresh = false) => {
    const seq = ++modelsReqSeq.current;
    setModelsLoading(true);
    try {
      const res = (await request.get(`/plugins/tkeapi_model_source/sources/${sourceId}/models`, {
        params: forceRefresh ? { refresh: 1 } : undefined,
      })) as {
        source?: TkeapiModelSource;
        active_mirror?: ActiveMirrorInfo | null;
        active_mirror_job?: MirrorJobView | null;
        models?: RemoteModelItem[];
        bindings?: SourceModelBinding[];
        local_classifications?: LocalClassificationsBundle;
        user_levels?: UserLevelOption[];
      };
      if (seq !== modelsReqSeq.current) return;
      if (res.active_mirror !== undefined) {
        setActiveMirror(res.active_mirror);
      }
      if (res.active_mirror_job && (res.active_mirror_job.status === 'queued' || res.active_mirror_job.status === 'running')) {
        setActiveMirrorJob(res.active_mirror_job);
      }
      const nextModels = res.models || [];
      setModels(nextModels);
      setBindings(res.bindings || []);
      setInspectModel((prev) =>
        prev ? nextModels.find((item) => matchSameRemoteModel(item, prev)) || null : null,
      );
      if (res.local_classifications) {
        setLocalClassifications(res.local_classifications);
      }
      if (Array.isArray(res.user_levels)) {
        setUserLevels(res.user_levels);
      }
      setSelectedModelKeys([]);
      if (res.source) {
        setSources((prev) => prev.map((item) => (item.id === sourceId ? res.source! : item)));
        if (res.source.site_currency) {
          setSiteCurrencyCode(res.source.site_currency);
        }
        if (res.source.site_currency_symbol) {
          setSiteCurrencySymbol(res.source.site_currency_symbol);
        }
      }
    } catch {
      if (seq === modelsReqSeq.current) {
        setModels([]);
        setBindings([]);
      }
    } finally {
      if (seq === modelsReqSeq.current) {
        setModelsLoading(false);
      }
    }
  }, []);

  const loadPriceHistoryForSource = useCallback(
    async (sourceId: number, modelKey: string, changeType: string) => {
      const seq = ++historyReqSeq.current;
      setHistoryLoading(true);
      try {
        const res = (await request.get(
          `/plugins/tkeapi_model_source/sources/${sourceId}/price-history`,
          {
            params: {
              model_id: modelKey || undefined,
              change_type: changeType === 'all' ? undefined : changeType,
              limit: 80,
            },
          },
        )) as { items?: RemotePriceHistoryItem[] };
        if (seq !== historyReqSeq.current) return;
        setHistoryItems(res.items || []);
        setHistoryLoadedForId(sourceId);
      } catch {
        if (seq === historyReqSeq.current) {
          setHistoryItems([]);
          setHistoryLoadedForId(sourceId);
        }
      } finally {
        if (seq === historyReqSeq.current) {
          setHistoryLoading(false);
        }
      }
    },
    [],
  );

  // Initial load of bound sources + auto-load first source's models
  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const res = (await request.get('/plugins/tkeapi_model_source/sources')) as {
          sources?: TkeapiModelSource[];
          active_mirror?: ActiveMirrorInfo | null;
          active_mirror_job?: MirrorJobView | null;
          user_levels?: UserLevelOption[];
          site_currency?: { currency?: string; symbol?: string };
        };
        if (!active) return;
        const list = res.sources || [];
        setSources(list);
        setActiveMirror(res.active_mirror ?? null);
        if (
          res.active_mirror_job &&
          (res.active_mirror_job.status === 'queued' || res.active_mirror_job.status === 'running')
        ) {
          setActiveMirrorJob(res.active_mirror_job);
        }
        if (Array.isArray(res.user_levels)) {
          setUserLevels(res.user_levels);
        }
        if (res.site_currency?.currency) {
          setSiteCurrencyCode(res.site_currency.currency);
        }
        if (res.site_currency?.symbol) {
          setSiteCurrencySymbol(res.site_currency.symbol);
        }
        if (list.length > 0) {
          const mirrorSrc = list.find((item) => item.mirror_enabled === 1);
          const firstId = mirrorSrc ? mirrorSrc.id : list[0].id;
          setSelectedSourceId(firstId);
          void loadModelsForSource(firstId, false);
        }
      } catch {
        // request.ts 拦截器已统一弹出错误提示
      } finally {
        if (active) setLoadingList(false);
      }
    })();
    return () => {
      active = false;
    };
  }, [loadModelsForSource]);

  const reloadSourcesList = useCallback(async () => {
    try {
      const res = (await request.get('/plugins/tkeapi_model_source/sources')) as {
        sources?: TkeapiModelSource[];
        active_mirror?: ActiveMirrorInfo | null;
        active_mirror_job?: MirrorJobView | null;
      };
      if (Array.isArray(res.sources)) {
        setSources(res.sources);
      }
      if (res.active_mirror !== undefined) {
        setActiveMirror(res.active_mirror);
      }
      if (
        res.active_mirror_job &&
        (res.active_mirror_job.status === 'queued' || res.active_mirror_job.status === 'running')
      ) {
        setActiveMirrorJob(res.active_mirror_job);
      }
    } catch {
      // ignore background list refresh failure
    }
  }, []);

  // 异步源站镜像任务进度轮询（仅在 queued/running 期间每 1.5s 轮询，终态自动刷新列表与模型并停轮询）
  const pollingMirrorJobId = activeMirrorJob?.id ?? null;
  const pollingMirrorSourceId = activeMirrorJob?.source_id ?? null;
  const isMirrorJobRunning = Boolean(
    activeMirrorJob &&
      (activeMirrorJob.status === 'queued' || activeMirrorJob.status === 'running'),
  );

  useEffect(() => {
    if (!isMirrorJobRunning || !pollingMirrorJobId || !pollingMirrorSourceId) return;
    let alive = true;
    const poll = async () => {
      try {
        const res = (await request.get(
          `/plugins/tkeapi_model_source/sources/${pollingMirrorSourceId}/mirror/status`,
        )) as MirrorStatusResponse;
        if (!alive) return;
        if (res.active_mirror !== undefined) {
          setActiveMirror(res.active_mirror);
        }
        const matched =
          (res.active_job && res.active_job.id === pollingMirrorJobId ? res.active_job : null) ||
          res.recent_jobs?.find((j) => j.id === pollingMirrorJobId) ||
          res.active_job ||
          null;
        if (!matched) {
          setActiveMirrorJob(null);
          return;
        }
        if (matched.status === 'queued' || matched.status === 'running') {
          setActiveMirrorJob(matched);
        } else {
          setActiveMirrorJob(null);
          setLastFinishedMirrorJob(matched);
          if (matched.status === 'failed') {
            message.error(matched.error_message || '源站镜像同步失败');
          } else if (matched.guard_triggered === 1) {
            message.warning(
              matched.warnings?.[0] || '已触发空列表/骤降防误杀保护，未执行批量下架',
            );
          } else {
            message.success(
              `${formatMirrorAction(matched.action)}完成：新增 ${matched.created_count} · 复架 ${matched.relisted_count} · 更新 ${matched.updated_count} · 下架 ${matched.delisted_count}`,
            );
          }
          void reloadSourcesList();
          if (activeSourceIdRef.current) {
            void loadModelsForSource(activeSourceIdRef.current, false);
          }
        }
      } catch {
        // transient poll error ignored until next tick
      }
    };
    const timer = window.setInterval(() => {
      void poll();
    }, 1500);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [
    isMirrorJobRunning,
    pollingMirrorJobId,
    pollingMirrorSourceId,
    loadModelsForSource,
    message,
    reloadSourcesList,
  ]);

  const handleToggleMirrorExcluded = async (remoteMids: string[], excluded: boolean) => {
    if (!selectedSource || remoteMids.length === 0) return;
    setTogglingExcluded(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/mirror/excluded-models`,
        { remote_mids: remoteMids, excluded },
      )) as {
        mirror_excluded_mids?: string[];
        job?: MirrorJobView | null;
        affected?: number;
      };
      if (Array.isArray(res.mirror_excluded_mids)) {
        const nextList = res.mirror_excluded_mids;
        setSources((prev) =>
          prev.map((item) =>
            item.id === selectedSource.id
              ? { ...item, mirror_excluded_mids: nextList }
              : item,
          ),
        );
      }
      if (res.job) {
        setActiveMirrorJob(res.job);
      }
      message.success(
        excluded
          ? `已屏蔽 ${remoteMids.length} 个模型（镜像同步将保持下架）`
          : `已取消屏蔽 ${remoteMids.length} 个模型并恢复同步`,
      );
      setSelectedModelKeys([]);
      void loadModelsForSource(selectedSource.id, false);
    } catch {
      // request.ts 统一提示
    } finally {
      setTogglingExcluded(false);
    }
  };

  const handleForceMirrorSync = async () => {
    if (!selectedSource) return;
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/mirror/sync`,
        { force_allow_empty: true },
      )) as { job?: MirrorJobView };
      if (res.job) {
        setActiveMirrorJob(res.job);
        setLastFinishedMirrorJob(null);
      }
      message.success('已启动强制覆盖同步任务');
    } catch {
      // request.ts 统一提示
    }
  };

  const handleSelectSource = (source: TkeapiModelSource) => {
    if (selectedSource?.id === source.id) return;
    setSelectedSourceId(source.id);
    setModelKeyword('');
    setModelProvider('all');
    setModelCategory('all');
    setSaleFilter('all');
    setOnlyCustomDiscount(false);
    setPriceCurrencyMode('site');
    setLocalProviderFilter(null);
    setLocalTypeFilter(null);
    setAccessBucketFilter(null);
    setSelectedModelKeys([]);
    setRiskExpanded(false);
    setHistoryModelKey('');
    setHistoryChangeType('all');
    setHistoryItems([]);
    setHistoryLoadedForId(null);
    void loadModelsForSource(source.id, false);
    if (detailTab === 'history') {
      void loadPriceHistoryForSource(source.id, '', 'all');
    }
  };

  const handleSwitchDetailTab = (next: DetailTab) => {
    setDetailTab(next);
    if (next === 'history' && selectedSource && historyLoadedForId !== selectedSource.id) {
      void loadPriceHistoryForSource(selectedSource.id, historyModelKey, historyChangeType);
    }
  };

  const handleInspectModelHistory = (modelId: string) => {
    if (!selectedSource) return;
    setHistoryModelKey(modelId);
    setHistoryChangeType('all');
    setDetailTab('history');
    void loadPriceHistoryForSource(selectedSource.id, modelId, 'all');
  };

  const handleCopy = async (text: string, label: string) => {
    const ok = await copyToClipboard(text);
    if (ok) {
      message.success(`已复制${label}`);
    } else {
      message.error('复制失败，请手动复制');
    }
  };

  const openCreateModal = () => {
    setEditingSource(null);
    setModalOpen(true);
  };

  const openEditModal = (record: TkeapiModelSource) => {
    setEditingSource(record);
    setModalOpen(true);
  };

  const handleSourceSaved = async (
    targetId: number | null,
    startedMirrorJob?: MirrorJobView | null,
  ) => {
    const listRes = (await request.get('/plugins/tkeapi_model_source/sources')) as {
      sources?: TkeapiModelSource[];
      active_mirror?: ActiveMirrorInfo | null;
      active_mirror_job?: MirrorJobView | null;
      user_levels?: UserLevelOption[];
      site_currency?: { currency?: string; symbol?: string };
    };
    const nextList = listRes.sources || [];
    setSources(nextList);
    setActiveMirror(listRes.active_mirror ?? null);
    if (startedMirrorJob) {
      setActiveMirrorJob(startedMirrorJob);
      setLastFinishedMirrorJob(null);
    } else if (listRes.active_mirror_job !== undefined) {
      setActiveMirrorJob(listRes.active_mirror_job);
    }
    if (Array.isArray(listRes.user_levels)) {
      setUserLevels(listRes.user_levels);
    }
    if (listRes.site_currency?.currency) {
      setSiteCurrencyCode(listRes.site_currency.currency);
    }
    if (listRes.site_currency?.symbol) {
      setSiteCurrencySymbol(listRes.site_currency.symbol);
    }
    const nextSelected = targetId ?? nextList[0]?.id ?? null;
    const switchedSource = nextSelected !== selectedSource?.id;
    setSelectedSourceId(nextSelected);
    setHistoryLoadedForId(null);
    if (switchedSource) {
      setModelKeyword('');
      setModelProvider('all');
      setModelCategory('all');
      setSaleFilter('all');
      setOnlyCustomDiscount(false);
      setPriceCurrencyMode('site');
      setLocalProviderFilter(null);
      setLocalTypeFilter(null);
      setAccessBucketFilter(null);
      setSelectedModelKeys([]);
      setRiskExpanded(false);
      setHistoryModelKey('');
      setHistoryChangeType('all');
      setHistoryItems([]);
    }
    if (nextSelected !== null) {
      void loadModelsForSource(nextSelected, false);
      if (detailTab === 'history') {
        void loadPriceHistoryForSource(
          nextSelected,
          switchedSource ? '' : historyModelKey,
          switchedSource ? 'all' : historyChangeType,
        );
      }
    } else {
      setModels([]);
      setBindings([]);
      setHistoryItems([]);
    }
  };

  const handleSourcePatched = useCallback(
    (patch: (src: TkeapiModelSource) => TkeapiModelSource) => {
      setSources((prev) => prev.map(patch));
    },
    [],
  );

  const openPublishModal = (targetModels: RemoteModelItem[], mode: 'publish' | 'pricing') => {
    if (!selectedSource) return;
    if (mode === 'publish' && selectedSource.llm_key_verified !== 1) {
      message.warning(
        selectedSource.has_llm_key
          ? `专用调用密钥已失效，请点击右上角「编辑」启用或重置密钥（或前往源站启用「${selectedSource.llm_token_name || 'TKEAPI模型源'}」后点「立即刷新」）`
          : '尚未同步专用调用密钥，请先点「立即刷新」自动创建',
      );
      return;
    }
    if (targetModels.length === 0) {
      message.warning('请先选择至少一个模型');
      return;
    }
    setPublishModalMode(mode);
    setPublishTargetModels(targetModels);
    setPublishModalOpen(true);
  };

  const handleToggleBindingsActive = async (remoteMids: string[], active: boolean) => {
    if (!selectedSource || remoteMids.length === 0) return;
    setBatchToggling(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/bindings-status`,
        {
          remote_mids: remoteMids,
          is_active: active ? 1 : 0,
        },
      )) as { updated?: number; skipped_missing?: number; skipped_inverted?: number };
      const count = res.updated ?? 0;
      const skipMissing = res.skipped_missing ?? 0;
      const skipInverted = res.skipped_inverted ?? 0;
      if (active) {
        if (count === 0 && skipInverted > 0) {
          message.warning(
            `存在成本倒挂且当前源开启「自动暂停」护栏，已拦截 ${skipInverted} 个模型开启售卖，请先调高底价`,
          );
        } else {
          const notes: string[] = [];
          if (skipMissing > 0) notes.push(`${skipMissing} 个上游已下架跳过`);
          if (skipInverted > 0) notes.push(`${skipInverted} 个成本倒挂已拦截`);
          message.success(
            notes.length > 0
              ? `已恢复上架 ${count} 个模型（${notes.join('，')}）`
              : `已恢复上架 ${count} 个模型`,
          );
        }
      } else {
        message.success(`已下架 ${res.updated ?? remoteMids.length} 个模型（保留本站名称、折扣与计费规则）`);
      }
      setSelectedModelKeys([]);
      void loadModelsForSource(selectedSource.id, false);
    } catch {
      // request.ts 统一提示
    } finally {
      setBatchToggling(false);
    }
  };

  const handleSetBindingsAutoRaise = async (
    remoteMids: string[],
    nextMode: AutoRaiseBothMode,
  ) => {
    if (!selectedSource || remoteMids.length === 0) return;
    setBatchToggling(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/bindings-auto-raise`,
        {
          remote_mids: remoteMids,
          auto_raise_both_mode: nextMode,
        },
      )) as { updated?: number; skipped_unsupported?: number };
      const count = res.updated ?? 0;
      const skipped = res.skipped_unsupported ?? 0;
      const modeLabel =
        nextMode === 1
          ? '单独开启自动提底价和销售价'
          : nextMode === 2
            ? '单独关闭自动提底价和销售价'
            : '恢复跟随上游源护栏';
      if (count === 0 && skipped > 0) {
        message.warning(
          `所选 ${skipped} 个模型均无需单独开关（「价格同步」已始终自动同步，仅「跟随加价」策略支持单独开关自动提价）`,
        );
      } else if (count === 0) {
        message.info('所选模型中无可更新的已上架绑定');
      } else if (skipped > 0) {
        message.success(
          `已为 ${count} 个模型设置「${modeLabel}」（已跳过 ${skipped} 个价格同步/手动策略模型）`,
        );
      } else {
        message.success(`已为 ${count} 个模型设置「${modeLabel}」`);
      }
      setSelectedModelKeys([]);
      void loadModelsForSource(selectedSource.id, false);
    } catch {
      // request.ts 统一提示
    } finally {
      setBatchToggling(false);
    }
  };

  const openBatchUserGroupModal = (targetBindings?: SourceModelBinding[]) => {
    const list =
      targetBindings ??
      selectedPublishedModels
        .map((m) => (m.mid ? bindingsMap.get(m.mid) : undefined))
        .filter((item): item is SourceModelBinding => Boolean(item));
    if (list.length > 0) {
      const resolved = list.map((item) => resolveBindingDirectAccessState(item, userLevels));
      const first = resolved[0];
      const firstSig = `${first.mode}:${first.groupIds.join(',')}`;
      if (resolved.every((r) => `${r.mode}:${r.groupIds.join(',')}` === firstSig)) {
        setBatchUserGroupMode(first.mode);
        setBatchUserGroupIds(first.groupIds);
        setBatchUserGroupModalOpen(true);
        return;
      }
    }
    setBatchUserGroupMode(3);
    setBatchUserGroupIds([]);
    setBatchUserGroupModalOpen(true);
  };

  const handleSubmitBatchUserGroups = async () => {
    if (!selectedSource) return;
    const remoteMids = selectedPublishedModels
      .map((m) => m.mid)
      .filter((mid): mid is string => Boolean(mid));
    if (remoteMids.length === 0) return;
    const accessWarn = getAccessGroupsEmptyWarning(batchUserGroupMode, batchUserGroupIds);
    if (accessWarn) {
      message.warning(accessWarn);
      return;
    }
    setBatchUserGroupSaving(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/bindings-user-groups`,
        {
          remote_mids: remoteMids,
          access_scope_mode: batchUserGroupMode,
          user_groups: batchUserGroupMode === 1 ? batchUserGroupIds : [],
          exclude_user_groups: batchUserGroupMode === 2 ? batchUserGroupIds : [],
        },
      )) as { updated?: number };
      const count = res.updated ?? remoteMids.length;
      message.success(`已为 ${count} 个模型更新访问用户组，并自动同步托管渠道分组`);
      setBatchUserGroupModalOpen(false);
      setSelectedModelKeys([]);
      void loadModelsForSource(selectedSource.id, false);
    } catch {
      // request.ts 统一提示
    } finally {
      setBatchUserGroupSaving(false);
    }
  };

  const handleUnpublishModels = async (remoteMids: string[], unlistLocalIfOrphan = true) => {
    if (!selectedSource || remoteMids.length === 0) return;
    setUnpublishing(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${selectedSource.id}/unpublish`,
        {
          remote_mids: remoteMids,
          unlist_local_if_orphan: unlistLocalIfOrphan,
        },
      )) as {
        removed?: number;
        deleted_local?: number;
        unlisted_local?: number;
        deleted_billing_rules?: number;
      };
      const parts = [`已移除 ${res.removed ?? remoteMids.length} 个模型的本站售卖路由`];
      if (res.deleted_local) {
        parts.push(`删除 ${res.deleted_local} 个本源独占模型`);
      }
      if (res.unlisted_local) {
        parts.push(`下架 ${res.unlisted_local} 个仓库来源模型`);
      }
      if (res.deleted_billing_rules) {
        parts.push(`清理 ${res.deleted_billing_rules} 条无引用计费规则`);
      }
      message.success(parts.join(' · '));
      setSelectedModelKeys([]);
      void loadModelsForSource(selectedSource.id, false);
    } catch {
      // request.ts 统一提示
    } finally {
      setUnpublishing(false);
    }
  };

  const openDeleteModal = (record: TkeapiModelSource) => {
    const seq = ++deletePreviewReqSeq.current;
    setDeleteTarget(record);
    setDeletePreview(null);
    setForceDeleteRunningTasks(false);
    setRevokeRemoteToken(false);
    setDeletePreviewLoading(true);
    void (async () => {
      try {
        const res = (await request.get(
          `/plugins/tkeapi_model_source/sources/${record.id}/delete-preview`,
        )) as DeleteSourcePreview;
        if (seq === deletePreviewReqSeq.current) {
          setDeletePreview(res);
        }
      } catch {
        // request.ts 统一提示；预览加载失败时关闭弹窗避免空壳误操作
        if (seq === deletePreviewReqSeq.current) {
          setDeleteTarget(null);
        }
      } finally {
        if (seq === deletePreviewReqSeq.current) {
          setDeletePreviewLoading(false);
        }
      }
    })();
  };

  const handleConfirmDeleteSource = async () => {
    if (!deleteTarget) return;
    setDeletingSource(true);
    try {
      await request.delete(`/plugins/tkeapi_model_source/sources/${deleteTarget.id}`, {
        params: {
          orphan_model_action: 'unlist',
          force_with_running_tasks: forceDeleteRunningTasks ? 1 : 0,
          revoke_remote_llm_token: revokeRemoteToken ? 1 : 0,
        },
      });
      message.success(`已解绑并清理「${deleteTarget.name}」`);

      const deletedId = deleteTarget.id;
      setDeleteTarget(null);
      setDeletePreview(null);
      const nextList = sources.filter((item) => item.id !== deletedId);
      setSources(nextList);
      if (selectedSource?.id === deletedId) {
        const nextId = nextList[0]?.id ?? null;
        setSelectedSourceId(nextId);
        setModelKeyword('');
        setModelProvider('all');
        setModelCategory('all');
        setSaleFilter('all');
        setOnlyCustomDiscount(false);
        setLocalProviderFilter(null);
        setLocalTypeFilter(null);
        setSelectedModelKeys([]);
        setRiskExpanded(false);
        setHistoryItems([]);
        setHistoryLoadedForId(null);
        setHistoryModelKey('');
        setHistoryChangeType('all');
        if (nextId !== null) {
          void loadModelsForSource(nextId, false);
          if (detailTab === 'history') {
            void loadPriceHistoryForSource(nextId, '', 'all');
          }
        } else {
          setModels([]);
          setBindings([]);
        }
      }
    } catch {
      // request.ts 拦截器已统一弹出错误提示
    } finally {
      setDeletingSource(false);
    }
  };

  const handleRefreshActive = async () => {
    if (!selectedSource) return;
    const targetId = selectedSource.id;
    const seq = ++modelsReqSeq.current;
    setSyncingActive(true);
    try {
      const res = (await request.get(
        `/plugins/tkeapi_model_source/sources/${targetId}/models`,
        { params: { refresh: 1 } },
      )) as {
        source?: TkeapiModelSource;
        active_mirror?: ActiveMirrorInfo | null;
        active_mirror_job?: MirrorJobView | null;
        models?: RemoteModelItem[];
        bindings?: SourceModelBinding[];
        local_classifications?: LocalClassificationsBundle;
        user_levels?: UserLevelOption[];
      };
      if (res.active_mirror !== undefined) {
        setActiveMirror(res.active_mirror);
      }
      if (
        res.active_mirror_job &&
        (res.active_mirror_job.status === 'queued' || res.active_mirror_job.status === 'running')
      ) {
        setActiveMirrorJob(res.active_mirror_job);
      }
      if (res.source) {
        setSources((prev) =>
          prev.map((item) => (item.id === targetId ? res.source! : item)),
        );
        if (res.source.site_currency) {
          setSiteCurrencyCode(res.source.site_currency);
        }
        if (res.source.site_currency_symbol) {
          setSiteCurrencySymbol(res.source.site_currency_symbol);
        }
      }
      if (seq !== modelsReqSeq.current) return;
      if (res.source?.mirror_enabled === 1 && res.active_mirror_job) {
        message.success('已启动源站镜像后台异步同步，请查看上方实时进度');
      } else if (res.source) {
        if (res.source.last_sync_status === 'ok') {
          message.success(`已同步最新余额、定价与源站折扣（共 ${res.source.model_count} 个模型）`);
        } else if (res.source.last_sync_status === 'partial') {
          message.warning(res.source.last_sync_error || '已部分同步');
        } else {
          message.error(res.source.last_sync_error || '同步失败');
        }
      }
      const nextModels = res.models || [];
      setModels(nextModels);
      setBindings(res.bindings || []);
      setInspectModel((prev) =>
        prev ? nextModels.find((item) => matchSameRemoteModel(item, prev)) || null : null,
      );
      if (res.local_classifications) {
        setLocalClassifications(res.local_classifications);
      }
      if (Array.isArray(res.user_levels)) {
        setUserLevels(res.user_levels);
      }
      setSelectedModelKeys([]);
      if (detailTab === 'history') {
        void loadPriceHistoryForSource(targetId, historyModelKey, historyChangeType);
      }
    } catch {
      // request.ts 拦截器已统一弹出错误提示
    } finally {
      setSyncingActive(false);
    }
  };

  const handleRefreshSingleModel = async (targetModel: RemoteModelItem) => {
    if (!selectedSource) return;
    const targetId = selectedSource.id;
    const refreshKey = buildModelRefreshKey(targetId, targetModel);
    if (refreshingModelKeys.has(refreshKey)) return;
    setRefreshingModelKeys((prev) => {
      const next = new Set(prev);
      next.add(refreshKey);
      return next;
    });
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${targetId}/refresh-model`,
        {
          remote_mid: targetModel.mid || undefined,
          remote_model_id: targetModel.model_id || undefined,
        },
      )) as {
        found?: boolean;
        model?: RemoteModelItem | null;
        removed_mid?: string;
        removed_model_id?: string;
        source?: TkeapiModelSource;
        bindings?: SourceModelBinding[];
      };
      if (res.source) {
        setSources((prev) =>
          prev.map((item) => (item.id === targetId ? res.source! : item)),
        );
        if (res.source.site_currency) {
          setSiteCurrencyCode(res.source.site_currency);
        }
        if (res.source.site_currency_symbol) {
          setSiteCurrencySymbol(res.source.site_currency_symbol);
        }
      }
      if (activeSourceIdRef.current === targetId) {
        if (res.found && res.model) {
          const freshModel = res.model;
          setModels((prev) => {
            const idx = prev.findIndex((item) => matchSameRemoteModel(item, freshModel));
            if (idx >= 0) {
              const copy = [...prev];
              copy[idx] = freshModel;
              return copy;
            }
            return [...prev, freshModel];
          });
          setInspectModel((prev) =>
            prev && matchSameRemoteModel(prev, freshModel) ? freshModel : prev,
          );
        } else {
          setModels((prev) => prev.filter((item) => !matchSameRemoteModel(item, targetModel)));
          setInspectModel((prev) =>
            prev && matchSameRemoteModel(prev, targetModel) ? null : prev,
          );
        }
        if (Array.isArray(res.bindings)) {
          setBindings(res.bindings);
        }
        if (
          detailTab === 'history' &&
          (!historyModelKey ||
            historyModelKey === targetModel.mid ||
            historyModelKey === targetModel.model_id)
        ) {
          void loadPriceHistoryForSource(targetId, historyModelKey, historyChangeType);
        }
      }
      const label =
        res.model?.display_name ||
        res.model?.model_id ||
        targetModel.display_name ||
        targetModel.model_id;
      if (res.found && res.model) {
        message.success(`已刷新「${label}」最新定价与源站折扣`);
      } else {
        message.warning(`源站已下架或无权访问「${label}」，已同步状态`);
      }
    } catch {
      // request.ts 拦截器已统一弹出错误提示
    } finally {
      setRefreshingModelKeys((prev) => {
        if (!prev.has(refreshKey)) return prev;
        const next = new Set(prev);
        next.delete(refreshKey);
        return next;
      });
    }
  };

  const handleSyncAll = async () => {
    setSyncingAll(true);
    try {
      const res = (await request.post('/plugins/tkeapi_model_source/sources/sync-all')) as {
        sources?: TkeapiModelSource[];
        active_mirror?: ActiveMirrorInfo | null;
        mirror_job?: MirrorJobView | null;
        summary?: { total: number; success: number; partial: number; failed: number };
      };
      if (res.active_mirror !== undefined) {
        setActiveMirror(res.active_mirror);
      }
      if (res.mirror_job) {
        setActiveMirrorJob(res.mirror_job);
        message.success('当前处于源站镜像模式，已启动镜像源异步同步任务');
      }
      if (res.sources) {
        setSources(res.sources);
        const firstWithSiteCurr = res.sources.find((item) => item.site_currency);
        if (firstWithSiteCurr?.site_currency) {
          setSiteCurrencyCode(firstWithSiteCurr.site_currency);
        }
        if (firstWithSiteCurr?.site_currency_symbol) {
          setSiteCurrencySymbol(firstWithSiteCurr.site_currency_symbol);
        }
      }
      const s = res.summary;
      if (s && !res.mirror_job) {
        message.info(
          `全部刷新完成：成功 ${s.success}${s.partial > 0 ? `，部分 ${s.partial}` : ''}${s.failed > 0 ? `，失败 ${s.failed}` : ''}`,
        );
      }
      if (selectedSource) {
        void loadModelsForSource(selectedSource.id, false);
        if (detailTab === 'history') {
          void loadPriceHistoryForSource(selectedSource.id, historyModelKey, historyChangeType);
        }
      }
    } catch {
      // request.ts 拦截器已统一弹出错误提示
    } finally {
      setSyncingAll(false);
    }
  };

  const modelProviders = useMemo(() => {
    const counts = new Map<string, number>();
    for (const m of models) {
      const p = (m.provider || '').trim();
      if (p) counts.set(p, (counts.get(p) || 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  }, [models]);

  const modelsInSelectedProvider = useMemo(() => {
    if (modelProvider === 'all') return models;
    return models.filter(
      (m) => (m.provider || '').trim().toLowerCase() === modelProvider.toLowerCase(),
    );
  }, [models, modelProvider]);

  const modelCategories = useMemo(() => {
    const counts = new Map<string, number>();
    for (const m of modelsInSelectedProvider) {
      const c = (m.category || '').trim();
      if (c) counts.set(c, (counts.get(c) || 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
  }, [modelsInSelectedProvider]);

  const hasCustomDiscount = (d?: RemoteModelDiscounts | null) =>
    (d?.user_model_discount !== null && d?.user_model_discount !== undefined) ||
    (d?.user_model_cache_read_discount !== null &&
      d?.user_model_cache_read_discount !== undefined) ||
    Boolean(
      d?.user_model_resolution_discounts &&
        typeof d.user_model_resolution_discounts === 'object' &&
        Object.keys(d.user_model_resolution_discounts).length > 0,
    );

  const customDiscountCount = useMemo(
    () => models.filter((m) => hasCustomDiscount(m.discounts)).length,
    [models],
  );

  const priceSyncCount = useMemo(
    () =>
      bindings.filter(
        (b) =>
          isPriceSyncMarkupMode(b.markup_mode) &&
          normalizeModelAutoSyncMinutes(b.auto_sync_minutes) !== 0,
      ).length,
    [bindings],
  );

  const autoRaiseBothCount = useMemo(() => {
    let count = 0;
    for (const b of bindings) {
      if (normalizeModelAutoSyncMinutes(b.auto_sync_minutes) === 0) continue;
      const effective =
        b.auto_raise_both_effective ??
        isAutoRaiseBothEffective(
          selectedSource?.price_guard_mode,
          b.markup_mode,
          b.auto_raise_both_mode,
        );
      if (effective) count += 1;
    }
    return count;
  }, [bindings, selectedSource?.price_guard_mode]);

  const syncOffCount = useMemo(
    () =>
      bindings.filter(
        (b) =>
          (isPriceSyncMarkupMode(b.markup_mode) || isFormulaMarkupMode(b.markup_mode)) &&
          normalizeModelAutoSyncMinutes(b.auto_sync_minutes) === 0,
      ).length,
    [bindings],
  );

  const activeBucketCount = useMemo(() => {
    const keys = new Set<string>();
    for (const b of bindings) {
      if (
        b.is_active !== 1 ||
        b.remote_missing === 1 ||
        b.local_is_active !== 1 ||
        b.local_is_listed !== 1 ||
        !isModelAllowedByToken(selectedSource?.llm_token_allowed_models, b.remote_model_id)
      ) {
        continue;
      }
      const key = getBindingAccessBucketKey(b);
      if (key !== 'broken') keys.add(key);
    }
    return keys.size;
  }, [bindings, selectedSource?.llm_token_allowed_models]);

  const isCurrentSourceMirror = selectedSource?.mirror_enabled === 1;
  const isCurrentSourceLockedByMirror = Boolean(selectedSource?.locked_by_mirror);
  const mirrorExcludedSet = useMemo(
    () => new Set((selectedSource?.mirror_excluded_mids || []).map((s) => s.trim()).filter(Boolean)),
    [selectedSource?.mirror_excluded_mids],
  );
  const excludedModelsCount = useMemo(
    () => allCatalogModels.filter((m) => Boolean(m.mid && mirrorExcludedSet.has(m.mid))).length,
    [allCatalogModels, mirrorExcludedSet],
  );

  const publishedModelsCount = useMemo(
    () => allCatalogModels.filter((m) => Boolean(m.mid && bindingsMap.has(m.mid))).length,
    [allCatalogModels, bindingsMap],
  );

  const issueModelsCount = useMemo(
    () =>
      allCatalogModels.filter((m) => isIssueBinding(m.mid ? bindingsMap.get(m.mid) : undefined))
        .length,
    [allCatalogModels, bindingsMap],
  );

  useEffect(() => {
    if (saleFilter === 'issues' && issueModelsCount === 0) {
      setSaleFilter('all');
    }
  }, [saleFilter, issueModelsCount]);

  const handleJumpToIssues = () => {
    setDetailTab('models');
    setModelProvider('all');
    setModelCategory('all');
    setModelKeyword('');
    setOnlyCustomDiscount(false);
    setLocalProviderFilter(null);
    setLocalTypeFilter(null);
    setAccessBucketFilter(null);
    setSaleFilter('issues');
    window.requestAnimationFrame(() => {
      modelsSectionRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    });
  };

  const hasLocalClassFilter =
    localProviderFilter !== null || localTypeFilter !== null || accessBucketFilter !== null;

  const matchesAccessBucket = useCallback(
    (b: SourceModelBinding) =>
      accessBucketFilter === null || getBindingAccessBucketKey(b) === accessBucketFilter,
    [accessBucketFilter],
  );

  const localProviderOptions = useMemo(
    () =>
      buildLocalClassOptions(
        localClassifications.providers,
        bindings,
        (b) => b.local_provider_id,
        (b) => b.local_provider_name,
        (b) => matchesLocalClassFilter(b.local_type_id, localTypeFilter) && matchesAccessBucket(b),
        localProviderFilter,
      ),
    [
      localClassifications.providers,
      bindings,
      localTypeFilter,
      localProviderFilter,
      matchesAccessBucket,
    ],
  );

  const localTypeOptions = useMemo(
    () =>
      buildLocalClassOptions(
        localClassifications.types,
        bindings,
        (b) => b.local_type_id,
        (b) => b.local_type_name,
        (b) =>
          matchesLocalClassFilter(b.local_provider_id, localProviderFilter) &&
          matchesAccessBucket(b),
        localTypeFilter,
      ),
    [
      localClassifications.types,
      bindings,
      localProviderFilter,
      localTypeFilter,
      matchesAccessBucket,
    ],
  );

  const accessBucketOptions = useMemo((): LocalClassFilterOption<string>[] => {
    const bucketLabel = (key: string, b?: SourceModelBinding) => {
      if (key === 'broken') return '白名单失效';
      if (key === 'all') return '全员可用';
      if (!b) return key;
      const { shortText } = accessGroupNames(
        key.startsWith('allow:') ? 1 : 2,
        b.effective_user_groups,
        b.effective_exclude_user_groups,
        userLevels,
        2,
      );
      return `${key.startsWith('allow:') ? '仅' : '排除'} ${shortText || '指定组'}`;
    };
    const counts = new Map<string, number>();
    const labels = new Map<string, string>();
    for (const b of bindings) {
      if (
        !matchesLocalClassFilter(b.local_provider_id, localProviderFilter) ||
        !matchesLocalClassFilter(b.local_type_id, localTypeFilter)
      ) {
        continue;
      }
      const key = getBindingAccessBucketKey(b);
      counts.set(key, (counts.get(key) || 0) + 1);
      if (!labels.has(key)) {
        labels.set(key, bucketLabel(key, b));
      }
    }
    if (accessBucketFilter && !counts.has(accessBucketFilter)) {
      counts.set(accessBucketFilter, 0);
      if (!labels.has(accessBucketFilter)) {
        labels.set(accessBucketFilter, bucketLabel(accessBucketFilter));
      }
    }
    return Array.from(counts.entries())
      .map(([value, count]) => ({ value, label: labels.get(value) || value, count }))
      .sort((a, b) => {
        if (a.value === 'all') return -1;
        if (b.value === 'all') return 1;
        return b.count - a.count || a.label.localeCompare(b.label);
      });
  }, [bindings, localProviderFilter, localTypeFilter, userLevels, accessBucketFilter]);

  const filteredModels = useMemo(() => {
    const kw = modelKeyword.trim().toLowerCase();
    // 「已上架 / 异常」或启用本站分类筛选时并入上游已下架的残留绑定，确保管理员能直接看到并处理
    const baseList =
      saleFilter !== 'unpublished' &&
      (saleFilter === 'issues' || saleFilter === 'published' || hasLocalClassFilter) &&
      modelProvider === 'all' &&
      modelCategory === 'all' &&
      !onlyCustomDiscount &&
      delistedVirtualModels.length > 0
        ? [...delistedVirtualModels, ...modelsInSelectedProvider]
        : modelsInSelectedProvider;
    return baseList.filter((m) => {
      if (
        modelCategory !== 'all' &&
        (m.category || '').trim().toLowerCase() !== modelCategory.toLowerCase()
      ) {
        return false;
      }
      if (onlyCustomDiscount && !hasCustomDiscount(m.discounts)) {
        return false;
      }
      const b = m.mid ? bindingsMap.get(m.mid) : undefined;
      if (saleFilter === 'published' && !b) return false;
      if (saleFilter === 'unpublished' && b) return false;
      if (saleFilter === 'excluded' && !(m.mid && mirrorExcludedSet.has(m.mid))) return false;
      if (saleFilter === 'issues' && !isIssueBinding(b)) {
        return false;
      }
      if (hasLocalClassFilter) {
        if (!b) return false;
        if (!matchesLocalClassFilter(b.local_provider_id, localProviderFilter)) return false;
        if (!matchesLocalClassFilter(b.local_type_id, localTypeFilter)) return false;
        if (!matchesAccessBucket(b)) return false;
      }
      if (!kw) return true;
      const prefixedMid =
        selectedSource?.source_code && m.mid ? `${selectedSource.source_code}-${m.mid}` : '';
      const accessSearchText = b
        ? accessGroupNames(
            b.effective_access_mode,
            b.effective_user_groups,
            b.effective_exclude_user_groups,
            userLevels,
            10,
          ).fullText
        : '';
      return (
        (m.model_id || '').toLowerCase().includes(kw) ||
        (m.display_name || '').toLowerCase().includes(kw) ||
        (m.mid || '').toLowerCase().includes(kw) ||
        (b?.local_mid || '').toLowerCase().includes(kw) ||
        (b?.local_model_key || '').toLowerCase().includes(kw) ||
        (b?.local_model_name || '').toLowerCase().includes(kw) ||
        (b?.local_provider_name || '').toLowerCase().includes(kw) ||
        (b?.local_api_provider_name || '').toLowerCase().includes(kw) ||
        (b?.local_type_name || '').toLowerCase().includes(kw) ||
        accessSearchText.toLowerCase().includes(kw) ||
        prefixedMid.toLowerCase().includes(kw) ||
        (m.original_id || '').toLowerCase().includes(kw) ||
        (m.provider || '').toLowerCase().includes(kw) ||
        (m.api_provider || '').toLowerCase().includes(kw) ||
        (m.category || '').toLowerCase().includes(kw)
      );
    });
  }, [
    modelsInSelectedProvider,
    delistedVirtualModels,
    modelProvider,
    modelCategory,
    modelKeyword,
    onlyCustomDiscount,
    saleFilter,
    hasLocalClassFilter,
    localProviderFilter,
    localTypeFilter,
    matchesAccessBucket,
    bindingsMap,
    mirrorExcludedSet,
    userLevels,
    selectedSource?.source_code,
  ]);

  const setModelsPage = modelsPager.setPage;
  useEffect(() => {
    setModelsPage(1);
    setSelectedModelKeys([]);
  }, [
    selectedSourceId,
    modelKeyword,
    modelProvider,
    modelCategory,
    saleFilter,
    onlyCustomDiscount,
    localProviderFilter,
    localTypeFilter,
    accessBucketFilter,
    setModelsPage,
  ]);

  const safeModelsPage = Math.min(
    modelsPager.page,
    Math.max(1, Math.ceil(filteredModels.length / modelsPager.pageSize)),
  );

  const selectedModelsList = useMemo(() => {
    if (selectedModelKeys.length === 0) return [];
    const keySet = new Set(selectedModelKeys.map(String));
    return allCatalogModels.filter((m) => keySet.has(m.mid || m.model_id));
  }, [allCatalogModels, selectedModelKeys]);

  const selectedSnapshotModels = useMemo(
    () => selectedModelsList.filter((m) => Boolean(m.mid && snapshotByMid.has(m.mid) && !m.billing_invalid)),
    [selectedModelsList, snapshotByMid],
  );

  const selectedPublishedModels = useMemo(
    () => selectedModelsList.filter((m) => Boolean(m.mid && bindingsMap.has(m.mid))),
    [selectedModelsList, bindingsMap],
  );

  const selectedPublishedSnapshotModels = useMemo(
    () => selectedPublishedModels.filter((m) => Boolean(m.mid && snapshotByMid.has(m.mid))),
    [selectedPublishedModels, snapshotByMid],
  );

  const selectedSellingModels = useMemo(
    () =>
      selectedPublishedModels.filter((m) => {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        return Boolean(b && b.is_active === 1 && b.local_is_active === 1 && b.local_is_listed === 1);
      }),
    [selectedPublishedModels, bindingsMap],
  );

  const selectedPausedModels = useMemo(
    () =>
      selectedPublishedModels.filter((m) => {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        return Boolean(
          b &&
            b.remote_missing !== 1 &&
            !(b.is_active === 1 && b.local_is_active === 1 && b.local_is_listed === 1),
        );
      }),
    [selectedPublishedModels, bindingsMap],
  );

  const sourceLevelDiscount = useMemo<number | null>(() => {
    if (
      selectedSource?.remote_level_discount !== null &&
      selectedSource?.remote_level_discount !== undefined &&
      Number.isFinite(selectedSource.remote_level_discount)
    ) {
      return selectedSource.remote_level_discount;
    }
    for (const m of models) {
      const d = m.discounts?.user_level_discount;
      if (d !== null && d !== undefined && Number.isFinite(d)) {
        return d;
      }
    }
    return null;
  }, [selectedSource, models]);

  // shadcn / zinc 黑白灰语义令牌（与全站 frontend/src/theme/tokens.ts 保持一致）
  const ui = useMemo(() => createShadcnUiTokens(isLight), [isLight]);

  const badgeStyle = (
    tone: 'neutral' | 'outline' | 'solid' | 'info' | 'success' | 'warning' | 'danger' = 'neutral',
  ): React.CSSProperties => {
    const base: React.CSSProperties = {
      display: 'inline-flex',
      alignItems: 'center',
      gap: 4,
      padding: '1px 7px',
      borderRadius: 6,
      fontSize: 11.5,
      lineHeight: '18px',
      fontWeight: 500,
      whiteSpace: 'nowrap',
      fontVariantNumeric: 'tabular-nums',
    };
    if (tone === 'solid') {
      return { ...base, background: ui.activeBg, border: `1px solid ${ui.activeBg}`, color: ui.activeText };
    }
    if (tone === 'outline') {
      return { ...base, background: 'transparent', border: `1px solid ${ui.border}`, color: ui.textSecondary };
    }
    if (tone === 'info') {
      return { ...base, background: ui.infoBg, border: `1px solid ${ui.infoBorder}`, color: ui.infoText };
    }
    if (tone === 'success') {
      return { ...base, background: ui.okBg, border: `1px solid ${ui.okBorder}`, color: ui.okText };
    }
    if (tone === 'warning') {
      return { ...base, background: ui.warnBg, border: `1px solid ${ui.warnBorder}`, color: ui.warnText };
    }
    if (tone === 'danger') {
      return { ...base, background: ui.errBg, border: `1px solid ${ui.errBorder}`, color: ui.errText };
    }
    return { ...base, background: ui.badgeBg, border: `1px solid ${ui.badgeBorder}`, color: ui.badgeText };
  };

  const getBindingStatusMeta = (
    b: SourceModelBinding,
  ): { label: string; tone: 'success' | 'warning' | 'danger'; tip?: string } => {
    if (b.remote_missing === 1) {
      const missing = MISSING_REASON_META[resolveMissingReason(b)];
      return { label: missing.label, tone: 'danger', tip: missing.tip };
    }
    const isSelling = b.is_active === 1 && b.local_is_active === 1 && b.local_is_listed === 1;
    if (!isSelling) {
      return { label: '已下架', tone: 'warning' };
    }
    if (selectedSource?.paused_by_balance === 1) {
      return { label: '余额熔断', tone: 'danger' };
    }
    if (b.effective_access_mode === -1) {
      return {
        label: '暂停路由',
        tone: 'danger',
        tip: '所选白名单用户组已被删除，为防误向全员开放已自动停止路由；请编辑模型或批量重设用户组',
      };
    }
    return { label: '售卖中', tone: 'success' };
  };

  // 本站折扣限价标签（与全站模型管理列表 API限价X / 全站折扣X 标签样式保持一致）
  const renderLocalDiscountBadges = (b: SourceModelBinding) => (
    <>
      {b.local_site_discount_enabled === 1 ? (
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 2,
            padding: '0 4px',
            borderRadius: 3,
            fontSize: 10,
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'nowrap',
            background: 'rgba(250, 84, 28, 0.08)',
            color: '#fa541c',
            border: '1px solid rgba(250, 84, 28, 0.2)',
            lineHeight: '16px',
          }}
        >
          {`API限价X${formatDiscountRate(b.local_site_discount)}`}
        </span>
      ) : (
        <span
          style={{
            ...badgeStyle('outline'),
            fontSize: 10,
            padding: '0 4px',
            borderRadius: 3,
            lineHeight: '16px',
          }}
        >
          无最低限价
        </span>
      )}
      {b.local_global_discount_enabled === 1 ? (
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 2,
            padding: '0 4px',
            borderRadius: 3,
            fontSize: 10,
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'nowrap',
            background: 'rgba(114, 46, 209, 0.08)',
            color: '#722ed1',
            border: '1px solid rgba(114, 46, 209, 0.2)',
            lineHeight: '16px',
          }}
        >
          {`全站折扣X${formatDiscountRate(b.local_global_discount)}`}
        </span>
      ) : null}
    </>
  );

  // 定价模式标签（价格同步 / 跟随加价 / 固定调价）及跟随方式、单模型定时同步状态图标标签（桌面与移动端共用）
  const renderAutoRaiseBadge = (b: SourceModelBinding) => {
    const pillBase: React.CSSProperties = {
      fontSize: 10,
      padding: '0 5px',
      borderRadius: 3,
      lineHeight: '16px',
      gap: 3,
      cursor: 'help',
    };
    const modelSyncMin = normalizeModelAutoSyncMinutes(b.auto_sync_minutes);
    const sourceSyncMin = Math.max(0, Math.floor(selectedSource?.auto_sync_interval_minutes ?? 0));
    const compactInterval = (m: number) =>
      m > 60 && m % 60 === 0 ? `${m / 60}小时` : `${m}分`;
    const isExceptionOff = modelSyncMin === 0;
    const isCustomSync = modelSyncMin > 0;
    const syncActive = isCustomSync || (modelSyncMin === -1 && sourceSyncMin > 0);
    const syncFreqText = isExceptionOff
      ? '已例外关闭自动同步（仅手动刷新时更新）'
      : isCustomSync
        ? `${formatAutoSyncInterval(modelSyncMin)}（单模型独立周期）`
        : sourceSyncMin > 0
          ? `跟随源站（${formatAutoSyncInterval(sourceSyncMin)}）`
          : '源站未开启定时巡检（仅手动）';
    const syncStatusBadge = isExceptionOff ? (
      <Tooltip title="此模型已例外关闭定时自动同步，变动跟随不生效；仅点击单模型手动刷新或编辑保存时更新价格">
        <span style={{ ...badgeStyle('warning'), ...pillBase, padding: '0 4px' }}>
          <PauseCircleOutlined style={{ fontSize: 10 }} />
          已关同步
        </span>
      </Tooltip>
    ) : isCustomSync ? (
      <Tooltip
        title={`此模型采用独立周期（${formatAutoSyncInterval(modelSyncMin)}）自动同步价格，不影响同源其他模型`}
      >
        <span style={{ ...badgeStyle('info'), ...pillBase, padding: '0 4px' }}>
          <ClockCircleOutlined style={{ fontSize: 10 }} />
          {`独立每${compactInterval(modelSyncMin)}`}
        </span>
      </Tooltip>
    ) : sourceSyncMin > 0 ? (
      <Tooltip
        title={`跟随上游源定时巡检（${formatAutoSyncInterval(sourceSyncMin)}）自动同步价格`}
      >
        <span style={{ ...badgeStyle('outline'), ...pillBase, padding: '0 4px' }}>
          <ClockCircleOutlined style={{ fontSize: 10 }} />
          {`每${compactInterval(sourceSyncMin)}`}
        </span>
      </Tooltip>
    ) : (
      <Tooltip title="上游源未开启定时巡检且此模型未配置独立周期，仅手动刷新时同步价格">
        <span style={{ ...badgeStyle('warning'), ...pillBase, padding: '0 4px' }}>
          <PauseCircleOutlined style={{ fontSize: 10 }} />
          仅手动
        </span>
      </Tooltip>
    );
    if (isPriceSyncMarkupMode(b.markup_mode)) {
      return (
        <>
          <Tooltip
            title={
              isExceptionOff
                ? '「价格同步」模式（已例外关闭自动同步）：后台巡检与全源同步均不自动调价，仅手动刷新单模型或编辑保存时同步源站公开售价与生效拿货价'
                : `「价格同步」模式：本站销售价同步源站公开售价（无全站折扣按 1x 刊例原价），本站限价同步你的源站生效拿货价保底防亏 · 当前同步设置：${syncFreqText}`
            }
          >
            <span style={{ ...badgeStyle(syncActive ? 'success' : 'neutral'), ...pillBase }}>
              {syncActive ? <SyncOutlined style={{ fontSize: 10 }} /> : null}
              价格同步
            </span>
          </Tooltip>
          {syncStatusBadge}
        </>
      );
    }
    if (isFormulaMarkupMode(b.markup_mode)) {
      const isAdd = b.markup_mode === 'add';
      const valText = formatDiscountRate(b.markup_value);
      const pillLabel = isAdd ? `跟随加价 +${valText}` : `跟随加价 ×${valText}`;
      const formulaLabel = isAdd ? `源站成本 +${valText}` : `源站成本 ×${valText}`;
      const effective =
        b.auto_raise_both_effective ??
        isAutoRaiseBothEffective(
          selectedSource?.price_guard_mode,
          b.markup_mode,
          b.auto_raise_both_mode,
        );
      return (
        <>
          <Tooltip
            title={
              isExceptionOff
                ? `「跟随加价」公式（${formulaLabel}）· 已例外关闭自动同步，变动跟随不生效；仅手动刷新单模型或编辑保存时按公式重算`
                : `「跟随加价」动态规则：每次同步按「${formulaLabel}」自动重算本站倍率 · 当前同步设置：${syncFreqText}`
            }
          >
            <span style={{ ...badgeStyle(syncActive ? 'info' : 'neutral'), ...pillBase }}>
              {syncActive ? <RiseOutlined style={{ fontSize: 10 }} /> : null}
              {pillLabel}
            </span>
          </Tooltip>
          {!isExceptionOff ? (
            <Tooltip
              title={
                effective
                  ? `涨跌双向跟随（${formulaLabel}）：上游涨价按公式自动提价保毛利，降价按公式自动回落`
                  : '仅跟随降价：上游降价按公式回落，涨价不自动提价（按当前源站防亏护栏处理）'
              }
            >
              <span style={{ ...badgeStyle('outline'), ...pillBase, padding: '0 4px' }}>
                {effective ? '涨跌跟随' : '仅跟降价'}
              </span>
            </Tooltip>
          ) : null}
          {syncStatusBadge}
        </>
      );
    }
    return (
      <Tooltip title="「固定调价」模式：保存后锁定结算倍率，不随源站变动按公式浮动；上游涨价倒挂按当前源站护栏策略保护">
        <span style={{ ...badgeStyle('neutral'), ...pillBase }}>固定调价</span>
      </Tooltip>
    );
  };

  // 用户等级访问范围标签（仅在受限或白名单失效时展示，桌面与移动端共用）
  const renderAccessScopeBadge = (b: SourceModelBinding) => {
    const effMode = b.effective_access_mode ?? 0;
    const badge = (tone: 'danger' | 'info' | 'warning' | 'success', tip: string, text: string) => (
      <Tooltip title={tip}>
        <span
          style={{
            ...badgeStyle(tone),
            fontSize: 10,
            padding: '0 5px',
            borderRadius: 3,
            lineHeight: '16px',
            cursor: 'help',
          }}
        >
          {text}
        </span>
      </Tooltip>
    );
    if (effMode === -1) {
      return badge(
        'danger',
        '所选用户等级已被删除，为防误向全员开放已自动停止路由；请编辑此模型重新指定用户等级',
        '白名单失效(已停路由)',
      );
    }
    if (effMode === 1 || effMode === 2) {
      const { shortText, fullText } = accessGroupNames(
        effMode,
        b.effective_user_groups,
        b.effective_exclude_user_groups,
        userLevels,
        2,
      );
      return effMode === 1
        ? badge(
            'info',
            `指定用户等级：仅允许「${fullText || '指定等级'}」使用，已自动归入对应托管渠道分组`,
            `仅 ${shortText || '指定等级'}`,
          )
        : badge(
            'warning',
            `排除用户等级：「${fullText || '指定等级'}」不可使用，其余用户等级正常可用`,
            `排除 ${shortText || '指定等级'}`,
          );
    }
    return null;
  };

  // 自定义计费标签（本站模型已切换为非本源自动镜像计费规则时展示，桌面与移动端共用）
  const renderCustomBillingBadge = (b: SourceModelBinding) => {
    if (!b.custom_billing_rule) return null;
    const ruleName = b.local_billing_rule_name?.trim();
    const rulePid = b.local_billing_rule_pid?.trim();
    const ruleLabel = ruleName
      ? `${ruleName}${rulePid ? ` (PID: ${rulePid})` : ''}`
      : rulePid
        ? `PID: ${rulePid}`
        : '非本源镜像规则';
    const mismatchNote = b.billing_mismatch
      ? '；当前规则计费口径与上游不兼容或存在 0 价项，已触发成本倒挂保护'
      : '；巡检不会自动覆写该规则，毛利与防亏护栏按实际单价比例核验';
    return (
      <Tooltip title={`当前模型使用自定义计费规则「${ruleLabel}」${mismatchNote}`}>
        <span
          style={{
            ...badgeStyle(b.billing_mismatch ? 'danger' : 'warning'),
            fontSize: 10,
            padding: '0 5px',
            borderRadius: 3,
            lineHeight: '16px',
            cursor: 'help',
          }}
        >
          自定义计费
        </span>
      </Tooltip>
    );
  };

  const renderLocalClassFilterSection = <T extends number | string>(
    title: string,
    options: LocalClassFilterOption<T>[],
    selected: T | null,
    onChange: (val: T | null) => void,
  ) => {
    const totalCount = options.reduce((sum, opt) => sum + opt.count, 0);
    const allActive = selected === null;
    const pillStyle = (active: boolean, muted = false): React.CSSProperties => ({
      display: 'inline-flex',
      alignItems: 'center',
      gap: 4,
      padding: '2px 8px',
      minHeight: 24,
      borderRadius: 5,
      fontSize: 12,
      lineHeight: '18px',
      cursor: 'pointer',
      maxWidth: '100%',
      transition: 'all 0.12s ease',
      fontWeight: active ? 500 : 400,
      color: active ? ui.activeText : muted ? ui.textMuted : ui.textSecondary,
      background: active ? ui.activeBg : 'transparent',
      border: `1px ${!active && muted ? 'dashed' : 'solid'} ${active ? ui.activeBg : ui.border}`,
      opacity: !active && muted ? 0.72 : 1,
    });

    return (
      <div>
        <div
          style={{
            fontSize: 11.5,
            fontWeight: 500,
            color: ui.textSecondary,
            marginBottom: 6,
          }}
        >
          {title}
        </div>
        <div
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            gap: 5,
            maxHeight: 148,
            overflowY: 'auto',
            paddingRight: 2,
          }}
        >
          <button type="button" onClick={() => onChange(null)} style={pillStyle(allActive)}>
            <span>全部</span>
            <span
              style={{
                fontSize: 11,
                fontVariantNumeric: 'tabular-nums',
                color: allActive ? ui.activeSub : ui.textMuted,
              }}
            >
              {totalCount}
            </span>
          </button>
          {options.map((opt) => {
            const active = selected === opt.value;
            const muted = opt.count === 0;
            return (
              <button
                key={String(opt.value)}
                type="button"
                title={opt.label}
                onClick={() => onChange(active ? null : opt.value)}
                style={pillStyle(active, muted)}
              >
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {opt.label}
                </span>
                <span
                  style={{
                    fontSize: 11,
                    fontVariantNumeric: 'tabular-nums',
                    flexShrink: 0,
                    color: active ? ui.activeSub : ui.textMuted,
                  }}
                >
                  {opt.count}
                </span>
              </button>
            );
          })}
        </div>
      </div>
    );
  };

  const cardStyle: React.CSSProperties = {
    background: ui.surface,
    borderRadius: 8,
    border: `1px solid ${ui.border}`,
    padding: '14px 16px',
    marginBottom: 10,
  };

  const statTileStyle: React.CSSProperties = {
    background: ui.surfaceSubtle,
    borderRadius: 8,
    border: `1px solid ${ui.border}`,
    padding: '10px 14px',
  };

  const codePillStyle: React.CSSProperties = {
    display: 'inline-flex',
    alignItems: 'center',
    padding: '0 5px',
    borderRadius: 4,
    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
    fontSize: 11,
    lineHeight: '16px',
    background: ui.surfaceMuted,
    border: `1px solid ${ui.border}`,
    color: ui.text,
  };

  const effectiveSiteCurrencyCode =
    selectedSource?.site_currency || siteCurrencyCode || storeSiteCurrency.code;
  const effectiveSiteCurrencySymbol =
    selectedSource?.site_currency_symbol || siteCurrencySymbol || storeSiteCurrency.symbol;
  const activeSymbol = resolveCurrencySymbol(
    selectedSource?.remote_currency_symbol,
    selectedSource?.remote_currency,
    effectiveSiteCurrencySymbol,
  );
  const rawSourceFx =
    selectedSource?.effective_currency_rate ?? selectedSource?.currency_rate ?? 1.0;
  const isCrossCurrency = Boolean(selectedSource && !selectedSource.currency_same);
  // 跨币种自动汇率模式下若尚未拉取到实时汇率且无手动备份汇率（effective_currency_rate 仍为兜底 1.0），不把美元数字伪装成本币符号
  const isUnresolvedAutoFx = Boolean(
    isCrossCurrency &&
      selectedSource?.currency_rate_mode !== 'manual' &&
      selectedSource?.fx_live_rate === null &&
      Math.abs(rawSourceFx - 1.0) <= 1e-6,
  );
  const hasValidCrossFx = isCrossCurrency && !isUnresolvedAutoFx;
  const sourceFxRate =
    hasValidCrossFx && Number.isFinite(rawSourceFx) && rawSourceFx > 0 ? rawSourceFx : 1.0;
  const showSourceCurrency =
    isCrossCurrency && (isUnresolvedAutoFx || priceCurrencyMode === 'source');
  const isSiteConverted = hasValidCrossFx && !showSourceCurrency;
  const displayCurrencyScale = isSiteConverted ? sourceFxRate : 1.0;
  const displayCurrencySymbol = showSourceCurrency
    ? activeSymbol
    : effectiveSiteCurrencySymbol || activeSymbol;
  const remoteCurrencyCode = selectedSource?.remote_currency || '';
  const cleanFxText = Number.isFinite(sourceFxRate)
    ? Number(sourceFxRate.toFixed(6)).toString()
    : '1';
  const fxNoteText =
    remoteCurrencyCode && effectiveSiteCurrencyCode
      ? `1 ${remoteCurrencyCode} = ${cleanFxText} ${effectiveSiteCurrencyCode}`
      : `汇率 ×${cleanFxText}`;
  const priceFormatOptions: PriceCurrencyFormatOptions = isSiteConverted
    ? { scale: displayCurrencyScale, converted: true, fxNote: fxNoteText }
    : { scale: 1, converted: false };
  const siteToggleTag =
    effectiveSiteCurrencySymbol && effectiveSiteCurrencySymbol !== activeSymbol
      ? effectiveSiteCurrencySymbol
      : effectiveSiteCurrencyCode;
  const sourceToggleTag =
    activeSymbol && activeSymbol !== effectiveSiteCurrencySymbol
      ? activeSymbol
      : remoteCurrencyCode;
  const renderCurrencyModeToggle = (compactMobile = false) => {
    if (!isCrossCurrency) return null;
    if (isUnresolvedAutoFx) {
      return (
        <Tooltip title="后台「支付设置」暂未获取到实时汇率，当前暂按源站原始货币展示；点击配置手动汇率">
          <button
            type="button"
            onClick={() => selectedSource && openEditModal(selectedSource)}
            style={{
              ...badgeStyle('warning'),
              fontSize: compactMobile ? 11 : 10,
              padding: compactMobile ? '1px 7px' : '0 6px',
              lineHeight: compactMobile ? '18px' : '16px',
              cursor: 'pointer',
            }}
          >
            缺汇率 · 源站{sourceToggleTag ? ` ${sourceToggleTag}` : ''}
          </button>
        </Tooltip>
      );
    }
    return (
      <Tooltip
        title={`当前汇率 ${fxNoteText}，默认按本站货币折算展示，可切换查看源站原始货币`}
      >
        <div
          role="group"
          aria-label="计费货币展示切换"
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            padding: 1,
            borderRadius: compactMobile ? 6 : 5,
            background: ui.surfaceMuted,
            border: `1px solid ${ui.border}`,
            lineHeight: 1,
            flexShrink: 0,
          }}
        >
          {(
            [
              { key: 'site' as const, label: siteToggleTag ? `本站 ${siteToggleTag}` : '本站' },
              { key: 'source' as const, label: sourceToggleTag ? `源站 ${sourceToggleTag}` : '源站' },
            ]
          ).map((opt) => {
            const active = priceCurrencyMode === opt.key;
            return (
              <button
                key={opt.key}
                type="button"
                onClick={() => setPriceCurrencyMode(opt.key)}
                style={{
                  border: 'none',
                  borderRadius: compactMobile ? 5 : 4,
                  padding: compactMobile ? '3px 8px' : '2px 6px',
                  fontSize: compactMobile ? 11.5 : 10.5,
                  lineHeight: compactMobile ? '16px' : '14px',
                  fontWeight: active ? 600 : 400,
                  cursor: 'pointer',
                  transition: 'all 0.12s ease',
                  background: active ? ui.activeBg : 'transparent',
                  color: active ? ui.activeText : ui.textSecondary,
                  whiteSpace: 'nowrap',
                }}
              >
                {opt.label}
              </button>
            );
          })}
        </div>
      </Tooltip>
    );
  };
  const selectedCreditLimit =
    selectedSource &&
    selectedSource.account_api_supported !== 0 &&
    hasPositiveCreditLimit(selectedSource.remote_credit_limit)
      ? selectedSource.remote_credit_limit
      : null;

  const modelColumns: ColumnsType<RemoteModelItem> = [
    {
      title: 'MID',
      key: 'mid',
      width: 118,
      render: (_, m) => {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        const displayMid =
          b?.local_mid ||
          (selectedSource?.source_code && m.mid
            ? `${selectedSource.source_code}-${m.mid}`
            : m.mid);
        if (!displayMid) {
          return <Text type="secondary" style={{ fontSize: 12 }}>-</Text>;
        }
        return (
          <code
            style={{
              ...codePillStyle,
              cursor: 'pointer',
              fontSize: 11.5,
              whiteSpace: 'nowrap',
            }}
            onClick={() => void handleCopy(displayMid, '模型 MID')}
          >
            {displayMid}
          </code>
        );
      },
    },
    {
      title: '源站模型',
      key: 'model',
      width: 260,
      render: (_, m) => {
        const metaParts = [m.provider, m.api_provider, m.category]
          .map((s) => s?.trim())
          .filter((s): s is string => Boolean(s));
        const displayName = m.display_name || m.model_id;
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, minWidth: 0, lineHeight: 1.3 }}>
              <Text
                strong
                title={displayName}
                style={{
                  fontSize: 11.5,
                  color: ui.text,
                  lineHeight: 1.3,
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  display: 'block',
                }}
              >
                {displayName}
              </Text>
            </div>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 6,
                flexWrap: 'nowrap',
                minWidth: 0,
                lineHeight: 1.25,
              }}
            >
              <code
                style={{
                  ...codePillStyle,
                  cursor: 'pointer',
                  fontSize: 10.5,
                  maxWidth: '100%',
                  whiteSpace: 'nowrap',
                }}
                onClick={() => void handleCopy(m.model_id, '模型 ID')}
              >
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {m.model_id}
                </span>
                <CopyOutlined style={{ marginLeft: 4, fontSize: 9.5, opacity: 0.5, flexShrink: 0 }} />
              </code>
            </div>
            {metaParts.length > 0 || m.billing_invalid ? (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 4,
                  flexWrap: 'wrap',
                  lineHeight: 1.25,
                }}
              >
                {metaParts.map((tag, idx) => (
                  <span
                    key={`${tag}-${idx}`}
                    style={{
                      ...badgeStyle('neutral'),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                      fontWeight: 400,
                    }}
                  >
                    {tag}
                  </span>
                ))}
                {m.billing_invalid ? (
                  <span
                    style={{
                      ...badgeStyle('danger'),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                    }}
                  >
                    计费无效
                  </span>
                ) : null}
              </div>
            ) : null}
          </div>
        );
      },
    },
    {
      title: isCrossCurrency ? (
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 8,
            flexWrap: 'nowrap',
            whiteSpace: 'nowrap',
          }}
        >
          <span>计费与拿货价</span>
          {renderCurrencyModeToggle(false)}
        </div>
      ) : (
        '计费与拿货价'
      ),
      key: 'pricing',
      width: 268,
      render: (_, m) => {
        if (m.mid && !snapshotByMid.has(m.mid)) {
          return (
            <span style={{ fontSize: 11.5, color: ui.textMuted }}>
              上游已下架，暂无最新定价
            </span>
          );
        }
        const parsed = parseRemoteModelBilling(m.billing, m.discounts, m.category);
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, lineHeight: 1.25 }}>
              <span style={{ fontSize: 11, color: ui.textMuted }}>
                {m.billing_invalid ? '未配置有效计费' : parsed.ruleLabel}
              </span>
              {m.billing ? (
                <Popover
                  trigger="click"
                  title={`${m.model_id} · 完整计费明细`}
                  content={
                    <Space vertical size={10} style={{ maxWidth: 480 }}>
                      {parsed.entries.length > 0
                        ? renderPriceEntriesPopover(
                            parsed.entries,
                            displayCurrencySymbol,
                            isLight,
                            priceFormatOptions,
                          )
                        : null}
                      <details>
                        <summary style={{ cursor: 'pointer', fontSize: 11.5, opacity: 0.7 }}>
                          查看原始计费配置
                        </summary>
                        <pre
                          style={{
                            margin: '6px 0 0',
                            maxWidth: 440,
                            maxHeight: 240,
                            overflow: 'auto',
                            fontSize: 11,
                          }}
                        >
                          {JSON.stringify(
                            {
                              ...m.billing,
                              pricing_tiers:
                                parsed.parsedTiers.length > 0
                                  ? parsed.parsedTiers
                                  : m.billing.pricing_tiers,
                              extended_config:
                                parsed.parsedExtended ?? m.billing.extended_config,
                            },
                            null,
                            2,
                          )}
                        </pre>
                      </details>
                    </Space>
                  }
                >
                  <InfoCircleOutlined
                    style={{ cursor: 'pointer', fontSize: 11.5, color: ui.textMuted }}
                  />
                </Popover>
              ) : null}
            </div>
            {renderCompactPriceList(
              parsed.entries,
              displayCurrencySymbol,
              isLight,
              priceFormatOptions,
            )}
          </div>
        );
      },
    },
    {
      title: '源站折扣',
      key: 'discounts',
      width: 195,
      render: (_, m) => {
        const d = m.discounts;
        if (!d) return <span style={{ fontSize: 12, color: ui.textMuted }}>--</span>;
        const siteResEntries =
          d.resolution_discounts && typeof d.resolution_discounts === 'object'
            ? Object.entries(d.resolution_discounts)
            : [];
        const userResEntries =
          d.user_model_resolution_discounts && typeof d.user_model_resolution_discounts === 'object'
            ? Object.entries(d.user_model_resolution_discounts)
            : [];
        const upstreamProfile = resolveUpstreamDiscountProfile(d);
        const scheduleSlots = parseDiscountScheduleSlots(
          d.effective_discount_schedule || d.discount_schedule,
        );
        const eff = d.effective_discount ?? 1;
        const hasDiscount = Math.abs(eff - 1) > 1e-6;
        const isChatCat =
          (m.category || '').toLowerCase().includes('chat') || (m.category || '').includes('聊天');
        const cacheReadEff =
          isChatCat &&
          d.cache_read_effective_discount !== null &&
          d.cache_read_effective_discount !== undefined &&
          Number.isFinite(d.cache_read_effective_discount)
            ? d.cache_read_effective_discount
            : null;
        const hasDistinctCacheRead = cacheReadEff !== null && Math.abs(cacheReadEff - eff) > 1e-6;
        const showBaseGlobal =
          d.base_global_discount !== null &&
          d.base_global_discount !== undefined &&
          d.global_discount !== undefined &&
          Math.abs(d.base_global_discount - d.global_discount) > 1e-6;

        const breakdownParts: string[] = [];
        if (d.global_discount_enabled === 1 && d.global_discount !== undefined) {
          breakdownParts.push(
            `刊例折扣 ${showBaseGlobal ? `${formatDiscount(d.base_global_discount)}→` : ''}${formatDiscount(d.global_discount)}`,
          );
        }
        if (
          d.user_level_discount !== null &&
          d.user_level_discount !== undefined &&
          Math.abs(d.user_level_discount - 1) > 1e-6
        ) {
          breakdownParts.push(`等级 ${formatDiscount(d.user_level_discount)}`);
        }
        if (
          upstreamProfile.scheduleKind === 'limited' &&
          upstreamProfile.limitedDiscount !== null
        ) {
          breakdownParts.push(`限时 ${formatDiscount(upstreamProfile.limitedDiscount)}`);
        }
        if (hasDistinctCacheRead && cacheReadEff !== null) {
          breakdownParts.push(`读缓 ${formatDiscount(cacheReadEff)}`);
        }
        const endAtLabel =
          d.user_model_discount_end_at ||
          (upstreamProfile.scheduleKind === 'limited' ? upstreamProfile.endAt : '');
        if (endAtLabel) {
          breakdownParts.push(`至 ${endAtLabel}`);
        }
        const totalResCount = siteResEntries.length + userResEntries.length;

        return (
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              gap: 2,
              lineHeight: 1.35,
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'baseline', gap: 6, flexWrap: 'wrap' }}>
              <span style={{ display: 'inline-flex', alignItems: 'baseline', gap: 4 }}>
                <span style={{ fontSize: 11.5, color: ui.textMuted }}>
                  {hasDiscount ? '生效' : '原价'}
                </span>
                <span
                  style={{
                    fontSize: 13,
                    fontWeight: 600,
                    color: hasDiscount ? ui.text : ui.textSecondary,
                  }}
                >
                  {hasDiscount ? formatDiscount(eff) : '1x'}
                </span>
              </span>
              {d.user_model_discount !== null && d.user_model_discount !== undefined ? (
                <span
                  style={{
                    fontSize: 11.5,
                    fontWeight: 500,
                    color: ui.okText,
                  }}
                >
                  · 专属 {formatDiscount(d.user_model_discount)}
                  {d.user_model_discount_limited ? ' (底价)' : ''}
                </span>
              ) : d.user_model_cache_read_discount !== null &&
                d.user_model_cache_read_discount !== undefined ? (
                <span
                  style={{
                    fontSize: 11.5,
                    fontWeight: 500,
                    color: ui.okText,
                  }}
                >
                  · 专属读缓 {formatDiscount(d.user_model_cache_read_discount)}
                </span>
              ) : null}
            </div>

            {breakdownParts.length > 0 ? (
              <span
                style={{
                  fontSize: 11.5,
                  color: ui.textMuted,
                }}
              >
                {breakdownParts.join(' · ')}
              </span>
            ) : null}

            {scheduleSlots.length > 0 || totalResCount > 0 ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginTop: 1 }}>
                {scheduleSlots.length > 0 ? (
                  <Popover
                    trigger="click"
                    title={`${m.model_id} · 时段/峰谷折扣计划 (${scheduleSlots.length} 档)`}
                    content={renderDiscountSchedulePopover(scheduleSlots, isLight)}
                  >
                    <span
                      style={{
                        fontSize: 11,
                        color: ui.textSecondary,
                        cursor: 'pointer',
                        textDecoration: 'underline',
                        textUnderlineOffset: 2,
                      }}
                    >
                      时段 {scheduleSlots.length}档
                    </span>
                  </Popover>
                ) : null}
                {totalResCount > 0 ? (
                  <Popover
                    trigger="click"
                    title={`${m.model_id} · 分辨率折扣`}
                    content={
                      <Space vertical size={6} style={{ fontSize: 12 }}>
                        {siteResEntries.length > 0 ? (
                          <div>
                            <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginBottom: 4 }}>
                              全站分辨率折扣
                            </Text>
                            <Space size={4} wrap>
                              {siteResEntries.map(([res, rate]) => (
                                <span key={`sres-${res}`} style={badgeStyle('neutral')}>
                                  {res.toUpperCase()} {formatDiscount(rate)}
                                </span>
                              ))}
                            </Space>
                          </div>
                        ) : null}
                        {userResEntries.length > 0 ? (
                          <div>
                            <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginBottom: 4 }}>
                              专属分辨率折扣
                            </Text>
                            <Space size={4} wrap>
                              {userResEntries.map(([res, rate]) => (
                                <span key={`ures-${res}`} style={badgeStyle('success')}>
                                  {res.toUpperCase()} {formatDiscount(rate)}
                                </span>
                              ))}
                            </Space>
                          </div>
                        ) : null}
                      </Space>
                    }
                  >
                    <span
                      style={{
                        fontSize: 11,
                        color: ui.textSecondary,
                        cursor: 'pointer',
                        textDecoration: 'underline',
                        textUnderlineOffset: 2,
                      }}
                    >
                      分辨率 {totalResCount}项
                    </span>
                  </Popover>
                ) : null}
              </div>
            ) : null}
          </div>
        );
      },
    },
    {
      title: '本站售卖与毛利',
      key: 'resale',
      width: 270,
      filtered: hasLocalClassFilter,
      filterDropdown: ({ confirm }) => (
        <div
          style={{
            padding: 12,
            width: 340,
            maxWidth: 'calc(100vw - 32px)',
            display: 'flex',
            flexDirection: 'column',
            gap: 12,
          }}
        >
          {accessBucketOptions.length > 1
            ? renderLocalClassFilterSection(
                '访问用户组（渠道分桶）',
                accessBucketOptions,
                accessBucketFilter,
                setAccessBucketFilter,
              )
            : null}
          {renderLocalClassFilterSection(
            '本站官方服务商（品牌）',
            localProviderOptions,
            localProviderFilter,
            setLocalProviderFilter,
          )}
          {renderLocalClassFilterSection(
            '本站模型类型',
            localTypeOptions,
            localTypeFilter,
            setLocalTypeFilter,
          )}
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              gap: 8,
              paddingTop: 8,
              borderTop: `1px solid ${ui.border}`,
            }}
          >
            <Button
              size="small"
              disabled={!hasLocalClassFilter}
              onClick={() => {
                setLocalProviderFilter(null);
                setLocalTypeFilter(null);
                setAccessBucketFilter(null);
                confirm();
              }}
            >
              重置
            </Button>
            <Button type="primary" size="small" onClick={() => confirm()}>
              确定
            </Button>
          </div>
        </div>
      ),
      filterIcon: () =>
        hasLocalClassFilter ? (
          <FilterFilled style={{ color: '#1677ff' }} />
        ) : (
          <FilterOutlined />
        ),
      render: (_, m) => {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        const allowed = isModelAllowedByToken(
          selectedSource?.llm_token_allowed_models,
          m.model_id,
        );
        const isMirrorExcluded = Boolean(
          isCurrentSourceMirror && m.mid && mirrorExcludedSet.has(m.mid),
        );
        if (!b) {
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
              {isMirrorExcluded ? (
                <Tooltip title="该模型已加入源站镜像屏蔽黑名单，镜像巡检将保持其下架">
                  <span style={{ ...badgeStyle('warning'), width: 'fit-content', cursor: 'help' }}>
                    镜像已屏蔽
                  </span>
                </Tooltip>
              ) : (
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 6,
                    fontSize: 12,
                    color: ui.textMuted,
                  }}
                >
                  <span
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: '50%',
                      border: `1.5px solid ${ui.borderStrong}`,
                    }}
                  />
                  未上架
                </span>
              )}
              {selectedSource?.llm_key_verified === 1 && !allowed ? (
                <Tooltip title="该模型不在已绑定的大模型调用 API 密钥白名单中">
                  <span style={{ ...badgeStyle('warning'), width: 'fit-content', cursor: 'help' }}>
                    调用密钥未授权
                  </span>
                </Tooltip>
              ) : null}
            </div>
          );
        }
        const upstreamProfile = resolveUpstreamDiscountProfile(m.discounts);
        const syncSched = b.sync_discount_schedule !== 0;
        const billingInf = b.billing_inflation ?? 1.0;
        const billingMismatch = Boolean(b.billing_mismatch);
        const baseRemoteRate = m.discounts
          ? syncSched
            ? upstreamProfile.regularRate
            : upstreamProfile.peakRate
          : (b.last_remote_effective_discount ?? 1.0);
        // 本源镜像计费规则已按汇率折算为本站币种单价（billingInf 已含跨币种/规则差价核验），此处直接按纯折扣口径核算
        const costRate = Math.round(baseRemoteRate * billingInf * 10000) / 10000;
        const hasFloor = b.local_site_discount_enabled === 1 && b.local_site_discount > 0;
        const floorRate = hasFloor ? b.local_site_discount : null;
        const marginPct =
          !billingMismatch && floorRate !== null && floorRate > 0
            ? ((floorRate - costRate) / floorRate) * 100
            : null;
        const rawRetailRate =
          b.local_global_discount_enabled === 1 && b.local_global_discount > 0
            ? Math.min(1.0, b.local_global_discount)
            : 1.0;
        const effectiveRetailRate =
          floorRate !== null ? Math.max(floorRate, rawRetailRate) : rawRetailRate;
        const retailMarginPct =
          !billingMismatch &&
          floorRate !== null &&
          effectiveRetailRate > floorRate + 1e-6 &&
          effectiveRetailRate > 0
            ? ((effectiveRetailRate - costRate) / effectiveRetailRate) * 100
            : null;
        const isInverted =
          b.cost_inverted === 1 ||
          billingMismatch ||
          (floorRate === null ? costRate > 1e-6 : floorRate < costRate - 1e-6);

        const statusMeta = getBindingStatusMeta(b);

        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2.5, lineHeight: 1.25 }}>
            {/* 第一排：本站折扣标签（API限价 + 全站折扣 + 自动提底价+售价 + 用户组范围 + 自定义计费 + 活动同步标识） */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
              {renderLocalDiscountBadges(b)}
              {renderAutoRaiseBadge(b)}
              {renderAccessScopeBadge(b)}
              {renderCustomBillingBadge(b)}
              {upstreamProfile.hasDynamicSchedule ? (
                <Tooltip
                  title={
                    syncSched
                      ? '已同步上游分时段/限时折扣计划，每次同步自动按加价公式刷新'
                      : `已按上游峰值成本 ${formatDiscount(upstreamProfile.peakRate * billingInf)} 保底防亏，不同步活动排期`
                  }
                >
                  <span
                    style={{
                      ...badgeStyle('neutral'),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                      cursor: 'help',
                    }}
                  >
                    {syncSched
                      ? upstreamProfile.scheduleKind === 'limited'
                        ? '限时同步'
                        : '分时段同步'
                      : '峰值保底'}
                  </span>
                </Tooltip>
              ) : null}
            </div>
            {b.local_model_name ? (
              <span
                title={b.local_model_name}
                style={{
                  fontSize: 11,
                  fontWeight: 500,
                  color: ui.textSecondary,
                  whiteSpace: 'nowrap',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  display: 'block',
                }}
              >
                {b.local_model_name}
              </span>
            ) : null}
            {b.local_model_key ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'nowrap', minWidth: 0 }}>
                <span
                  onClick={() => void handleCopy(b.local_model_key, '本站模型 ID')}
                  title={`${b.local_model_key}（点击复制）`}
                  style={{
                    fontFamily: ui.mono,
                    fontSize: 10.5,
                    color: ui.textMuted,
                    whiteSpace: 'nowrap',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    minWidth: 0,
                    cursor: 'pointer',
                  }}
                >
                  {b.local_model_key}
                </span>
                {b.local_model_key !== m.model_id ? (
                  <Tooltip title={`已改名映射：客户端请求 ${b.local_model_key} 时自动转发至上游原始 ID ${m.model_id}`}>
                    <span style={{ ...badgeStyle('outline'), fontSize: 10, padding: '0 4px', lineHeight: '15px', cursor: 'help', flexShrink: 0 }}>
                      别名映射
                    </span>
                  </Tooltip>
                ) : null}
              </div>
            ) : null}
            {(() => {
              const localClassParts = [
                b.local_provider_name,
                b.local_api_provider_name,
                b.local_type_name,
              ]
                .map((s) => s?.trim())
                .filter((s): s is string => Boolean(s));
              if (localClassParts.length === 0) return null;
              return (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 4,
                    flexWrap: 'wrap',
                    lineHeight: 1.25,
                    marginTop: 1,
                  }}
                >
                  {localClassParts.map((tag, idx) => (
                    <span
                      key={`${tag}-${idx}`}
                      style={{
                        ...badgeStyle('neutral'),
                        fontSize: 10.5,
                        padding: '0 5px',
                        lineHeight: '16px',
                        fontWeight: 400,
                      }}
                    >
                      {tag}
                    </span>
                  ))}
                </div>
              );
            })()}
            {/* 最底部：售卖状态标签 + 镜像屏蔽标签 + 毛利百分比标签 */}
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap', marginTop: 2 }}>
              {statusMeta.tip ? (
                <Tooltip title={statusMeta.tip}>
                  <span
                    style={{
                      ...badgeStyle(statusMeta.tone),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                      cursor: 'help',
                    }}
                  >
                    {statusMeta.label}
                  </span>
                </Tooltip>
              ) : (
                <span
                  style={{
                    ...badgeStyle(statusMeta.tone),
                    fontSize: 10.5,
                    padding: '0 5px',
                    lineHeight: '16px',
                  }}
                >
                  {statusMeta.label}
                </span>
              )}
              {isMirrorExcluded ? (
                <Tooltip title="该模型已加入源站镜像屏蔽黑名单，镜像巡检将保持其下架">
                  <span
                    style={{
                      ...badgeStyle('warning'),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                      cursor: 'help',
                    }}
                  >
                    镜像已屏蔽
                  </span>
                </Tooltip>
              ) : null}
              {!hasFloor ? (
                <span style={{ ...badgeStyle('danger'), fontSize: 10.5, padding: '0 5px', lineHeight: '16px' }}>
                  无底价保护
                </span>
              ) : isInverted ? (
                <span style={{ ...badgeStyle('danger'), fontSize: 10.5, padding: '0 5px', lineHeight: '16px' }}>
                  成本倒挂
                </span>
              ) : retailMarginPct !== null && marginPct !== null ? (
                <Tooltip
                  title={`限价底价毛利 ${marginPct >= 0 ? '+' : ''}${marginPct.toFixed(1)}% · 普通用户公开售价毛利 ${retailMarginPct >= 0 ? '+' : ''}${retailMarginPct.toFixed(1)}%`}
                >
                  <span
                    style={{
                      ...badgeStyle(retailMarginPct >= 10 ? 'success' : 'warning'),
                      fontSize: 10.5,
                      padding: '0 5px',
                      lineHeight: '16px',
                      cursor: 'help',
                    }}
                  >
                    {`底 ${marginPct >= 0 ? '+' : ''}${marginPct.toFixed(1)}% · 售 ${retailMarginPct >= 0 ? '+' : ''}${retailMarginPct.toFixed(1)}%`}
                  </span>
                </Tooltip>
              ) : (
                <span
                  style={{
                    ...badgeStyle(marginPct !== null && marginPct >= 10 ? 'success' : 'warning'),
                    fontSize: 10.5,
                    padding: '0 5px',
                    lineHeight: '16px',
                  }}
                >
                  {marginPct !== null ? `${marginPct >= 0 ? '+' : ''}${marginPct.toFixed(1)}%` : '--'}
                </span>
              )}
            </div>
          </div>
        );
      },
    },
    {
      title: '操作',
      key: 'actions',
      width: 204,
      align: 'right',
      fixed: 'right',
      render: (_, m) => {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        const canPublish = selectedSource?.llm_key_verified === 1;
        const allowed = isModelAllowedByToken(
          selectedSource?.llm_token_allowed_models,
          m.model_id,
        );
        const publishDisabled = Boolean(m.billing_invalid || !m.mid || !allowed);
        const isRefreshingRow = refreshingModelKeys.has(
          buildModelRefreshKey(selectedSource?.id, m),
        );
        const isMirrorExcluded = Boolean(m.mid && mirrorExcludedSet.has(m.mid));
        return (
          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'flex-end',
              gap: 5,
            }}
          >
            {isCurrentSourceMirror ? (
              m.mid ? (
                <Tooltip
                  title={
                    isMirrorExcluded
                      ? '取消屏蔽（恢复源站镜像同步上架）'
                      : '镜像屏蔽（保持下架，巡检不再自动上架）'
                  }
                >
                  <span style={{ display: 'inline-flex' }}>
                    <button
                      type="button"
                      className={`tkeapi-action-icon-btn${isMirrorExcluded ? '' : ' tkeapi-action-danger'}`}
                      aria-label={isMirrorExcluded ? '取消屏蔽' : '镜像屏蔽'}
                      disabled={togglingExcluded}
                      onClick={() =>
                        m.mid && void handleToggleMirrorExcluded([m.mid], !isMirrorExcluded)
                      }
                    >
                      {isMirrorExcluded ? (
                        <UndoOutlined style={{ fontSize: 13 }} />
                      ) : (
                        <StopOutlined style={{ fontSize: 13 }} />
                      )}
                    </button>
                  </span>
                </Tooltip>
              ) : null
            ) : isCurrentSourceLockedByMirror ? null : !b ? (
              canPublish ? (
                <Tooltip
                  title={
                    m.billing_invalid
                      ? '上游计费无效，无法上架'
                      : !m.mid
                        ? '缺少唯一 MID，无法上架'
                        : !allowed
                          ? '该模型不在已绑定调用密钥白名单中'
                          : '上架模型'
                  }
                >
                  <span style={{ display: 'inline-flex' }}>
                    <button
                      type="button"
                      className="tkeapi-action-icon-btn"
                      aria-label="上架模型"
                      disabled={publishDisabled}
                      onClick={() => openPublishModal([m], 'publish')}
                    >
                      <CloudUploadOutlined style={{ fontSize: 13 }} />
                    </button>
                  </span>
                </Tooltip>
              ) : null
            ) : (
              <>
                {m.mid && snapshotByMid.has(m.mid) ? (
                  <Tooltip title="编辑">
                    <button
                      type="button"
                      className="tkeapi-action-icon-btn"
                      aria-label="编辑"
                      onClick={() => openPublishModal([m], 'publish')}
                    >
                      <EditOutlined style={{ fontSize: 13 }} />
                    </button>
                  </Tooltip>
                ) : null}
                <Popconfirm
                  title={`确认移除「${m.display_name || m.model_id}」？`}
                  description="将删除本站模型、解绑路由并清理无引用计费规则；如仅需临时停售请在编辑弹窗中关闭售卖开关。"
                  okText="确认移除"
                  okButtonProps={{ danger: true }}
                  cancelText="取消"
                  onConfirm={() => m.mid && void handleUnpublishModels([m.mid], true)}
                >
                  <Tooltip title="移除（删除本站模型）">
                    <button
                      type="button"
                      className="tkeapi-action-icon-btn tkeapi-action-danger"
                      aria-label="移除模型"
                    >
                      <DeleteOutlined style={{ fontSize: 13 }} />
                    </button>
                  </Tooltip>
                </Popconfirm>
              </>
            )}
            <Tooltip title={isCurrentSourceLockedByMirror ? '当前站点已开启其他源站镜像，已锁定刷新' : '手动同步源'}>
              <span style={{ display: 'inline-flex' }}>
                <button
                  type="button"
                  className="tkeapi-action-icon-btn"
                  aria-label="手动同步源"
                  disabled={isRefreshingRow || syncingActive || isCurrentSourceLockedByMirror}
                  onClick={() => void handleRefreshSingleModel(m)}
                >
                  <SyncOutlined spin={isRefreshingRow} style={{ fontSize: 13 }} />
                </button>
              </span>
            </Tooltip>
            {m.mid && snapshotByMid.has(m.mid) ? (
              <Tooltip title="复制到站点运营模型">
                <button
                  type="button"
                  className="tkeapi-action-icon-btn"
                  aria-label="复制到站点运营模型"
                  onClick={() => setCopyLocalModel(m)}
                >
                  <CopyOutlined style={{ fontSize: 13 }} />
                </button>
              </Tooltip>
            ) : null}
            {m.mid && snapshotByMid.has(m.mid) ? (
              <Tooltip title="查看详细">
                <button
                  type="button"
                  className="tkeapi-action-icon-btn"
                  aria-label="查看详细"
                  onClick={() => setInspectModel(m)}
                >
                  <EyeOutlined style={{ fontSize: 13 }} />
                </button>
              </Tooltip>
            ) : null}
            <Tooltip title="价格历史">
              <button
                type="button"
                className="tkeapi-action-icon-btn"
                aria-label="价格历史"
                onClick={() => handleInspectModelHistory(m.mid || m.model_id)}
              >
                <HistoryOutlined style={{ fontSize: 13 }} />
              </button>
            </Tooltip>
          </div>
        );
      },
    },
  ];

  const historyColumns: ColumnsType<RemotePriceHistoryItem> = [
    {
      title: '时间',
      dataIndex: 'created_at',
      key: 'created_at',
      width: 185,
      render: (val?: string) => (
        <span
          style={{ fontSize: 12, color: ui.textSecondary, fontVariantNumeric: 'tabular-nums' }}
          className="whitespace-nowrap"
        >
          {val || '--'}
        </span>
      ),
    },
    {
      title: '模型',
      key: 'model',
      width: 260,
      render: (_, item) => {
        const meta = [item.provider_name, item.type_name].filter(Boolean).join(' · ');
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text strong style={{ fontSize: 12.5, color: ui.text }}>
                {item.model_name || item.model_key || item.mid || '--'}
              </Text>
              {meta ? <span style={{ fontSize: 11, color: ui.textMuted }}>{meta}</span> : null}
            </div>
            {item.model_key || item.mid ? (
              <span
                style={{
                  fontSize: 11,
                  color: ui.textMuted,
                  fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                }}
              >
                {[item.model_key, item.mid ? `MID ${item.mid}` : ''].filter(Boolean).join(' · ')}
              </span>
            ) : null}
          </div>
        );
      },
    },
    {
      title: '类型',
      dataIndex: 'change_type',
      key: 'change_type',
      width: 84,
      render: (val?: string) => (
        <span style={badgeStyle(val === 'price' ? 'warning' : 'neutral')}>
          {val === 'price' ? '调价' : val === 'discount' ? '折扣' : val || '变更'}
        </span>
      ),
    },
    {
      title: '变更摘要',
      dataIndex: 'change_summary',
      key: 'change_summary',
      render: (val?: string, item?: RemotePriceHistoryItem) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <span style={{ fontSize: 12.5, color: ui.text }}>{val || '--'}</span>
          {item &&
          item.previous_discount !== null &&
          item.previous_discount !== undefined &&
          item.current_discount !== null &&
          item.current_discount !== undefined ? (
            <span
              style={{ fontSize: 11.5, color: ui.textMuted, fontVariantNumeric: 'tabular-nums' }}
            >
              折扣：{formatDiscount(item.previous_discount)} → {formatDiscount(item.current_discount)}
            </span>
          ) : null}
        </div>
      ),
    },
  ];

  const renderSourceTabPill = (src: TkeapiModelSource, mobile: boolean) => {
    const isSelected = selectedSource?.id === src.id;
    // 选中态与页面明暗反色（暗色模式白底、浅色模式黑底），据此保证内嵌标签对比度
    const pillBgIsLight = isSelected ? !isLight : isLight;
    const syncTone = SOURCE_SYNC_TONES[src.last_sync_status || ''];
    const syncLabel = syncTone?.label ?? '未同步';
    const li = pillBgIsLight ? 1 : 0;
    const syncStyle: React.CSSProperties = syncTone
      ? {
          background: `rgba(${syncTone.rgb}, ${syncTone.bgA[li]})`,
          borderColor: `rgba(${syncTone.rgb}, ${syncTone.bdA[li]})`,
          color: syncTone.fg[li],
        }
      : {
          background: 'transparent',
          borderColor: pillBgIsLight ? 'rgba(9, 9, 11, 0.16)' : 'rgba(255, 255, 255, 0.16)',
          color: pillBgIsLight ? '#52525b' : '#a1a1aa',
        };
    const subtleTagBase: React.CSSProperties = {
      fontSize: mobile ? 11.5 : 10.5,
      lineHeight: mobile ? '17px' : '16px',
      padding: mobile ? '0 5px' : '0 4px',
      borderRadius: 4,
      background: pillBgIsLight ? 'rgba(9, 9, 11, 0.07)' : 'rgba(255, 255, 255, 0.12)',
      color: pillBgIsLight ? '#3f3f46' : '#d4d4d8',
    };

    return (
      <button
        key={src.id}
        type="button"
        onClick={() => handleSelectSource(src)}
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 6,
          height: mobile ? 36 : 28,
          padding: mobile ? '0 10px' : '0 9px',
          borderRadius: mobile ? 8 : 6,
          cursor: 'pointer',
          flexShrink: mobile ? 0 : undefined,
          whiteSpace: 'nowrap',
          transition: 'all 0.15s ease',
          fontVariantNumeric: 'tabular-nums',
          background: isSelected ? ui.activeBg : ui.surface,
          border:
            src.mirror_enabled === 1
              ? `1.5px solid ${isSelected ? '#6366f1' : isLight ? 'rgba(79, 70, 229, 0.5)' : 'rgba(129, 140, 248, 0.55)'}`
              : `1px solid ${isSelected ? ui.activeBg : ui.border}`,
          boxShadow:
            src.mirror_enabled === 1
              ? isSelected
                ? '0 0 0 2px rgba(99, 102, 241, 0.28), 0 2px 10px rgba(79, 70, 229, 0.24)'
                : '0 0 0 1px rgba(99, 102, 241, 0.16)'
              : undefined,
          opacity: src.is_enabled === 0 ? 0.65 : 1,
        }}
      >
        <span
          style={{
            fontSize: mobile ? 14 : 12.5,
            fontWeight: isSelected ? 600 : 500,
            maxWidth: mobile ? 150 : 140,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            color: isSelected ? ui.activeText : ui.text,
          }}
        >
          {src.name}
        </span>
        {src.mirror_enabled === 1 ? (
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              fontSize: mobile ? 11.5 : 10.5,
              lineHeight: mobile ? '18px' : '17px',
              padding: mobile ? '1px 7px' : '0 7px',
              borderRadius: 999,
              background: 'linear-gradient(135deg, #4f46e5 0%, #7c3aed 100%)',
              color: '#ffffff',
              fontWeight: 700,
              letterSpacing: '0.02em',
              boxShadow: '0 1px 4px rgba(79, 70, 229, 0.42)',
            }}
          >
            <span className="tkeapi-mirror-pulse-dot" />
            <CloudSyncOutlined style={{ fontSize: mobile ? 12 : 11 }} />
            源站镜像
          </span>
        ) : src.locked_by_mirror ? (
          <span
            style={{
              ...subtleTagBase,
              background: pillBgIsLight ? 'rgba(217, 119, 6, 0.14)' : 'rgba(245, 158, 11, 0.2)',
              color: pillBgIsLight ? '#b45309' : '#fbbf24',
              fontWeight: 600,
            }}
          >
            已失效
          </span>
        ) : null}
        {src.source_code ? (
          <span
            style={{
              ...subtleTagBase,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
              fontWeight: 600,
            }}
          >
            源号 {src.source_code}
          </span>
        ) : null}
        {src.remote_site_name && src.remote_site_name !== src.name ? (
          <span
            style={{
              ...subtleTagBase,
              fontWeight: 500,
              maxWidth: 100,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
            }}
          >
            {src.remote_site_name}
          </span>
        ) : null}
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            fontSize: mobile ? 11.5 : 10.5,
            fontWeight: 500,
            lineHeight: mobile ? '17px' : '16px',
            padding: mobile ? '0 6px' : '0 5px',
            borderRadius: 4,
            border: '1px solid transparent',
            ...syncStyle,
          }}
        >
          <span
            style={{
              width: mobile ? 6 : 5,
              height: mobile ? 6 : 5,
              borderRadius: '50%',
              flexShrink: 0,
              background: statusDotColor(src),
            }}
          />
          {syncLabel}
        </span>
        {src.is_enabled === 0 ? (
          <span
            style={{
              fontSize: mobile ? 11 : 10,
              lineHeight: mobile ? '17px' : '16px',
              padding: mobile ? '0 5px' : '0 4px',
              borderRadius: 4,
              border: `1px solid ${isSelected ? ui.activeSub : ui.border}`,
              color: isSelected ? ui.activeText : ui.textMuted,
            }}
          >
            已停用
          </span>
        ) : null}
      </button>
    );
  };

  const compactPillStyle: React.CSSProperties = {
    ...codePillStyle,
    padding: '1px 6px',
    fontSize: 11.5,
  };

  const isCompactDesktop = !isMobile && screens.lg === false;

  const overviewCellStyle: React.CSSProperties = {
    background: ui.surfaceSubtle,
    padding: isMobile ? '10px 12px' : '10px 14px',
    display: 'flex',
    flexDirection: 'column',
    justifyContent: 'space-between',
    gap: 6,
    minWidth: 0,
  };

  const configCellStyle: React.CSSProperties = {
    background: ui.surface,
    padding: isMobile ? '8px 10px' : '8px 14px',
    display: 'flex',
    flexDirection: 'column',
    justifyContent: 'center',
    gap: 3,
    minWidth: 0,
  };

  return (
    <div style={{ width: '100%' }}>
      {/* Scoped shadcn/ui Data Table 样式：去除垂直表头分隔线、统一 zinc 细线边框与行悬停 */}
      <style>{`
        .tkeapi-mobile-scroll::-webkit-scrollbar {
          display: none;
        }
        .tkeapi-shadcn-table .ant-table-container {
          border: 1px solid ${ui.border};
          border-radius: 8px;
          overflow: hidden;
        }
        .tkeapi-shadcn-table .ant-table-thead > tr > th {
          background: ${ui.surfaceSubtle};
          color: ${ui.textMuted};
          font-size: 12px;
          font-weight: 500;
          padding: 6px 10px;
          border-bottom: 1px solid ${ui.border};
        }
        .tkeapi-shadcn-table .ant-table-thead > tr > th::before {
          display: none;
        }
        .tkeapi-shadcn-table .ant-table-tbody > tr > td {
          padding: 5px 10px;
          border-bottom: 1px solid ${ui.border};
          vertical-align: middle;
        }
        .tkeapi-shadcn-table .ant-table-tbody > tr:last-child > td {
          border-bottom: none;
        }
        .tkeapi-shadcn-table .ant-table-tbody > tr.ant-table-row:hover > td {
          background: ${ui.surfaceHover};
        }
        .tkeapi-shadcn-table .ant-table-pagination.ant-pagination {
          margin: 12px 0 0;
        }
        .tkeapi-action-icon-btn {
          display: inline-flex;
          align-items: center;
          justify-content: center;
          width: 26px;
          height: 26px;
          padding: 0;
          border-radius: 6px;
          background: transparent;
          color: ${ui.textSecondary};
          border: 1px solid ${ui.border};
          cursor: pointer;
          transition: all 0.14s ease;
        }
        .tkeapi-action-icon-btn:hover:not(:disabled) {
          background: ${ui.surfaceMuted};
          border-color: ${ui.borderStrong};
          color: ${ui.text};
        }
        .tkeapi-action-icon-btn:disabled {
          opacity: 0.35;
          cursor: not-allowed;
        }
        .tkeapi-action-danger:hover {
          background: ${ui.errBg};
          border-color: ${ui.errBorder};
          color: ${ui.errText};
        }
        @keyframes tkeapi-mirror-pulse {
          0%, 100% {
            opacity: 1;
            transform: scale(1);
            box-shadow: 0 0 0 0 rgba(74, 222, 128, 0.7);
          }
          50% {
            opacity: 0.9;
            transform: scale(1.08);
            box-shadow: 0 0 0 4px rgba(74, 222, 128, 0);
          }
        }
        .tkeapi-mirror-pulse-dot {
          display: inline-block;
          width: 6px;
          height: 6px;
          border-radius: 50%;
          background: #4ade80;
          flex-shrink: 0;
          animation: tkeapi-mirror-pulse 2s ease-in-out infinite;
        }
        .tkeapi-mirror-live-btn.ant-btn {
          background: linear-gradient(135deg, #4f46e5 0%, #7c3aed 100%) !important;
          border: 1px solid rgba(165, 180, 252, 0.55) !important;
          color: #ffffff !important;
          font-weight: 600;
          box-shadow: 0 2px 10px rgba(99, 102, 241, 0.42), inset 0 1px 0 rgba(255, 255, 255, 0.18);
          transition: all 0.16s ease;
        }
        .tkeapi-mirror-live-btn.ant-btn:hover:not(:disabled),
        .tkeapi-mirror-live-btn.ant-btn:focus-visible:not(:disabled) {
          background: linear-gradient(135deg, #4338ca 0%, #6d28d9 100%) !important;
          border-color: rgba(199, 210, 254, 0.85) !important;
          color: #ffffff !important;
          box-shadow: 0 4px 14px rgba(99, 102, 241, 0.55), inset 0 1px 0 rgba(255, 255, 255, 0.25);
          transform: translateY(-0.5px);
        }
        .tkeapi-mirror-live-btn.ant-btn:active:not(:disabled) {
          transform: translateY(0);
        }
      `}</style>

      {/* 合并后的紧凑顶部区：上游源切换栏 + 当前选中上游概览 */}
      <div
        style={{
          ...cardStyle,
          border: isCurrentSourceMirror
            ? `1px solid ${isLight ? 'rgba(79, 70, 229, 0.38)' : 'rgba(129, 140, 248, 0.42)'}`
            : cardStyle.border,
          padding: 0,
          overflow: 'hidden',
          marginBottom: !loadingList && selectedSource ? 10 : 0,
        }}
      >
        {/* 顶栏：标题 + 行内上游源切换胶囊 + 全局操作 */}
        <div
          style={{
            display: 'flex',
            flexDirection: isMobile ? 'column' : 'row',
            alignItems: isMobile ? 'stretch' : 'center',
            justifyContent: 'space-between',
            gap: isMobile ? 10 : 10,
            flexWrap: isMobile ? 'nowrap' : 'wrap',
            padding: isMobile ? '10px 12px' : '8px 14px',
            background: ui.surfaceSubtle,
            borderBottom: `1px solid ${ui.border}`,
          }}
        >
          {isMobile ? (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                }}
              >
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                  <ApiOutlined style={{ fontSize: 16, color: ui.text, flexShrink: 0 }} />
                  <Text strong style={{ fontSize: 16, color: ui.text }}>
                    TKEAPI 上游模型源
                  </Text>
                  {sources.length > 0 ? (
                    <span style={{ ...badgeStyle('neutral'), padding: '0 7px', fontSize: 12 }}>
                      {sources.length}
                    </span>
                  ) : null}
                </div>
                <Space size={6} style={{ flexShrink: 0 }}>
                  {sources.length > 1 ? (
                    <Button
                      size="small"
                      icon={<SyncOutlined spin={syncingAll} />}
                      loading={syncingAll}
                      onClick={() => void handleSyncAll()}
                    >
                      全部刷新
                    </Button>
                  ) : null}
                  <Button type="primary" size="small" icon={<PlusOutlined />} onClick={openCreateModal}>
                    绑定上游源
                  </Button>
                </Space>
              </div>
              {sources.length === 0 ? (
                <Text type="secondary" style={{ fontSize: 13 }}>
                  绑定上游 TKEAPI 站点账户权限密钥，一站同步余额、模型与拿货定价
                </Text>
              ) : (
                <div
                  className="tkeapi-mobile-scroll"
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    flexWrap: 'nowrap',
                    overflowX: 'auto',
                    WebkitOverflowScrolling: 'touch',
                    scrollbarWidth: 'none',
                    paddingBottom: 2,
                  }}
                >
                  {sources.map((src) => renderSourceTabPill(src, true))}
                </div>
              )}
            </>
          ) : (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  flexWrap: 'wrap',
                  flex: 1,
                  minWidth: 0,
                }}
              >
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                  <ApiOutlined style={{ fontSize: 13.5, color: ui.text }} />
                  <Text strong style={{ fontSize: 13.5, color: ui.text }}>
                    TKEAPI 上游模型源
                  </Text>
                  {sources.length > 0 ? (
                    <span style={{ ...badgeStyle('neutral'), padding: '0 6px', fontSize: 11 }}>
                      {sources.length}
                    </span>
                  ) : null}
                </div>

                {sources.length === 0 ? (
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    绑定上游 TKEAPI 站点账户权限密钥，一站同步余额、模型与拿货定价
                  </Text>
                ) : (
                  <>
                    <span
                      style={{
                        width: 1,
                        height: 14,
                        background: ui.borderStrong,
                        flexShrink: 0,
                      }}
                    />
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        flexWrap: 'wrap',
                      }}
                    >
                      {sources.map((src) => renderSourceTabPill(src, false))}
                    </div>
                  </>
                )}
              </div>

              <Space size={6} style={{ flexShrink: 0 }}>
                {sources.length > 1 ? (
                  <Button
                    size="small"
                    icon={<SyncOutlined spin={syncingAll} />}
                    loading={syncingAll}
                    onClick={() => void handleSyncAll()}
                  >
                    全部刷新
                  </Button>
                ) : null}
                <Button type="primary" size="small" icon={<PlusOutlined />} onClick={openCreateModal}>
                  绑定上游源
                </Button>
              </Space>
            </>
          )}
        </div>

        {/* 主体区：加载态 / 空态 / 当前选中上游基础信息与核心指标条 */}
        {loadingList ? (
          <div
            style={{
              display: 'flex',
              justifyContent: 'center',
              alignItems: 'center',
              minHeight: 140,
            }}
          >
            <Spin />
          </div>
        ) : !selectedSource ? (
          <div style={{ padding: '32px 20px' }}>
            <Empty
              image={Empty.PRESENTED_IMAGE_SIMPLE}
              description="尚未绑定任何上游 TKEAPI 模型源"
            >
              <Button type="primary" icon={<PlusOutlined />} onClick={openCreateModal}>
                绑定第一个上游源
              </Button>
            </Empty>
          </div>
        ) : (
          <div style={{ padding: isMobile ? '12px' : '10px 14px' }}>
            {/* 连接元信息、异常警示与快捷操作（单行左右两端对齐） */}
            <div
              style={{
                display: 'flex',
                flexDirection: isMobile ? 'column' : 'row',
                alignItems: isMobile ? 'stretch' : 'center',
                justifyContent: 'space-between',
                gap: isMobile ? 10 : 8,
                flexWrap: isMobile ? 'nowrap' : 'wrap',
                marginBottom: isMobile ? 10 : 8,
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 6,
                  flexWrap: 'wrap',
                  minWidth: 0,
                  flex: 1,
                }}
              >
                <span
                  style={{ ...compactPillStyle, cursor: 'pointer', wordBreak: 'break-all', fontSize: isMobile ? 12.5 : 11.5 }}
                  onClick={() => void handleCopy(selectedSource.base_url, '上游站点地址')}
                >
                  {selectedSource.base_url}
                  <CopyOutlined style={{ marginLeft: 5, fontSize: 11, opacity: 0.55 }} />
                </span>
                {selectedSource.backup_base_urls && selectedSource.backup_base_urls.length > 0 ? (
                  <Popover
                    trigger="click"
                    title={`多域名容灾地址（共 ${1 + selectedSource.backup_base_urls.length} 个）`}
                    content={
                      <Space vertical size={6} style={{ maxWidth: 360 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <Tag color="blue" style={{ margin: 0, fontSize: 10.5 }}>
                            主域名
                          </Tag>
                          <Text
                            code
                            style={{ fontSize: 11.5, cursor: 'pointer', wordBreak: 'break-all' }}
                            onClick={() => void handleCopy(selectedSource.base_url, '主域名地址')}
                          >
                            {selectedSource.base_url}
                          </Text>
                        </div>
                        {selectedSource.backup_base_urls.map((bUrl, idx) => (
                          <div key={`${bUrl}-${idx}`} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                            <Tag style={{ margin: 0, fontSize: 10.5 }}>
                              备 {idx + 1}
                            </Tag>
                            <Text
                              code
                              style={{ fontSize: 11.5, cursor: 'pointer', wordBreak: 'break-all' }}
                              onClick={() => void handleCopy(bUrl, `备用域名 ${idx + 1}`)}
                            >
                              {bUrl}
                            </Text>
                          </div>
                        ))}
                      </Space>
                    }
                  >
                    <span
                      style={{
                        ...compactPillStyle,
                        cursor: 'pointer',
                        fontSize: isMobile ? 12 : 11,
                        color: isLight ? '#0369a1' : '#38bdf8',
                        borderColor: isLight ? 'rgba(3, 105, 161, 0.25)' : 'rgba(56, 189, 248, 0.3)',
                      }}
                    >
                      +{selectedSource.backup_base_urls.length} 备用域名
                    </span>
                  </Popover>
                ) : null}
                <span
                  style={{ fontSize: isMobile ? 12.5 : 11.5, color: ui.textMuted, marginLeft: 2 }}
                  className="whitespace-nowrap"
                >
                  绑定时间：
                  {selectedSource.created_at
                    ? formatApiDateTime(selectedSource.created_at)
                    : '--'}
                </span>
                <span
                  style={{ fontSize: isMobile ? 12.5 : 11.5, color: ui.textMuted }}
                  className="whitespace-nowrap"
                >
                  · 最近同步：
                  {selectedSource.last_synced_at
                    ? formatApiDateTime(selectedSource.last_synced_at)
                    : '--'}
                </span>
                {selectedSource.remark ? (
                  <span style={{ fontSize: isMobile ? 12.5 : 11.5, color: ui.textMuted }}>
                    · 备注：{selectedSource.remark}
                  </span>
                ) : null}
                {selectedSource.llm_key_verified === 1 ? null : selectedSource.has_llm_key ? (
                  <span
                    style={{ ...badgeStyle('danger'), cursor: 'pointer' }}
                    onClick={() => openEditModal(selectedSource)}
                  >
                    <CloseCircleOutlined style={{ fontSize: 11.5 }} />
                    专用密钥失效（点击处理）
                  </span>
                ) : (
                  <span
                    style={{ ...badgeStyle('outline'), cursor: 'pointer' }}
                    onClick={() => void handleRefreshActive()}
                  >
                    <KeyOutlined style={{ fontSize: 11 }} />
                    未同步专用密钥（点此刷新创建）
                  </span>
                )}
                {selectedSource.paused_by_balance === 1 ? (
                  <span style={badgeStyle('danger')}>
                    <ExclamationCircleOutlined style={{ fontSize: 11.5 }} />
                    低余额/穿仓已自动熔断
                  </span>
                ) : null}
              </div>

              {isMobile ? (
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', width: '100%' }}>
                  <Button
                    type="primary"
                    size="small"
                    icon={<SyncOutlined spin={syncingActive || isMirrorJobRunning} />}
                    loading={syncingActive}
                    disabled={isCurrentSourceLockedByMirror}
                    onClick={() => void handleRefreshActive()}
                    style={{ flex: 1 }}
                  >
                    {isCurrentSourceMirror ? '异步镜像同步' : '立即刷新'}
                  </Button>
                  {isCurrentSourceMirror ? (
                    <Button
                      size="small"
                      className="tkeapi-mirror-live-btn"
                      icon={<CloudSyncOutlined />}
                      onClick={() => setMirrorDrawerOpen(true)}
                      style={{ flex: 1 }}
                    >
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
                        <span className="tkeapi-mirror-pulse-dot" />
                        <span>源站镜像中 · 管理</span>
                      </span>
                    </Button>
                  ) : null}
                  <Button
                    size="small"
                    icon={<EditOutlined />}
                    onClick={() => openEditModal(selectedSource)}
                  >
                    编辑
                  </Button>
                  <Button
                    size="small"
                    danger
                    icon={<DeleteOutlined />}
                    onClick={() => void openDeleteModal(selectedSource)}
                  >
                    解绑
                  </Button>
                </div>
              ) : (
                <Space size={6} wrap style={{ flexShrink: 0 }}>
                  {isCurrentSourceMirror ? (
                    <Button
                      size="small"
                      className="tkeapi-mirror-live-btn"
                      icon={<CloudSyncOutlined />}
                      onClick={() => setMirrorDrawerOpen(true)}
                    >
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                        <span className="tkeapi-mirror-pulse-dot" />
                        <span>源站镜像中 · 设置与记录</span>
                      </span>
                    </Button>
                  ) : null}
                  <Button
                    type="primary"
                    size="small"
                    icon={<SyncOutlined spin={syncingActive || isMirrorJobRunning} />}
                    loading={syncingActive}
                    disabled={isCurrentSourceLockedByMirror}
                    onClick={() => void handleRefreshActive()}
                  >
                    {isCurrentSourceMirror ? '立即异步同步' : '立即刷新'}
                  </Button>
                  <Button
                    size="small"
                    icon={<EditOutlined />}
                    onClick={() => openEditModal(selectedSource)}
                  >
                    编辑
                  </Button>
                  <Button
                    size="small"
                    danger
                    icon={<DeleteOutlined />}
                    onClick={() => void openDeleteModal(selectedSource)}
                  >
                    解绑
                  </Button>
                </Space>
              )}
            </div>

            {/* 源站镜像后台异步同步实时进度条 */}
            {isMirrorJobRunning && activeMirrorJob ? (
              <Alert
                type="info"
                showIcon
                icon={<SyncOutlined spin />}
                style={{ marginBottom: 8, padding: isMobile ? '10px 12px' : '10px 14px' }}
                title={
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
                    <span style={{ fontWeight: 600, fontSize: 13 }}>
                      {formatMirrorAction(activeMirrorJob.action)}进行中 · {formatMirrorPhase(activeMirrorJob.phase)}
                    </span>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      新增 {activeMirrorJob.created_count} · 复架 {activeMirrorJob.relisted_count} · 更新 {activeMirrorJob.updated_count} · 下架 {activeMirrorJob.delisted_count}
                    </Text>
                  </div>
                }
                description={
                  <Progress
                    size="small"
                    status="active"
                    percent={
                      activeMirrorJob.total_items > 0
                        ? Math.min(
                            99,
                            Math.round(
                              (activeMirrorJob.processed_items / activeMirrorJob.total_items) * 100,
                            ),
                          )
                        : activeMirrorJob.phase === 'refreshing_cache'
                          ? 95
                          : 15
                    }
                    format={() =>
                      activeMirrorJob.total_items > 0
                        ? `${activeMirrorJob.processed_items} / ${activeMirrorJob.total_items}`
                        : formatMirrorPhase(activeMirrorJob.phase)
                    }
                  />
                }
              />
            ) : null}

            {/* 防误杀空列表/骤降保护提示条 */}
            {isCurrentSourceMirror &&
            !isMirrorJobRunning &&
            lastFinishedMirrorJob &&
            lastFinishedMirrorJob.source_id === selectedSource.id &&
            lastFinishedMirrorJob.guard_triggered === 1 ? (
              <Alert
                type="warning"
                showIcon
                style={{ marginBottom: 8 }}
                title="源站镜像触发防误杀保护（已暂停批量下架）"
                description={
                  <Space wrap size={8} align="center">
                    <span>{lastFinishedMirrorJob.warnings?.[0]}</span>
                    <Button size="small" danger onClick={() => void handleForceMirrorSync()}>
                      确认并强制覆盖同步
                    </Button>
                  </Space>
                }
              />
            ) : null}

            {/* 其他模型源被源站镜像接管锁定提示条 */}
            {isCurrentSourceLockedByMirror && activeMirror ? (
              <Alert
                type="warning"
                showIcon
                icon={<LockOutlined />}
                style={{ marginBottom: 8 }}
                title={`当前站点已由「${activeMirror.source_name}」开启源站镜像，本模型源已自动失效`}
                description={
                  <Space wrap size={8} align="center">
                    <span>镜像运行期间其他上游源的路由、上架与定时巡检均已停用锁定，关闭或切换源站镜像后恢复。</span>
                    <Button
                      size="small"
                      type="primary"
                      onClick={() => {
                        const target = sources.find((s) => s.id === activeMirror.source_id);
                        if (target) handleSelectSource(target);
                      }}
                    >
                      前往镜像源「{activeMirror.source_name}」
                    </Button>
                  </Space>
                }
              />
            ) : null}

            {/* 同步告警 / 防亏与熔断预警（含具体原因、受影响模型明细与一键处置入口） */}
            {selectedSource.paused_by_balance === 1 ||
            selectedSource.inverted_count > 0 ||
            selectedSource.missing_count > 0 ||
            riskSummary.brokenWhitelist.length > 0 ? (
              <Alert
                type="error"
                showIcon
                style={{ marginBottom: 8, padding: isMobile ? '10px 12px' : '10px 14px' }}
                title={
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      flexWrap: 'wrap',
                    }}
                  >
                    <span style={{ fontWeight: 600, fontSize: 13 }}>
                      风控提醒
                      <span
                        style={{
                          fontWeight: 400,
                          fontSize: 12,
                          marginLeft: 8,
                          opacity: 0.85,
                        }}
                      >
                        {selectedSource.paused_by_balance === 1
                          ? '余额不足已暂停接单'
                          : selectedSource.inverted_count > 0 &&
                              (selectedSource.price_guard_mode === 'warn' ||
                                riskSummary.inverted.some((x) => x.binding.is_active === 1))
                            ? '倒挂模型仍在售卖，请尽快调价'
                            : '异常模型已自动暂停转发'}
                      </span>
                    </span>
                    <Space size={6} wrap>
                      {riskSummary.delisted.length > 0 ? (
                        <Popconfirm
                          title={`移除 ${riskSummary.delisted.length} 个已下架模型？`}
                          description="将清理本站对应模型、路由与无引用计费规则。"
                          okText="确认移除"
                          okButtonProps={{ danger: true }}
                          cancelText="取消"
                          onConfirm={() =>
                            void handleUnpublishModels(
                              riskSummary.delisted.map((b) => b.remote_mid),
                              true,
                            )
                          }
                        >
                          <Button
                            size="small"
                            type="primary"
                            danger
                            loading={unpublishing}
                            icon={<DeleteOutlined />}
                          >
                            移除已下架 ({riskSummary.delisted.length})
                          </Button>
                        </Popconfirm>
                      ) : null}
                      {riskSummary.inverted.length > 0 && selectedSource.auto_price_sync !== 1 ? (
                        <Button
                          size="small"
                          danger
                          icon={<DollarOutlined />}
                          onClick={() =>
                            openPublishModal(
                              riskSummary.inverted.map((x) => x.model),
                              'pricing',
                            )
                          }
                        >
                          调折扣 ({riskSummary.inverted.length})
                        </Button>
                      ) : null}
                      {riskSummary.brokenWhitelist.length > 0 ? (
                        <Button
                          size="small"
                          danger
                          icon={<TeamOutlined />}
                          onClick={() => {
                            setSelectedModelKeys(
                              riskSummary.brokenWhitelist.map((b) => b.remote_mid),
                            );
                            openBatchUserGroupModal(riskSummary.brokenWhitelist);
                          }}
                        >
                          重设用户组 ({riskSummary.brokenWhitelist.length})
                        </Button>
                      ) : null}
                      {selectedSource.paused_by_balance === 1 ? (
                        <Button
                          size="small"
                          onClick={() => openEditModal(selectedSource)}
                        >
                          改阈值
                        </Button>
                      ) : null}
                      <Button
                        size="small"
                        icon={<SyncOutlined spin={syncingActive} />}
                        loading={syncingActive}
                        onClick={() => void handleRefreshActive()}
                      >
                        刷新
                      </Button>
                      {selectedSource.inverted_count > 0 ||
                      selectedSource.missing_count > 0 ||
                      riskSummary.brokenWhitelist.length > 0 ? (
                        <Button
                          size="small"
                          danger
                          type="link"
                          style={{ padding: '0 4px', height: 24 }}
                          onClick={handleJumpToIssues}
                        >
                          筛选 ({Math.max(issueModelsCount, riskSummary.items.length)})
                        </Button>
                      ) : null}
                    </Space>
                  </div>
                }
                description={
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6, marginTop: 4, fontSize: 12.5 }}>
                    {selectedSource.paused_by_balance === 1 ? (
                      <div>
                        <strong>余额熔断：</strong>
                        上游余额不足或穿仓，已暂停接单。请充值或点「改阈值」调整后「刷新」恢复。
                      </div>
                    ) : null}
                    {riskSummary.inverted.length > 0 ? (
                      <div>
                        <strong>成本倒挂（{riskSummary.inverted.length} 个）：</strong>
                        底价低于上游成本
                        {selectedSource.price_guard_mode === 'warn'
                          ? '（当前仅预警，仍在售卖）'
                          : riskSummary.inverted.some((x) => x.binding.is_active === 1)
                            ? '（部分模型仍在售卖）'
                            : '（已自动暂停）'}
                        ，请点「调折扣」提高底价或关闭售卖。
                      </div>
                    ) : null}
                    {riskSummary.delisted.length > 0 ? (
                      <div>
                        <strong>上游已下架（{riskSummary.delisted.length} 个）：</strong>
                        可点「移除已下架」清理残留，上游恢复后点「刷新」即可。
                      </div>
                    ) : null}
                    {riskSummary.whitelist.length > 0 ? (
                      <div>
                        <strong>密钥未放行（{riskSummary.whitelist.length} 个）：</strong>
                        请在上游令牌管理放行后「刷新」，或直接移除。
                      </div>
                    ) : null}
                    {riskSummary.billingInvalid.length > 0 ? (
                      <div>
                        <strong>计费无效（{riskSummary.billingInvalid.length} 个）：</strong>
                        待上游修复后点「刷新」恢复，或直接移除。
                      </div>
                    ) : null}
                    {riskSummary.brokenWhitelist.length > 0 ? (
                      <div>
                        <strong>用户组白名单失效（{riskSummary.brokenWhitelist.length} 个）：</strong>
                        此前指定的白名单用户组已被删除，已自动停止路由防误向全员开放；请点「重设用户组」或编辑上游源修复。
                      </div>
                    ) : null}
                    {selectedSource.missing_count > 0 &&
                    riskSummary.delisted.length === 0 &&
                    riskSummary.whitelist.length === 0 &&
                    riskSummary.billingInvalid.length === 0 ? (
                      <div>
                        <strong>上游缺失（{selectedSource.missing_count} 个）：</strong>
                        请点「刷新」同步最新状态。
                      </div>
                    ) : null}

                    {riskSummary.items.length > 0 ? (
                      <div
                        style={{
                          display: 'flex',
                          flexWrap: 'wrap',
                          alignItems: 'center',
                          gap: 6,
                          paddingTop: 4,
                          borderTop: `1px dashed ${ui.errBorder}`,
                        }}
                      >
                        {(riskExpanded ? riskSummary.items : riskSummary.items.slice(0, 6)).map(
                          (item) => {
                            const displayName =
                              item.binding.local_model_name ||
                              item.binding.remote_model_id ||
                              item.binding.local_model_key;
                            const midText = item.binding.local_mid || item.binding.remote_mid;
                            return (
                              <span
                                key={item.key}
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 5,
                                  padding: '2px 7px',
                                  borderRadius: 6,
                                  fontSize: 11.5,
                                  background: ui.surface,
                                  border: `1px solid ${ui.errBorder}`,
                                  color: ui.text,
                                }}
                              >
                                <span
                                  style={{
                                    fontSize: 10.5,
                                    fontWeight: 600,
                                    color: ui.errText,
                                  }}
                                >
                                  {item.reasonLabel}
                                </span>
                                <span style={{ fontWeight: 500 }}>{displayName}</span>
                                {midText ? (
                                  <code
                                    style={{
                                      fontSize: 10.5,
                                      fontFamily: ui.mono,
                                      color: ui.textMuted,
                                    }}
                                  >
                                    {midText}
                                  </code>
                                ) : null}
                                {item.reasonKind === 'inverted' && item.model ? (
                                  selectedSource.auto_price_sync !== 1 ? (
                                    <Button
                                      type="link"
                                      size="small"
                                      style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                      onClick={() => openPublishModal([item.model!], 'pricing')}
                                    >
                                      调价
                                    </Button>
                                  ) : null
                                ) : (
                                  <Popconfirm
                                    title={`移除「${displayName}」？`}
                                    description="将清理本站对应模型、路由与无引用计费规则。"
                                    okText="移除"
                                    okButtonProps={{ danger: true }}
                                    cancelText="取消"
                                    onConfirm={() =>
                                      void handleUnpublishModels([item.binding.remote_mid], true)
                                    }
                                  >
                                    <Button
                                      type="link"
                                      danger
                                      size="small"
                                      loading={unpublishing}
                                      style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                    >
                                      移除
                                    </Button>
                                  </Popconfirm>
                                )}
                              </span>
                            );
                          },
                        )}
                        {riskSummary.items.length > 6 ? (
                          <Button
                            type="link"
                            size="small"
                            style={{ padding: '0 4px', height: 'auto', fontSize: 11.5 }}
                            onClick={() => setRiskExpanded((v) => !v)}
                          >
                            {riskExpanded
                              ? '收起'
                              : `展开其余 ${riskSummary.items.length - 6} 项`}
                          </Button>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                }
              />
            ) : null}

            {selectedSource.last_sync_status === 'error' && selectedSource.last_sync_error ? (
              <Alert
                type="error"
                showIcon
                style={{ marginBottom: 8, padding: '6px 12px' }}
                title="最近一次同步失败（当前展示最近一次有效快照）"
                description={selectedSource.last_sync_error}
              />
            ) : selectedSource.last_sync_status === 'partial' && selectedSource.last_sync_error ? (
              <Alert
                type="warning"
                showIcon
                style={{ marginBottom: 8, padding: '6px 12px' }}
                title={selectedSource.last_sync_error}
              />
            ) : null}

            {/* 双层一体化上游源属性面板：上层 3 栏核心资产与托管概览 + 下层 5 项运营风控策略配置 */}
            <div
              style={{
                borderRadius: 8,
                overflow: 'hidden',
                background: ui.border,
                border: `1px solid ${ui.border}`,
                display: 'flex',
                flexDirection: 'column',
                gap: 1,
              }}
            >
              {/* 上层：上游账户 | 资金与信控 | 运营模型与托管 */}
              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: isMobile
                    ? '1fr'
                    : isCompactDesktop
                      ? '1fr 1fr'
                      : selectedCreditLimit !== null
                        ? 'minmax(205px, 1.05fr) minmax(350px, 1.9fr) minmax(205px, 1.05fr)'
                        : 'minmax(205px, 1.05fr) minmax(270px, 1.5fr) minmax(205px, 1.05fr)',
                  gap: 1,
                  background: ui.border,
                }}
              >
                {/* 1. 上游账户：ID / 账号 / 等级与倍率 */}
                <div style={overviewCellStyle}>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                    <span style={{ fontSize: isMobile ? 12 : 11, fontWeight: 500, color: ui.textMuted }}>
                      上游账户
                    </span>
                    {selectedSource.account_api_supported === 0 ? (
                      <span style={{ ...badgeStyle('outline'), fontSize: 10, lineHeight: '15px', padding: '0 5px' }}>
                        旧版未开放账户接口
                      </span>
                    ) : null}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', minWidth: 0 }}>
                    {selectedSource.account_api_supported === 0 ? (
                      <span style={{ fontSize: isMobile ? 12.5 : 12, color: ui.textMuted }}>仅同步模型与定价</span>
                    ) : selectedSource.remote_uid || selectedSource.remote_user_id ? (
                      <>
                        <span
                          style={{
                            ...compactPillStyle,
                            cursor: 'pointer',
                            fontWeight: 600,
                            fontSize: isMobile ? 12.5 : 11.5,
                          }}
                          onClick={() =>
                            void handleCopy(
                              selectedSource.remote_uid || selectedSource.remote_user_id,
                              '上游账户 ID',
                            )
                          }
                        >
                          ID: {selectedSource.remote_uid || selectedSource.remote_user_id}
                          <CopyOutlined style={{ marginLeft: 4, fontSize: 10, opacity: 0.55 }} />
                        </span>
                        {selectedSource.remote_username ? (
                          <Text
                            style={{ fontSize: isMobile ? 12.5 : 11.5, color: ui.textSecondary, maxWidth: '100%' }}
                            ellipsis
                          >
                            账号：{selectedSource.remote_username}
                          </Text>
                        ) : null}
                      </>
                    ) : (
                      <span style={{ fontSize: isMobile ? 13 : 12, color: ui.textMuted }}>待同步</span>
                    )}
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: '2px 6px',
                      fontSize: isMobile ? 12.5 : 11.5,
                      lineHeight: 1.4,
                      fontVariantNumeric: 'tabular-nums',
                      color: ui.textSecondary,
                      paddingTop: 5,
                      borderTop: `1px dashed ${ui.border}`,
                    }}
                  >
                    {selectedSource.remote_level_name ? (
                      <>
                        <span>
                          {selectedSource.remote_level_name.includes('等级') ? '' : '等级 '}
                          <strong style={{ color: ui.text, fontWeight: 500 }}>
                            {selectedSource.remote_level_name}
                          </strong>
                        </span>
                        <span style={{ color: ui.textMuted }}>·</span>
                      </>
                    ) : null}
                    <span>
                      等级倍率{' '}
                      <strong
                        style={{
                          color:
                            sourceLevelDiscount !== null && sourceLevelDiscount < 1 - 1e-6
                              ? ui.okText
                              : sourceLevelDiscount !== null && sourceLevelDiscount > 1 + 1e-6
                                ? ui.warnText
                                : ui.text,
                        }}
                      >
                        {sourceLevelDiscount !== null ? formatDiscount(sourceLevelDiscount) : '--'}
                      </strong>
                    </span>
                  </div>
                </div>

                {/* 2. 资金与信控：综合可用余额 + 信控额度（开通时） + 现金/赠金/累计消耗明细 */}
                <div
                  style={{
                    ...overviewCellStyle,
                    ...(isCompactDesktop ? { gridColumn: '1 / -1', order: -1 } : undefined),
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'flex-start',
                      gap: isMobile ? 12 : 16,
                      flexWrap: 'wrap',
                    }}
                  >
                    {/* 综合可用余额 */}
                    <div style={{ flex: '1 1 150px', minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 2 }}>
                        <span style={{ fontSize: isMobile ? 12 : 11, fontWeight: 500, color: ui.textMuted }}>
                          综合可用余额
                        </span>
                        {selectedSource.remote_cash_in_arrears === 1 ? (
                          <span style={{ ...badgeStyle('danger'), fontSize: 10, lineHeight: '15px', padding: '0 5px' }}>
                            穿仓欠费
                          </span>
                        ) : null}
                      </div>
                      <div
                        style={{
                          fontSize: isMobile ? 20 : 19,
                          fontWeight: 700,
                          lineHeight: 1.2,
                          fontVariantNumeric: 'tabular-nums',
                          color: selectedSource.remote_cash_in_arrears === 1 ? ui.errText : ui.text,
                        }}
                      >
                        {selectedSource.account_api_supported === 0
                          ? '--'
                          : formatMoney(selectedSource.remote_available_funds, activeSymbol)}
                        {selectedSource.remote_currency ? (
                          <span
                            style={{
                              fontSize: isMobile ? 12 : 11.5,
                              fontWeight: 400,
                              marginLeft: 4,
                              color: ui.textMuted,
                            }}
                          >
                            {selectedSource.remote_currency}
                          </span>
                        ) : null}
                        {selectedSource.account_api_supported !== 0 &&
                        hasValidCrossFx &&
                        selectedSource.remote_available_funds !== null &&
                        Number.isFinite(selectedSource.remote_available_funds) ? (
                          <span
                            style={{
                              fontSize: isMobile ? 11.5 : 11,
                              fontWeight: 400,
                              marginLeft: 6,
                              color: ui.textMuted,
                            }}
                          >
                            ≈{' '}
                            {formatMoney(
                              selectedSource.remote_available_funds * sourceFxRate,
                              effectiveSiteCurrencySymbol || activeSymbol,
                            )}
                          </span>
                        ) : null}
                      </div>
                    </div>

                    {/* 信控额度（仅上游账号配置了正数信控额度时并列展示） */}
                    {selectedCreditLimit !== null
                      ? (() => {
                          const cashBal = selectedSource.remote_balance ?? 0;
                          const creditInArrears = selectedSource.remote_cash_in_arrears === 1;
                          const creditInUse = !creditInArrears && cashBal < -1e-9;
                          const creditStatusLabel = creditInArrears
                            ? '已用尽'
                            : creditInUse
                              ? '使用中'
                              : '已开通';
                          const creditStatusTone = creditInArrears
                            ? 'danger'
                            : creditInUse
                              ? 'warning'
                              : 'info';
                          return (
                            <div
                              style={{
                                flex: '1 1 155px',
                                minWidth: 0,
                                borderLeft: isMobile ? undefined : `1px solid ${ui.border}`,
                                paddingLeft: isMobile ? 0 : 14,
                              }}
                            >
                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 2 }}>
                                <span style={{ fontSize: isMobile ? 12 : 11, fontWeight: 500, color: ui.textMuted }}>
                                  信控额度
                                </span>
                                <span
                                  style={{
                                    ...badgeStyle(creditStatusTone),
                                    fontSize: 10,
                                    lineHeight: '15px',
                                    padding: '0 5px',
                                  }}
                                >
                                  {creditStatusLabel}
                                </span>
                              </div>
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'baseline',
                                  flexWrap: 'wrap',
                                  gap: '0 8px',
                                }}
                              >
                                <span
                                  style={{
                                    fontSize: isMobile ? 17 : 16,
                                    fontWeight: 700,
                                    lineHeight: 1.25,
                                    fontVariantNumeric: 'tabular-nums',
                                    color: creditInArrears ? ui.errText : ui.infoText,
                                  }}
                                >
                                  {formatMoney(selectedCreditLimit, activeSymbol)}
                                  {selectedSource.remote_currency ? (
                                    <span
                                      style={{
                                        fontSize: 11,
                                        fontWeight: 400,
                                        marginLeft: 3,
                                        color: ui.textMuted,
                                      }}
                                    >
                                      {selectedSource.remote_currency}
                                    </span>
                                  ) : null}
                                </span>
                                <span
                                  style={{
                                    fontSize: isMobile ? 11.5 : 11,
                                    lineHeight: 1.35,
                                    fontVariantNumeric: 'tabular-nums',
                                    color: ui.textMuted,
                                  }}
                                >
                                  {creditInArrears
                                    ? `欠费 ${formatMoney(Math.max(0, -(cashBal + selectedCreditLimit)), activeSymbol)}`
                                    : creditInUse
                                      ? `已用 ${formatMoney(-cashBal, activeSymbol)} · 剩 ${formatMoney(Math.max(0, selectedCreditLimit + cashBal), activeSymbol)}`
                                      : '未占用 · 已计入可用'}
                                </span>
                              </div>
                            </div>
                          );
                        })()
                      : null}
                  </div>

                  {/* 资金构成明细行 */}
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: '2px 12px',
                      paddingTop: 5,
                      borderTop: `1px dashed ${ui.border}`,
                      fontSize: isMobile ? 12 : 11.5,
                      lineHeight: 1.4,
                      fontVariantNumeric: 'tabular-nums',
                      color: ui.textSecondary,
                    }}
                  >
                    {selectedSource.account_api_supported === 0 ? (
                      <span style={{ color: ui.textMuted }}>旧版上游暂不支持查询余额与消耗明细</span>
                    ) : (
                      <>
                        <span>
                          现金 <strong style={{ color: ui.text }}>{formatMoney(selectedSource.remote_balance, activeSymbol)}</strong>
                        </span>
                        <span>
                          赠金 <strong style={{ color: ui.text }}>{formatMoney(selectedSource.remote_gift_balance, activeSymbol)}</strong>
                        </span>
                        <span style={{ color: ui.textMuted }}>
                          累计消耗{' '}
                          <span style={{ color: ui.textSecondary }}>
                            {formatMoney(selectedSource.remote_used_quota, activeSymbol)}
                          </span>
                        </span>
                      </>
                    )}
                  </div>
                </div>

                {/* 3. 运营模型与托管 */}
                <div style={overviewCellStyle}>
                  <span style={{ fontSize: isMobile ? 12 : 11, fontWeight: 500, color: ui.textMuted }}>
                    运营模型与托管
                  </span>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'baseline',
                      gap: 5,
                      flexWrap: 'wrap',
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    <span style={{ fontSize: isMobile ? 12 : 11.5, color: ui.textMuted }}>已上架</span>
                    <span style={{ fontSize: isMobile ? 20 : 19, fontWeight: 700, lineHeight: 1.2, color: ui.text }}>
                      {selectedSource.published_count}
                    </span>
                    <span style={{ fontSize: isMobile ? 12 : 11.5, color: ui.textMuted }}>
                      / 共 <strong style={{ color: ui.textSecondary, fontWeight: 600 }}>{models.length || selectedSource.model_count}</strong> 模型
                    </span>
                  </div>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      flexWrap: 'wrap',
                      gap: '2px 8px',
                      paddingTop: 5,
                      borderTop: `1px dashed ${ui.border}`,
                      fontSize: isMobile ? 12 : 11.5,
                      lineHeight: 1.4,
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    {activeBucketCount > 1 ? (
                      <span style={{ color: ui.textSecondary }}>
                        托管 <strong style={{ color: ui.text, fontWeight: 500 }}>{activeBucketCount}</strong> 个渠道分组
                      </span>
                    ) : null}
                    {priceSyncCount > 0 ? (
                      <span style={{ color: ui.okText }}>
                        价格同步 {priceSyncCount}
                      </span>
                    ) : null}
                    {autoRaiseBothCount > 0 ? (
                      <span style={{ color: ui.infoText }}>
                        自动提价 {autoRaiseBothCount}
                      </span>
                    ) : null}
                    {syncOffCount > 0 ? (
                      <span style={{ color: ui.warnText }}>
                        已关同步 {syncOffCount}
                      </span>
                    ) : null}
                    {customDiscountCount > 0 ? (
                      <span style={{ color: ui.okText }}>{customDiscountCount} 专属折扣</span>
                    ) : null}
                    {activeBucketCount <= 1 &&
                    priceSyncCount === 0 &&
                    autoRaiseBothCount === 0 &&
                    syncOffCount === 0 &&
                    customDiscountCount === 0 ? (
                      <span style={{ color: ui.textMuted }}>
                        {selectedSource.published_count > 0 ? '单渠道分组托管中' : '暂未上架模型'}
                      </span>
                    ) : null}
                  </div>
                </div>
              </div>

              {/* 下层：编辑上游源运营策略与风控配置属性栏（销售价格同步 / 定时巡检频率 / 涨价倒挂护栏 / 低余额熔断阈值 / 币种换算） */}
              {(() => {
                const autoPriceSyncOn = selectedSource.auto_price_sync === 1;
                const syncMinutes = selectedSource.auto_sync_interval_minutes || 0;
                const syncEnabled = syncMinutes > 0;

                const guardMode = selectedSource.price_guard_mode || 'warn';
                const guardLabel = PRICE_GUARD_LABELS[guardMode] || '仅预警';
                const [guardDotColor, guardValueColor] =
                  guardMode === 'auto_raise_both' || guardMode === 'auto_raise'
                    ? [ui.infoText, ui.infoText]
                    : guardMode === 'auto_pause'
                      ? [ui.warnDot, ui.warnText]
                      : [ui.borderStrong, ui.textSecondary];

                const hasMinBalance = Number.isFinite(selectedSource.min_balance_pause);
                const isBalancePaused = selectedSource.paused_by_balance === 1;
                const activeBalRule = hasMinBalance && selectedSource.account_api_supported !== 0;
                const [balDotColor, balValueColor] = isBalancePaused
                  ? [ui.errDot, ui.errText]
                  : activeBalRule
                    ? [ui.okDot, ui.text]
                    : [ui.borderStrong, ui.textSecondary];
                const minBalanceFormatted = hasMinBalance
                  ? `${formatMoney(selectedSource.min_balance_pause, activeSymbol)}${selectedSource.remote_currency ? ` ${selectedSource.remote_currency}` : ''}`
                  : '';

                const sameCurCode =
                  selectedSource.site_currency ||
                  selectedSource.remote_currency ||
                  effectiveSiteCurrencyCode;
                const remoteCurCode = selectedSource.remote_currency || '--';
                const siteCurCode = selectedSource.site_currency || effectiveSiteCurrencyCode || '--';
                const isMissingLiveFx =
                  !selectedSource.currency_same &&
                  selectedSource.currency_rate_mode !== 'manual' &&
                  selectedSource.fx_live_rate === null;
                const rawRate = selectedSource.effective_currency_rate ?? selectedSource.currency_rate ?? 1;
                const cleanRateText = Number.isFinite(rawRate) ? Number(rawRate.toFixed(6)).toString() : '1';

                const ellipsisTextStyle: React.CSSProperties = {
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                };
                const miniTagStyle = (
                  tone: 'outline' | 'neutral' | 'info' | 'danger' | 'success',
                ): React.CSSProperties => ({
                  ...badgeStyle(tone),
                  fontSize: 10,
                  lineHeight: '15px',
                  padding: '0 4px',
                  flexShrink: 0,
                });

                const configItems: Array<{
                  key: string;
                  icon: React.ReactNode;
                  label: string;
                  dotColor?: string;
                  value: string;
                  valueColor: string;
                  bold?: boolean;
                  tag?: {
                    label: string;
                    tone: 'outline' | 'neutral' | 'info' | 'danger' | 'success';
                  };
                  fullSpanOnCompact?: boolean;
                }> = [
                  {
                    key: 'price_sync',
                    icon: <SyncOutlined style={{ fontSize: 11 }} />,
                    label: '销售价格同步',
                    dotColor: autoPriceSyncOn ? ui.okDot : ui.borderStrong,
                    value: autoPriceSyncOn ? '全源统一锁定' : '按单模型配置',
                    valueColor: autoPriceSyncOn ? ui.okText : ui.textSecondary,
                    bold: autoPriceSyncOn,
                    tag: autoPriceSyncOn ? { label: '公开价+限价', tone: 'success' } : undefined,
                  },
                  {
                    key: 'sync',
                    icon: <ClockCircleOutlined style={{ fontSize: 11 }} />,
                    label: '定时巡检频率',
                    dotColor: syncEnabled ? ui.okDot : ui.borderStrong,
                    value: formatAutoSyncInterval(syncMinutes),
                    valueColor: syncEnabled ? ui.text : ui.textSecondary,
                    bold: syncEnabled,
                  },
                  {
                    key: 'guard',
                    icon: <SafetyOutlined style={{ fontSize: 11 }} />,
                    label: '涨价倒挂护栏',
                    dotColor: autoPriceSyncOn ? ui.okDot : guardDotColor,
                    value: autoPriceSyncOn ? '双向同步防亏中' : guardLabel,
                    valueColor: autoPriceSyncOn ? ui.okText : guardValueColor,
                    bold: !autoPriceSyncOn && guardMode !== 'warn',
                    tag: autoPriceSyncOn ? { label: '已接管', tone: 'outline' } : undefined,
                  },
                  {
                    key: 'balance_pause',
                    icon: <PauseCircleOutlined style={{ fontSize: 11 }} />,
                    label: '低余额熔断阈值',
                    dotColor: balDotColor,
                    value: hasMinBalance ? `< ${minBalanceFormatted}` : '仅穿仓熔断',
                    valueColor: balValueColor,
                    bold: hasMinBalance || isBalancePaused,
                    tag: isBalancePaused ? { label: '已熔断', tone: 'danger' } : undefined,
                  },
                  {
                    key: 'currency',
                    icon: <SwapOutlined style={{ fontSize: 11 }} />,
                    label: '币种换算',
                    value: selectedSource.currency_same
                      ? `同币种 · ${sameCurCode}`
                      : isMissingLiveFx
                        ? `${remoteCurCode}→${siteCurCode} 缺汇率`
                        : `1 ${remoteCurCode} = ${cleanRateText} ${siteCurCode}`,
                    valueColor: isMissingLiveFx ? ui.warnText : ui.text,
                    bold: true,
                    fullSpanOnCompact: true,
                    tag: selectedSource.currency_same
                      ? { label: '1:1', tone: 'outline' }
                      : isMissingLiveFx
                        ? undefined
                        : {
                            label: selectedSource.currency_rate_mode === 'manual' ? '手动' : '实时',
                            tone: selectedSource.currency_rate_mode === 'manual' ? 'neutral' : 'info',
                          },
                  },
                ];

                return (
                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns:
                        isMobile || isCompactDesktop
                          ? 'repeat(2, minmax(0, 1fr))'
                          : 'repeat(5, minmax(0, 1fr))',
                      gap: 1,
                      background: ui.border,
                    }}
                  >
                    {configItems.map((item) => (
                      <div
                        key={item.key}
                        style={{
                          ...configCellStyle,
                          ...(item.fullSpanOnCompact && (isMobile || isCompactDesktop)
                            ? { gridColumn: '1 / -1' }
                            : undefined),
                        }}
                      >
                        <span
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            gap: 5,
                            fontSize: isMobile ? 11.5 : 11,
                            color: ui.textMuted,
                            lineHeight: 1.3,
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {item.icon}
                          <span>{item.label}</span>
                        </span>
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 6,
                            minWidth: 0,
                            fontSize: isMobile ? 13 : 12.5,
                            lineHeight: 1.35,
                            fontVariantNumeric: 'tabular-nums',
                          }}
                        >
                          {item.dotColor ? (
                            <span
                              style={{
                                width: 6,
                                height: 6,
                                borderRadius: '50%',
                                flexShrink: 0,
                                background: item.dotColor,
                              }}
                            />
                          ) : null}
                          <span
                            style={{
                              ...ellipsisTextStyle,
                              fontWeight: item.bold ? 600 : 500,
                              color: item.valueColor,
                            }}
                          >
                            {item.value}
                          </span>
                          {item.tag ? <span style={miniTagStyle(item.tag.tone)}>{item.tag.label}</span> : null}
                        </div>
                      </div>
                    ))}
                  </div>
                );
              })()}
            </div>
          </div>
        )}
      </div>

      {/* 2. 当前上游完整运营模型定价 / 调价历史（桌面 shadcn Data Table，手机卡片列表） */}
      {!loadingList && selectedSource ? (
        <div
          ref={modelsSectionRef}
          style={{ ...cardStyle, padding: isMobile ? '12px' : '12px 14px', marginBottom: 0 }}
        >
          {/* 主工具栏：视图切换 + 状态筛选 + 专属折扣 + 搜索 */}
          <div
            style={{
              display: 'flex',
              flexDirection: isMobile ? 'column' : 'row',
              alignItems: isMobile ? 'stretch' : 'center',
              justifyContent: 'flex-start',
              gap: 10,
              flexWrap: isMobile ? 'nowrap' : 'wrap',
              marginBottom: 10,
            }}
          >
            <Segmented
              block={isMobile}
              size={isMobile ? 'middle' : 'small'}
              value={detailTab}
              onChange={(val) => handleSwitchDetailTab(val as DetailTab)}
              options={[
                {
                  label: (
                    <Space size={5}>
                      <AppstoreOutlined style={{ fontSize: isMobile ? 14 : 12 }} />
                      <span>运营模型 ({models.length})</span>
                    </Space>
                  ),
                  value: 'models',
                },
                {
                  label: (
                    <Space size={5}>
                      <HistoryOutlined style={{ fontSize: isMobile ? 14 : 12 }} />
                      <span>调价历史</span>
                    </Space>
                  ),
                  value: 'history',
                },
              ]}
            />

            {detailTab === 'models' ? (
              <div
                style={{
                  display: 'flex',
                  flexDirection: isMobile ? 'column' : 'row',
                  alignItems: isMobile ? 'stretch' : 'center',
                  gap: 8,
                  flexWrap: isMobile ? 'nowrap' : 'wrap',
                }}
              >
                <Segmented
                  block={isMobile}
                  size={isMobile ? 'small' : 'small'}
                  value={saleFilter}
                  onChange={(val) => setSaleFilter(val as SaleFilter)}
                  options={[
                    { label: `全部 ${models.length}`, value: 'all' },
                    { label: `已上架 ${publishedModelsCount}`, value: 'published' },
                    { label: '未上架', value: 'unpublished' },
                    ...(isCurrentSourceMirror && excludedModelsCount > 0
                      ? [{ label: `已屏蔽 ${excludedModelsCount}`, value: 'excluded' }]
                      : []),
                    ...(issueModelsCount > 0
                      ? [{ label: `异常 ${issueModelsCount}`, value: 'issues' }]
                      : []),
                  ]}
                />
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, width: isMobile ? '100%' : 'auto' }}>
                  <Input
                    size={isMobile ? 'middle' : 'small'}
                    allowClear
                    prefix={<SearchOutlined style={{ color: ui.textMuted, fontSize: isMobile ? 14 : 12 }} />}
                    placeholder="搜索模型 ID、名称、厂商..."
                    value={modelKeyword}
                    onChange={(e) => setModelKeyword(e.target.value)}
                    style={{ width: isMobile ? undefined : 220, flex: isMobile ? 1 : undefined }}
                  />
                  <button
                    type="button"
                    onClick={() => setOnlyCustomDiscount(!onlyCustomDiscount)}
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      height: isMobile ? 40 : 24,
                      padding: isMobile ? '0 12px' : '0 9px',
                      borderRadius: isMobile ? 8 : 6,
                      fontSize: isMobile ? 13.5 : 12,
                      cursor: 'pointer',
                      flexShrink: 0,
                      whiteSpace: 'nowrap',
                      transition: 'all 0.15s ease',
                      background: onlyCustomDiscount ? ui.activeBg : 'transparent',
                      color: onlyCustomDiscount ? ui.activeText : ui.textSecondary,
                      border: `1px solid ${onlyCustomDiscount ? ui.activeBg : ui.border}`,
                      fontWeight: onlyCustomDiscount ? 500 : 400,
                    }}
                  >
                    <span
                      style={{
                        width: 6,
                        height: 6,
                        borderRadius: '50%',
                        background: onlyCustomDiscount ? ui.okDot : ui.borderStrong,
                      }}
                    />
                    仅专属折扣
                  </button>
                </div>
                {isMobile && isCrossCurrency ? (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      padding: '6px 10px',
                      borderRadius: 6,
                      background: ui.surfaceSubtle,
                      border: `1px solid ${ui.border}`,
                    }}
                  >
                    <span style={{ fontSize: 12, color: ui.textSecondary }}>
                      展示货币 <span style={{ color: ui.textMuted }}>({fxNoteText})</span>
                    </span>
                    {renderCurrencyModeToggle(true)}
                  </div>
                ) : null}
              </div>
            ) : (
              <div
                style={{
                  display: 'flex',
                  flexDirection: isMobile ? 'column' : 'row',
                  alignItems: isMobile ? 'stretch' : 'center',
                  gap: 8,
                  flexWrap: isMobile ? 'nowrap' : 'wrap',
                }}
              >
                {historyModelKey ? (
                  <Tag
                    closable
                    style={{
                      margin: 0,
                      borderRadius: 6,
                      width: 'fit-content',
                      background: ui.badgeBg,
                      borderColor: ui.borderStrong,
                      color: ui.text,
                    }}
                    onClose={() => {
                      setHistoryModelKey('');
                      void loadPriceHistoryForSource(selectedSource.id, '', historyChangeType);
                    }}
                  >
                    模型：{historyModelKey}
                  </Tag>
                ) : null}
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <div style={{ flex: isMobile ? 1 : undefined, minWidth: 0 }}>
                    <Segmented
                      block={isMobile}
                      size="small"
                      value={historyChangeType}
                      onChange={(val) => {
                        const nextType = String(val);
                        setHistoryChangeType(nextType);
                        void loadPriceHistoryForSource(
                          selectedSource.id,
                          historyModelKey,
                          nextType,
                        );
                      }}
                      options={[
                        { label: '全部变更', value: 'all' },
                        { label: '价格变动', value: 'price' },
                        { label: '折扣变动', value: 'discount' },
                      ]}
                    />
                  </div>
                  <Button
                    size="small"
                    icon={<SyncOutlined spin={historyLoading} />}
                    onClick={() =>
                      void loadPriceHistoryForSource(
                        selectedSource.id,
                        historyModelKey,
                        historyChangeType,
                      )
                    }
                  >
                    刷新
                  </Button>
                </div>
              </div>
            )}
          </div>

          {detailTab === 'models' ? (
            <>
              {/* 紧凑分面筛选条：品牌 + 分类（手机端单行横滑） */}
              {modelProviders.length > 0 || modelCategories.length > 0 ? (
                <div
                  style={{
                    display: 'flex',
                    flexDirection: 'column',
                    gap: isMobile ? 8 : 6,
                    padding: isMobile ? '9px 10px' : '8px 10px',
                    marginBottom: 10,
                    borderRadius: 6,
                    background: ui.surfaceSubtle,
                    border: `1px solid ${ui.border}`,
                  }}
                >
                  {modelProviders.length > 0 ? (
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: isMobile ? 6 : 5,
                        flexWrap: isMobile ? 'nowrap' : 'wrap',
                      }}
                    >
                      <span
                        style={{
                          fontSize: isMobile ? 13 : 11.5,
                          color: ui.textMuted,
                          marginRight: 2,
                          flexShrink: 0,
                          width: isMobile ? 34 : undefined,
                        }}
                      >
                        品牌
                      </span>
                      <div
                        className={isMobile ? 'tkeapi-mobile-scroll' : undefined}
                        style={
                          isMobile
                            ? {
                                display: 'flex',
                                alignItems: 'center',
                                gap: 6,
                                flexWrap: 'nowrap',
                                overflowX: 'auto',
                                WebkitOverflowScrolling: 'touch',
                                scrollbarWidth: 'none',
                                flex: 1,
                                minWidth: 0,
                                paddingRight: 4,
                              }
                            : { display: 'contents' }
                        }
                      >
                        {[
                          { name: 'all', label: `全部 (${models.length})` },
                          ...modelProviders.map((p) => ({
                            name: p.name,
                            label: `${p.name} (${p.count})`,
                          })),
                        ].map((item) => {
                          const active = modelProvider === item.name;
                          return (
                            <button
                              key={item.name}
                              type="button"
                              onClick={() => {
                                setModelProvider(item.name);
                                setModelCategory('all');
                              }}
                              style={{
                                padding: isMobile ? '0 10px' : '1px 8px',
                                height: isMobile ? 30 : 22,
                                borderRadius: isMobile ? 7 : 5,
                                fontSize: isMobile ? 13 : 11.5,
                                lineHeight: isMobile ? '28px' : '18px',
                                cursor: 'pointer',
                                flexShrink: 0,
                                whiteSpace: 'nowrap',
                                transition: 'all 0.12s ease',
                                fontWeight: active ? 500 : 400,
                                color: active ? ui.activeText : ui.textSecondary,
                                background: active ? ui.activeBg : 'transparent',
                                border: `1px solid ${active ? ui.activeBg : ui.border}`,
                              }}
                            >
                              {item.label}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}

                  {modelCategories.length > 0 ? (
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: isMobile ? 6 : 5,
                        flexWrap: isMobile ? 'nowrap' : 'wrap',
                      }}
                    >
                      <span
                        style={{
                          fontSize: isMobile ? 13 : 11.5,
                          color: ui.textMuted,
                          marginRight: 2,
                          flexShrink: 0,
                          width: isMobile ? 34 : undefined,
                        }}
                      >
                        分类
                      </span>
                      <div
                        className={isMobile ? 'tkeapi-mobile-scroll' : undefined}
                        style={
                          isMobile
                            ? {
                                display: 'flex',
                                alignItems: 'center',
                                gap: 6,
                                flexWrap: 'nowrap',
                                overflowX: 'auto',
                                WebkitOverflowScrolling: 'touch',
                                scrollbarWidth: 'none',
                                flex: 1,
                                minWidth: 0,
                                paddingRight: 4,
                              }
                            : { display: 'contents' }
                        }
                      >
                        {[
                          { name: 'all', label: `全部 (${modelsInSelectedProvider.length})` },
                          ...modelCategories.map((cat) => ({
                            name: cat.name,
                            label: `${cat.name} (${cat.count})`,
                          })),
                        ].map((cat) => {
                          const active = modelCategory === cat.name;
                          return (
                            <button
                              key={cat.name}
                              type="button"
                              onClick={() => setModelCategory(cat.name)}
                              style={{
                                padding: isMobile ? '0 10px' : '1px 8px',
                                height: isMobile ? 30 : 22,
                                borderRadius: isMobile ? 7 : 5,
                                fontSize: isMobile ? 13 : 11.5,
                                lineHeight: isMobile ? '28px' : '18px',
                                cursor: 'pointer',
                                flexShrink: 0,
                                whiteSpace: 'nowrap',
                                transition: 'all 0.12s ease',
                                fontWeight: active ? 500 : 400,
                                color: active ? ui.activeText : ui.textSecondary,
                                background: active ? ui.activeBg : 'transparent',
                                border: `1px solid ${active ? ui.activeBg : ui.border}`,
                              }}
                            >
                              {cat.label}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}
                </div>
              ) : null}

              {/* 批量选择悬浮操作条（shadcn zinc 高对比风格） */}
              {selectedModelKeys.length > 0 ? (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 10,
                    flexWrap: 'wrap',
                    padding: '7px 12px',
                    marginBottom: 10,
                    borderRadius: 6,
                    background: ui.surfaceMuted,
                    border: `1px solid ${ui.borderStrong}`,
                  }}
                >
                  <Space size={8}>
                    <Text strong style={{ fontSize: 12.5, color: ui.text }}>
                      已选 {selectedModelKeys.length} 个模型
                    </Text>
                    <Button
                      type="link"
                      size="small"
                      style={{ padding: 0, fontSize: 12, color: ui.textSecondary }}
                      onClick={() => setSelectedModelKeys([])}
                    >
                      清空选择
                    </Button>
                  </Space>
                  <Space size={6} wrap>
                    {isCurrentSourceMirror ? (
                      <>
                        <Button
                          size="small"
                          danger
                          loading={togglingExcluded}
                          icon={<StopOutlined />}
                          onClick={() =>
                            void handleToggleMirrorExcluded(
                              selectedModelsList
                                .map((m) => m.mid)
                                .filter((mid): mid is string => Boolean(mid)),
                              true,
                            )
                          }
                        >
                          批量屏蔽 ({selectedModelsList.length})
                        </Button>
                        <Button
                          size="small"
                          loading={togglingExcluded}
                          icon={<UndoOutlined />}
                          onClick={() =>
                            void handleToggleMirrorExcluded(
                              selectedModelsList
                                .map((m) => m.mid)
                                .filter((mid): mid is string => Boolean(mid)),
                              false,
                            )
                          }
                        >
                          批量取消屏蔽 ({selectedModelsList.length})
                        </Button>
                        {selectedPublishedModels.length > 0 ? (
                          <Button
                            size="small"
                            loading={batchToggling}
                            icon={<TeamOutlined />}
                            onClick={() => openBatchUserGroupModal()}
                          >
                            设用户组 ({selectedPublishedModels.length})
                          </Button>
                        ) : null}
                      </>
                    ) : isCurrentSourceLockedByMirror ? null : (
                      <>
                        {selectedSource?.llm_key_verified === 1 && selectedSnapshotModels.length > 0 ? (
                          <Button
                            type="primary"
                            size="small"
                            icon={<ShopOutlined />}
                            onClick={() => openPublishModal(selectedSnapshotModels, 'publish')}
                          >
                            批量上架 / 更新 ({selectedSnapshotModels.length})
                          </Button>
                        ) : null}
                        {selectedPublishedModels.length > 0 ? (
                          <>
                            {selectedSource?.auto_price_sync !== 1 ? (
                              <>
                                {selectedPublishedSnapshotModels.length > 0 ? (
                                  <Button
                                    size="small"
                                    icon={<DollarOutlined />}
                                    onClick={() =>
                                      openPublishModal(selectedPublishedSnapshotModels, 'pricing')
                                    }
                                  >
                                    批量调折扣 ({selectedPublishedSnapshotModels.length})
                                  </Button>
                                ) : null}
                                <Dropdown
                                  trigger={['click']}
                                  menu={{
                                    items: [
                                      {
                                        key: 'on',
                                        label: '单独开启（涨跌双向跟随）',
                                        onClick: () =>
                                          void handleSetBindingsAutoRaise(
                                            selectedPublishedModels
                                              .map((m) => m.mid)
                                              .filter((mid): mid is string => Boolean(mid)),
                                            1,
                                          ),
                                      },
                                      {
                                        key: 'off',
                                        label: '单独关闭（仅跟随降价）',
                                        onClick: () =>
                                          void handleSetBindingsAutoRaise(
                                            selectedPublishedModels
                                              .map((m) => m.mid)
                                              .filter((mid): mid is string => Boolean(mid)),
                                            2,
                                          ),
                                      },
                                      {
                                        key: 'inherit',
                                        label: '恢复跟随上游源护栏',
                                        onClick: () =>
                                          void handleSetBindingsAutoRaise(
                                            selectedPublishedModels
                                              .map((m) => m.mid)
                                              .filter((mid): mid is string => Boolean(mid)),
                                            0,
                                          ),
                                      },
                                    ],
                                  }}
                                >
                                  <Button
                                    size="small"
                                    loading={batchToggling}
                                    icon={<RiseOutlined />}
                                  >
                                    自动提价 ({selectedPublishedModels.length})
                                    <DownOutlined style={{ fontSize: 10, marginLeft: 2 }} />
                                  </Button>
                                </Dropdown>
                              </>
                            ) : null}
                            <Button
                              size="small"
                              loading={batchToggling}
                              icon={<TeamOutlined />}
                              onClick={() => openBatchUserGroupModal()}
                            >
                              设用户组 ({selectedPublishedModels.length})
                            </Button>
                            {selectedPausedModels.length > 0 ? (
                              <Button
                                size="small"
                                loading={batchToggling}
                                icon={<CheckCircleOutlined />}
                                onClick={() =>
                                  void handleToggleBindingsActive(
                                    selectedPausedModels
                                      .map((m) => m.mid)
                                      .filter((mid): mid is string => Boolean(mid)),
                                    true,
                                  )
                                }
                              >
                                批量开启 ({selectedPausedModels.length})
                              </Button>
                            ) : null}
                            {selectedSellingModels.length > 0 ? (
                              <Button
                                size="small"
                                loading={batchToggling}
                                icon={<StopOutlined />}
                                onClick={() =>
                                  void handleToggleBindingsActive(
                                    selectedSellingModels
                                      .map((m) => m.mid)
                                      .filter((mid): mid is string => Boolean(mid)),
                                    false,
                                  )
                                }
                              >
                                批量下架 ({selectedSellingModels.length})
                              </Button>
                            ) : null}
                            <Popconfirm
                              title={`确认彻底移除 ${selectedPublishedModels.length} 个模型？`}
                              description="将删除本站独家模型、解绑路由及无引用计费规则；如仅临时停售请点「批量下架」。"
                              okText="确认移除"
                              okButtonProps={{ danger: true }}
                              cancelText="取消"
                              onConfirm={() =>
                                void handleUnpublishModels(
                                  selectedPublishedModels
                                    .map((m) => m.mid)
                                    .filter((mid): mid is string => Boolean(mid)),
                                  true,
                                )
                              }
                            >
                              <Button
                                size="small"
                                danger
                                loading={unpublishing}
                                icon={<DeleteOutlined />}
                              >
                                批量移除 ({selectedPublishedModels.length})
                              </Button>
                            </Popconfirm>
                          </>
                        ) : null}
                      </>
                    )}
                  </Space>
                </div>
              ) : null}

              {isMobile ? (
                <MobileCardList<RemoteModelItem>
                  dataSource={filteredModels}
                  loading={modelsLoading}
                  rowKey={(m) => m.mid || m.model_id}
                  pagination={listPagination({
                    current: safeModelsPage,
                    pageSize: modelsPager.pageSize,
                    onChange: modelsPager.onChange,
                    pageSizeOptions: ['20', '50', '100'],
                    showQuickJumper: false,
                    showTotal: (total) => `共 ${total} 个模型`,
                  })}
                  renderCard={(m) => {
                    const rowKey = m.mid || m.model_id;
                    const b = m.mid ? bindingsMap.get(m.mid) : undefined;
                    const canPublish = selectedSource?.llm_key_verified === 1;
                    const allowed = isModelAllowedByToken(
                      selectedSource?.llm_token_allowed_models,
                      m.model_id,
                    );
                    const publishDisabled = Boolean(m.billing_invalid || !m.mid || !allowed);
                    const inSnapshot = Boolean(m.mid && snapshotByMid.has(m.mid));
                    const isMirrorExcluded = Boolean(
                      isCurrentSourceMirror && m.mid && mirrorExcludedSet.has(m.mid),
                    );
                    const canSelect = isCurrentSourceLockedByMirror
                      ? false
                      : isCurrentSourceMirror
                        ? Boolean(m.mid)
                        : (selectedSource?.llm_key_verified === 1 || publishedModelsCount > 0) &&
                          Boolean(m.mid && (b || (!m.billing_invalid && canPublish && allowed)));
                    const isChecked = selectedModelKeys.includes(rowKey);
                    const displayMid =
                      b?.local_mid ||
                      (selectedSource?.source_code && m.mid
                        ? `${selectedSource.source_code}-${m.mid}`
                        : m.mid);
                    const metaParts = [m.provider, m.api_provider, m.category]
                      .map((s) => s?.trim())
                      .filter((s): s is string => Boolean(s));
                    const localClassParts = b
                      ? [b.local_provider_name, b.local_api_provider_name, b.local_type_name]
                          .map((s) => s?.trim())
                          .filter((s): s is string => Boolean(s))
                      : [];
                    const parsed = parseRemoteModelBilling(m.billing, m.discounts, m.category);
                    const d = m.discounts;
                    const eff = d?.effective_discount ?? 1;
                    const hasDiscount = Math.abs(eff - 1) > 1e-6;
                    const scheduleSlots = parseDiscountScheduleSlots(
                      d?.effective_discount_schedule || d?.discount_schedule,
                    );
                    const siteResCount =
                      d?.resolution_discounts && typeof d.resolution_discounts === 'object'
                        ? Object.keys(d.resolution_discounts).length
                        : 0;
                    const userResCount =
                      d?.user_model_resolution_discounts &&
                      typeof d.user_model_resolution_discounts === 'object'
                        ? Object.keys(d.user_model_resolution_discounts).length
                        : 0;
                    const totalResCount = siteResCount + userResCount;

                    const isRefreshingRow = refreshingModelKeys.has(
                      buildModelRefreshKey(selectedSource?.id, m),
                    );
                    const isChatCat =
                      (m.category || '').toLowerCase().includes('chat') ||
                      (m.category || '').includes('聊天');
                    const cacheReadEff =
                      isChatCat &&
                      d?.cache_read_effective_discount !== null &&
                      d?.cache_read_effective_discount !== undefined &&
                      Number.isFinite(d.cache_read_effective_discount)
                        ? d.cache_read_effective_discount
                        : null;
                    const hasDistinctCacheRead =
                      cacheReadEff !== null && Math.abs(cacheReadEff - eff) > 1e-6;
                    const upstreamProfile = resolveUpstreamDiscountProfile(m.discounts);
                    const syncSched = b ? b.sync_discount_schedule !== 0 : true;
                    const billingInf = b ? (b.billing_inflation ?? 1.0) : 1.0;
                    const billingMismatch = Boolean(b?.billing_mismatch);
                    const baseRemoteRate = m.discounts
                      ? syncSched
                        ? upstreamProfile.regularRate
                        : upstreamProfile.peakRate
                      : (b?.last_remote_effective_discount ?? 1.0);
                    const costRate = Math.round(baseRemoteRate * billingInf * 10000) / 10000;
                    const hasFloor = Boolean(
                      b && b.local_site_discount_enabled === 1 && b.local_site_discount > 0,
                    );
                    const floorRate = b && hasFloor ? b.local_site_discount : null;
                    const marginPct =
                      !billingMismatch && floorRate !== null && floorRate > 0
                        ? ((floorRate - costRate) / floorRate) * 100
                        : null;
                    const rawRetailRate =
                      b && b.local_global_discount_enabled === 1 && b.local_global_discount > 0
                        ? Math.min(1.0, b.local_global_discount)
                        : 1.0;
                    const effectiveRetailRate =
                      floorRate !== null ? Math.max(floorRate, rawRetailRate) : rawRetailRate;
                    const retailMarginPct =
                      !billingMismatch &&
                      floorRate !== null &&
                      effectiveRetailRate > floorRate + 1e-6 &&
                      effectiveRetailRate > 0
                        ? ((effectiveRetailRate - costRate) / effectiveRetailRate) * 100
                        : null;
                    const isInverted = Boolean(
                      b &&
                        (b.cost_inverted === 1 ||
                          billingMismatch ||
                          (floorRate === null ? costRate > 1e-6 : floorRate < costRate - 1e-6)),
                    );
                    const statusMeta = b ? getBindingStatusMeta(b) : null;

                    return (
                      <MobileCard
                        title={
                          <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                            {canSelect ? (
                              <Checkbox
                                checked={isChecked}
                                style={{ marginTop: 2 }}
                                onChange={(e) => {
                                  if (e.target.checked) {
                                    setSelectedModelKeys((prev) =>
                                      Array.from(new Set([...prev, rowKey])),
                                    );
                                  } else {
                                    setSelectedModelKeys((prev) => prev.filter((k) => k !== rowKey));
                                  }
                                }}
                              />
                            ) : null}
                            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, minWidth: 0, flex: 1 }}>
                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                <span style={{ color: ui.text, wordBreak: 'break-word' }}>
                                  {m.display_name || m.model_id}
                                </span>
                              </div>
                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                <code
                                  style={{ ...codePillStyle, cursor: 'pointer', fontSize: 12, padding: '1px 6px' }}
                                  onClick={() => void handleCopy(m.model_id, '模型 ID')}
                                >
                                  {m.model_id}
                                  <CopyOutlined style={{ marginLeft: 4, fontSize: 10, opacity: 0.55 }} />
                                </code>
                                {displayMid ? (
                                  <code
                                    style={{ ...codePillStyle, cursor: 'pointer', fontSize: 12, padding: '1px 6px' }}
                                    onClick={() => void handleCopy(displayMid, '模型 MID')}
                                  >
                                    {displayMid}
                                  </code>
                                ) : null}
                              </div>
                              {metaParts.length > 0 || m.billing_invalid ? (
                                <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                                  {metaParts.map((tag, idx) => (
                                    <span
                                      key={`${tag}-${idx}`}
                                      style={{
                                        ...badgeStyle('neutral'),
                                        fontSize: 11,
                                        padding: '0 6px',
                                        lineHeight: '18px',
                                        fontWeight: 400,
                                      }}
                                    >
                                      {tag}
                                    </span>
                                  ))}
                                  {m.billing_invalid ? (
                                    <span style={badgeStyle('danger')}>计费无效</span>
                                  ) : null}
                                </div>
                              ) : null}
                            </div>
                          </div>
                        }
                        extra={
                          isMirrorExcluded ? (
                            <span style={badgeStyle('warning')}>镜像已屏蔽</span>
                          ) : b && statusMeta ? (
                            <span style={badgeStyle(statusMeta.tone)}>{statusMeta.label}</span>
                          ) : (
                            <span style={badgeStyle('outline')}>未上架</span>
                          )
                        }
                      >
                        <CardRow label="拿货价">
                          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 2 }}>
                            <span style={{ fontSize: 12, color: ui.textMuted }}>
                              {!inSnapshot
                                ? '上游已下架，暂无最新定价'
                                : m.billing_invalid
                                  ? '未配置有效计费'
                                  : parsed.ruleLabel}
                            </span>
                            {inSnapshot
                              ? renderCompactPriceList(
                                  parsed.entries,
                                  displayCurrencySymbol,
                                  isLight,
                                  priceFormatOptions,
                                )
                              : null}
                          </div>
                        </CardRow>

                        {d ? (
                          <CardRow label="源站折扣">
                            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 6, flexWrap: 'wrap' }}>
                              <strong style={{ color: hasDiscount ? ui.text : ui.textSecondary }}>
                                {hasDiscount ? formatDiscount(eff) : '1x'}
                              </strong>
                              {d.user_model_discount !== null && d.user_model_discount !== undefined ? (
                                <span style={{ fontSize: 12.5, color: ui.okText, fontWeight: 500 }}>
                                  专属 {formatDiscount(d.user_model_discount)}
                                </span>
                              ) : d.user_model_cache_read_discount !== null &&
                                d.user_model_cache_read_discount !== undefined ? (
                                <span style={{ fontSize: 12.5, color: ui.okText, fontWeight: 500 }}>
                                  专属读缓 {formatDiscount(d.user_model_cache_read_discount)}
                                </span>
                              ) : null}
                              {upstreamProfile.scheduleKind === 'limited' &&
                              upstreamProfile.limitedDiscount !== null ? (
                                <span style={{ fontSize: 12.5, color: ui.textSecondary }}>
                                  限时 {formatDiscount(upstreamProfile.limitedDiscount)}
                                </span>
                              ) : null}
                              {hasDistinctCacheRead && cacheReadEff !== null ? (
                                <span style={{ fontSize: 12.5, color: ui.textMuted }}>
                                  读缓 {formatDiscount(cacheReadEff)}
                                </span>
                              ) : null}
                              {scheduleSlots.length > 0 ? (
                                <Popover
                                  trigger="click"
                                  title={`${m.model_id} · 时段/峰谷折扣计划 (${scheduleSlots.length} 档)`}
                                  content={renderDiscountSchedulePopover(scheduleSlots, isLight)}
                                >
                                  <span
                                    style={{
                                      fontSize: 12.5,
                                      color: ui.textSecondary,
                                      textDecoration: 'underline',
                                      cursor: 'pointer',
                                    }}
                                  >
                                    时段 {scheduleSlots.length}档
                                  </span>
                                </Popover>
                              ) : null}
                              {totalResCount > 0 ? (
                                <span style={{ fontSize: 12.5, color: ui.textMuted }}>
                                  分辨率 {totalResCount}项
                                </span>
                              ) : null}
                            </div>
                          </CardRow>
                        ) : null}

                        {b ? (
                          <CardRow label="本站售卖">
                            <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: 4 }}>
                              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 4, flexWrap: 'wrap' }}>
                                {renderLocalDiscountBadges(b)}
                                {renderAutoRaiseBadge(b)}
                                {renderAccessScopeBadge(b)}
                                {renderCustomBillingBadge(b)}
                              </div>
                              {localClassParts.length > 0 ? (
                                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 4, flexWrap: 'wrap' }}>
                                  {localClassParts.map((tag, idx) => (
                                    <span
                                      key={`${tag}-${idx}`}
                                      style={{
                                        ...badgeStyle('neutral'),
                                        fontSize: 11,
                                        padding: '0 6px',
                                        lineHeight: '18px',
                                        fontWeight: 400,
                                      }}
                                    >
                                      {tag}
                                    </span>
                                  ))}
                                </div>
                              ) : null}
                              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 6, flexWrap: 'wrap' }}>
                                {statusMeta ? (
                                  <span style={badgeStyle(statusMeta.tone)}>{statusMeta.label}</span>
                                ) : null}
                                {!hasFloor ? (
                                  <span style={badgeStyle('danger')}>无底价保护</span>
                                ) : isInverted ? (
                                  <span style={badgeStyle('danger')}>成本倒挂</span>
                                ) : retailMarginPct !== null && marginPct !== null ? (
                                  <span
                                    style={badgeStyle(
                                      retailMarginPct >= 10 ? 'success' : 'warning',
                                    )}
                                  >
                                    {`底 ${marginPct >= 0 ? '+' : ''}${marginPct.toFixed(1)}% · 售 ${retailMarginPct >= 0 ? '+' : ''}${retailMarginPct.toFixed(1)}%`}
                                  </span>
                                ) : (
                                  <span
                                    style={badgeStyle(
                                      marginPct !== null && marginPct >= 10 ? 'success' : 'warning',
                                    )}
                                  >
                                    {marginPct !== null ? `${marginPct >= 0 ? '+' : ''}${marginPct.toFixed(1)}%` : '--'}
                                  </span>
                                )}
                              </div>
                            </div>
                          </CardRow>
                        ) : canPublish && !allowed ? (
                          <CardRow label="授权状态">
                            <span style={badgeStyle('warning')}>调用密钥未授权</span>
                          </CardRow>
                        ) : null}

                        <CardActions>
                          {isCurrentSourceMirror ? (
                            m.mid ? (
                              <Button
                                size="small"
                                danger={!isMirrorExcluded}
                                icon={isMirrorExcluded ? <UndoOutlined /> : <StopOutlined />}
                                loading={togglingExcluded}
                                onClick={() =>
                                  m.mid &&
                                  void handleToggleMirrorExcluded([m.mid], !isMirrorExcluded)
                                }
                              >
                                {isMirrorExcluded ? '取消屏蔽' : '镜像屏蔽'}
                              </Button>
                            ) : null
                          ) : isCurrentSourceLockedByMirror ? null : !b ? (
                            canPublish ? (
                              <Button
                                type="primary"
                                size="small"
                                icon={<CloudUploadOutlined />}
                                disabled={publishDisabled}
                                onClick={() => openPublishModal([m], 'publish')}
                              >
                                上架
                              </Button>
                            ) : null
                          ) : (
                            <>
                              {inSnapshot ? (
                                <Button
                                  size="small"
                                  icon={<EditOutlined />}
                                  onClick={() => openPublishModal([m], 'publish')}
                                >
                                  编辑
                                </Button>
                              ) : null}
                              <Popconfirm
                                title={`确认移除「${m.display_name || m.model_id}」？`}
                                description="将删除本站模型、解绑路由并清理无引用计费规则；如仅需临时停售请在编辑弹窗中关闭售卖开关。"
                                okText="确认移除"
                                okButtonProps={{ danger: true }}
                                cancelText="取消"
                                onConfirm={() => m.mid && void handleUnpublishModels([m.mid], true)}
                              >
                                <Button size="small" danger icon={<DeleteOutlined />}>
                                  移除
                                </Button>
                              </Popconfirm>
                            </>
                          )}
                          <Button
                            size="small"
                            icon={<SyncOutlined spin={isRefreshingRow} />}
                            loading={isRefreshingRow}
                            disabled={syncingActive || isCurrentSourceLockedByMirror}
                            onClick={() => void handleRefreshSingleModel(m)}
                          >
                            刷新
                          </Button>
                          {inSnapshot ? (
                            <Button
                              size="small"
                              icon={<CopyOutlined />}
                              onClick={() => setCopyLocalModel(m)}
                            >
                              复制
                            </Button>
                          ) : null}
                          {inSnapshot ? (
                            <Button
                              size="small"
                              icon={<EyeOutlined />}
                              onClick={() => setInspectModel(m)}
                            >
                              详细
                            </Button>
                          ) : null}
                          <Button
                            size="small"
                            icon={<HistoryOutlined />}
                            onClick={() => handleInspectModelHistory(m.mid || m.model_id)}
                          >
                            历史
                          </Button>
                        </CardActions>
                      </MobileCard>
                    );
                  }}
                />
              ) : (
                <Table<RemoteModelItem>
                  className="tkeapi-shadcn-table"
                  rowKey={(m) => m.mid || m.model_id}
                  loading={modelsLoading}
                  columns={modelColumns}
                  dataSource={filteredModels}
                  rowSelection={
                    isCurrentSourceLockedByMirror
                      ? undefined
                      : isCurrentSourceMirror
                        ? {
                            selectedRowKeys: selectedModelKeys,
                            onChange: (keys) => setSelectedModelKeys(keys),
                            getCheckboxProps: (m) => ({
                              disabled: !m.mid,
                            }),
                          }
                        : selectedSource?.llm_key_verified === 1 || publishedModelsCount > 0
                          ? {
                              selectedRowKeys: selectedModelKeys,
                              onChange: (keys) => setSelectedModelKeys(keys),
                              getCheckboxProps: (m) => {
                                const hasBinding = Boolean(m.mid && bindingsMap.has(m.mid));
                                const canPublishRow =
                                  selectedSource?.llm_key_verified === 1 &&
                                  !m.billing_invalid &&
                                  isModelAllowedByToken(
                                    selectedSource?.llm_token_allowed_models,
                                    m.model_id,
                                  );
                                return {
                                  disabled: Boolean(!m.mid || (!hasBinding && !canPublishRow)),
                                };
                              },
                            }
                          : undefined
                  }
                  size="small"
                  pagination={listPagination({
                    current: safeModelsPage,
                    pageSize: modelsPager.pageSize,
                    onChange: modelsPager.onChange,
                    showSizeChanger: true,
                    showQuickJumper: false,
                    pageSizeOptions: ['20', '50', '100'],
                    showTotal: (total) => `共 ${total} 个模型`,
                  })}
                  scroll={{ x: 1260 }}
                  locale={{
                    emptyText: (
                      <Empty
                        image={Empty.PRESENTED_IMAGE_SIMPLE}
                        description={
                          models.length === 0
                            ? '当前模型源暂无同步到的运营模型，点击上方「立即刷新」获取最新数据'
                            : '当前筛选条件下无匹配模型'
                        }
                      />
                    ),
                  }}
                />
              )}
            </>
          ) : isMobile ? (
            <MobileCardList<RemotePriceHistoryItem>
              dataSource={historyItems}
              loading={historyLoading}
              rowKey={(item) =>
                item.id != null
                  ? String(item.id)
                  : `${item.mid || item.model_key || ''}|${item.change_type || ''}|${item.created_at || ''}|${item.previous_discount ?? ''}|${item.current_discount ?? ''}`
              }
              pagination={listPagination({
                defaultPageSize: 20,
                showSizeChanger: false,
                showQuickJumper: false,
              })}
              renderCard={(item) => {
                const meta = [item.provider_name, item.type_name].filter(Boolean).join(' · ');
                const subId = [item.model_key, item.mid ? `MID ${item.mid}` : '']
                  .filter(Boolean)
                  .join(' · ');
                return (
                  <MobileCard
                    title={
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                        <span style={{ color: ui.text }}>
                          {item.model_name || item.model_key || item.mid || '--'}
                        </span>
                        {meta ? (
                          <span style={{ fontSize: 12.5, fontWeight: 400, color: ui.textMuted }}>
                            {meta}
                          </span>
                        ) : null}
                      </div>
                    }
                    extra={
                      <span style={badgeStyle(item.change_type === 'price' ? 'warning' : 'neutral')}>
                        {item.change_type === 'price'
                          ? '调价'
                          : item.change_type === 'discount'
                            ? '折扣'
                            : item.change_type || '变更'}
                      </span>
                    }
                  >
                    <div style={{ fontSize: 14, color: ui.text, lineHeight: 1.5, marginBottom: 4 }}>
                      {item.change_summary || '--'}
                    </div>
                    {item.previous_discount !== null &&
                    item.previous_discount !== undefined &&
                    item.current_discount !== null &&
                    item.current_discount !== undefined ? (
                      <CardRow label="折扣变化">
                        <span style={{ fontVariantNumeric: 'tabular-nums' }}>
                          {formatDiscount(item.previous_discount)} → {formatDiscount(item.current_discount)}
                        </span>
                      </CardRow>
                    ) : null}
                    {subId ? (
                      <CardRow label="标识">
                        <span style={{ fontFamily: ui.mono, fontSize: 12.5, wordBreak: 'break-all' }}>
                          {subId}
                        </span>
                      </CardRow>
                    ) : null}
                    <CardRow label="时间">
                      <span style={{ fontVariantNumeric: 'tabular-nums', color: ui.textSecondary }}>
                        {item.created_at || '--'}
                      </span>
                    </CardRow>
                  </MobileCard>
                );
              }}
            />
          ) : (
            <Table<RemotePriceHistoryItem>
              className="tkeapi-shadcn-table"
              rowKey={(item) =>
                item.id != null
                  ? String(item.id)
                  : `${item.mid || item.model_key || ''}|${item.change_type || ''}|${item.created_at || ''}|${item.previous_discount ?? ''}|${item.current_discount ?? ''}`
              }
              loading={historyLoading}
              columns={historyColumns}
              dataSource={historyItems}
              size="small"
              pagination={listPagination({
                defaultPageSize: 20,
                pageSizeOptions: ['20', '50', '100'],
                showQuickJumper: false,
              })}
              scroll={{ x: 760 }}
              locale={{ emptyText: '暂无调价或折扣变动记录' }}
            />
          )}
        </div>
      ) : null}

      {/* 源站镜像关闭与策略记录抽屉 */}
      <DisableMirrorModal
        open={disableMirrorOpen}
        source={selectedSource}
        onCancel={() => setDisableMirrorOpen(false)}
        onCompleted={(job) => {
          setDisableMirrorOpen(false);
          setMirrorDrawerOpen(false);
          setActiveMirror(null);
          if (job) {
            setActiveMirrorJob(job);
          } else {
            void reloadSourcesList();
            if (selectedSource) {
              void loadModelsForSource(selectedSource.id, false);
            }
          }
        }}
      />
      <MirrorManageDrawer
        open={mirrorDrawerOpen}
        source={selectedSource}
        onClose={() => setMirrorDrawerOpen(false)}
        onJobStarted={(job) => {
          setActiveMirrorJob(job);
          setLastFinishedMirrorJob(null);
        }}
        onOpenDisable={() => {
          setMirrorDrawerOpen(false);
          setDisableMirrorOpen(true);
        }}
      />

      {/* 绑定 / 编辑模型源弹窗（含插件专用调用密钥管理） */}
      <SourceEditModal
        open={modalOpen}
        editingSource={editingSource}
        activeMirror={activeMirror}
        siteCurrencyCode={effectiveSiteCurrencyCode}
        siteCurrencySymbol={effectiveSiteCurrencySymbol}
        isLight={isLight}
        ui={ui}
        onClose={() => setModalOpen(false)}
        onSaved={handleSourceSaved}
        onSourcePatched={handleSourcePatched}
      />
      {/* 解绑模型源确认弹窗（含影响范围预检与在途任务拦截） */}
      <Modal
        open={Boolean(deleteTarget)}
        title={deleteTarget ? `解绑模型源 · ${deleteTarget.name}` : '解绑模型源'}
        onCancel={() => {
          if (!deletingSource) {
            deletePreviewReqSeq.current += 1;
            setDeleteTarget(null);
            setDeletePreview(null);
          }
        }}
        width={isMobile ? 'calc(100vw - 24px)' : 460}
        destroyOnHidden
        footer={
          <Space size={8}>
            <Button
              disabled={deletingSource}
              onClick={() => {
                deletePreviewReqSeq.current += 1;
                setDeleteTarget(null);
                setDeletePreview(null);
              }}
            >
              取消
            </Button>
            <Button
              type="primary"
              danger
              loading={deletingSource}
              disabled={
                deletePreviewLoading ||
                !deletePreview ||
                (deletePreview.running_async_tasks > 0 && !forceDeleteRunningTasks)
              }
              onClick={() => void handleConfirmDeleteSource()}
            >
              确认解绑
            </Button>
          </Space>
        }
      >
        {deletePreviewLoading ? (
          <div style={{ display: 'flex', justifyContent: 'center', padding: '24px 0' }}>
            <Spin />
          </div>
        ) : (
          <Space vertical size={10} style={{ width: '100%', padding: '4px 0' }}>
            <Text style={{ fontSize: 13 }}>
              确认解绑「{deleteTarget?.name}」？将清理托管渠道与关联的无引用计费规则。
            </Text>
            {deletePreview ? (
              <div
                style={{
                  padding: '8px 10px',
                  borderRadius: 6,
                  background: ui.surfaceSubtle,
                  border: `1px solid ${ui.border}`,
                  fontSize: 12,
                  color: ui.textSecondary,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                }}
              >
                <span>
                  本源独占模型：<strong style={{ color: ui.text }}>{deletePreview.orphan_models.length}</strong> 个
                  {deletePreview.orphan_models.length > 0 ? '（将删除或下架）' : ''}
                </span>
                {deletePreview.shared_models_count > 0 ? (
                  <span>
                    多源共用模型：<strong style={{ color: ui.text }}>{deletePreview.shared_models_count}</strong> 个（仅解除本源路由，保留模型）
                  </span>
                ) : null}
                {deletePreview.external_config_refs > 0 ? (
                  <span>
                    外部渠道引用：<strong style={{ color: ui.text }}>{deletePreview.external_config_refs}</strong> 处（保留上游预设，避免影响其他渠道）
                  </span>
                ) : null}
              </div>
            ) : null}
            {deletePreview?.mirror_enabled ? (
              <Alert
                type="warning"
                showIcon
                title="该模型源当前处于「源站镜像」模式"
                description="解绑后将自动退出源站镜像并解除对其他模型源的锁定；如需从快照一键还原旧模型与渠道，请先关闭源站镜像后再解绑。"
              />
            ) : null}
            {(deletePreview?.running_async_tasks ?? 0) > 0 ? (
              <Alert
                type="error"
                showIcon
                title={`存在 ${deletePreview!.running_async_tasks} 个进行中的异步任务`}
                description={
                  <Space vertical size={6} style={{ width: '100%', fontSize: 12 }}>
                    <span>此时解绑可能导致视频/图片等异步任务回调结算失败，建议等待任务完成后再解绑。</span>
                    <Checkbox
                      checked={forceDeleteRunningTasks}
                      onChange={(e) => setForceDeleteRunningTasks(e.target.checked)}
                    >
                      仍要强制解绑并忽略在途任务
                    </Checkbox>
                  </Space>
                }
              />
            ) : null}
            {deletePreview?.has_remote_llm_token ? (
              <Checkbox
                checked={revokeRemoteToken}
                onChange={(e) => setRevokeRemoteToken(e.target.checked)}
                style={{ fontSize: 12.5 }}
              >
                同时吊销上游站点的专用调用密钥
              </Checkbox>
            ) : null}
          </Space>
        )}
      </Modal>

      {/* 单品 / 批量上架与调价弹窗 */}
      <PublishModelModal
        open={publishModalOpen}
        mode={publishModalMode}
        source={
          selectedSource
            ? {
                id: selectedSource.id,
                source_code: selectedSource.source_code,
                name: selectedSource.name,
                currency_rate: sourceFxRate,
                remote_currency: selectedSource.remote_currency,
                remote_currency_symbol: activeSymbol,
                site_currency: effectiveSiteCurrencyCode,
                site_currency_symbol: effectiveSiteCurrencySymbol,
                currency_same: selectedSource.currency_same,
                price_guard_mode: selectedSource.price_guard_mode,
                auto_price_sync: selectedSource.auto_price_sync,
                auto_sync_interval_minutes: selectedSource.auto_sync_interval_minutes,
                last_synced_at: selectedSource.last_synced_at,
                currency_unresolved: isUnresolvedAutoFx,
              }
            : null
        }
        models={publishTargetModels}
        bindingsMap={bindingsMap}
        localClassifications={localClassifications}
        userLevels={userLevels}
        isLight={isLight}
        onClose={() => setPublishModalOpen(false)}
        onClassificationsChanged={() => {
          if (selectedSource) {
            void loadModelsForSource(selectedSource.id, false);
          }
        }}
        onSuccess={async () => {
          setSelectedModelKeys([]);
          if (selectedSource) {
            await loadModelsForSource(selectedSource.id, false);
          }
        }}
      />

      {/* 批量设置已上架模型访问用户组弹窗（不覆盖各模型单独的定价与折扣） */}
      <Modal
        open={batchUserGroupModalOpen}
        title={`批量设置访问用户组（已选 ${selectedPublishedModels.length} 个已上架模型）`}
        width={isMobile ? 'calc(100vw - 24px)' : 480}
        destroyOnHidden
        onCancel={() => {
          if (!batchUserGroupSaving) setBatchUserGroupModalOpen(false);
        }}
        okText="保存并同步分组"
        cancelText="取消"
        confirmLoading={batchUserGroupSaving}
        onOk={() => void handleSubmitBatchUserGroups()}
      >
        <Space vertical size={12} style={{ width: '100%', padding: '6px 0' }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            <Text strong style={{ fontSize: 12.5 }}>
              访问权限范围
            </Text>
            <Segmented
              block
              value={batchUserGroupMode}
              onChange={(v) => {
                const next = v as BindingAccessMode;
                setBatchUserGroupMode(next);
                if (next === 3) {
                  setBatchUserGroupIds([]);
                }
              }}
              options={BINDING_ACCESS_SEGMENT_OPTIONS}
            />
          </div>

          {batchUserGroupMode === 1 || batchUserGroupMode === 2 ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              <Text strong style={{ fontSize: 12.5 }}>
                {batchUserGroupMode === 1 ? '允许使用的用户等级' : '要排除的用户等级'}
              </Text>
              <Select
                mode="multiple"
                allowClear
                showSearch
                optionFilterProp="label"
                value={batchUserGroupIds}
                onChange={(vals) => setBatchUserGroupIds(vals)}
                placeholder={
                  batchUserGroupMode === 1
                    ? '选择允许使用的用户等级（可多选）'
                    : '选择要排除的用户等级（可多选）'
                }
                options={buildUserLevelSelectOptions(userLevels)}
                style={{ width: '100%' }}
              />
            </div>
          ) : null}

          <div
            style={{
              padding: '8px 10px',
              borderRadius: 6,
              background: ui.surfaceSubtle,
              border: `1px solid ${ui.border}`,
              fontSize: 12,
              color: ui.textSecondary,
              lineHeight: 1.5,
            }}
          >
            {batchUserGroupMode === 3
              ? '所选模型将对本站全部用户等级开放。'
              : batchUserGroupMode === 1
                ? '仅所选用户等级可发现并调用这些模型，系统将按权限签名自动分桶托管模型渠道分组。'
                : '所选用户等级不可发现或调用这些模型，其余用户等级正常可用。'}
            仅更新用户等级权限，不会修改各模型既有的定价模式或折扣。
          </div>
        </Space>
      </Modal>

      {/* 单模型接口完整数据透视弹窗 */}
      <ModelInspectModal
        model={inspectModel}
        activeSymbol={displayCurrencySymbol}
        currencyScale={displayCurrencyScale}
        isConvertedCurrency={isSiteConverted}
        fxNote={isSiteConverted ? fxNoteText : undefined}
        currencyToggle={isCrossCurrency ? renderCurrencyModeToggle(false) : undefined}
        isLight={isLight}
        refreshing={Boolean(
          inspectModel &&
            refreshingModelKeys.has(buildModelRefreshKey(selectedSource?.id, inspectModel)),
        )}
        onRefresh={isCurrentSourceLockedByMirror ? undefined : (m) => void handleRefreshSingleModel(m)}
        onClose={() => setInspectModel(null)}
        onCopy={(text, label) => void handleCopy(text, label)}
      />

      {/* 复制上游模型 / 计费规则到站点运营模型 */}
      <CopyToLocalModal
        open={Boolean(copyLocalModel)}
        source={
          selectedSource
            ? {
                id: selectedSource.id,
                name: selectedSource.name,
                remote_currency: selectedSource.remote_currency || effectiveSiteCurrencyCode,
                remote_currency_symbol:
                  selectedSource.remote_currency_symbol || effectiveSiteCurrencySymbol,
                site_currency: effectiveSiteCurrencyCode,
                site_currency_symbol: effectiveSiteCurrencySymbol,
                currency_same: selectedSource.currency_same,
                effective_currency_rate: rawSourceFx,
                currency_unresolved: isUnresolvedAutoFx,
              }
            : null
        }
        model={copyLocalModel}
        activeMirror={activeMirror}
        isLight={isLight}
        ui={ui}
        onClose={() => setCopyLocalModel(null)}
      />
    </div>
  );
};

export default TkeapiModelSourcePanel;
