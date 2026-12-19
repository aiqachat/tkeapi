/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import {
  App,
  Button,
  Grid,
  Input,
  InputNumber,
  Modal,
  Popover,
  Segmented,
  Select,
  Space,
  Switch,
  Table,
  Typography,
} from 'antd';
import {
  ClockCircleOutlined,
  ExclamationCircleOutlined,
  ExportOutlined,
  PauseCircleOutlined,
  SettingOutlined,
} from '@ant-design/icons';
import type { ColumnsType } from 'antd/es/table';
import ClassificationManager from '../../../components/Models/ClassificationManager';
import { adminRequest as request } from '../../../utils/request';
import { resolveCurrencySymbol } from '../../../utils/currency';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { modelEditPath } from '../../Models/modelPaths';
import {
  parseRemoteModelBilling,
  resolveUpstreamDiscountProfile,
  type ParsedPriceEntry,
  type RemoteModelBilling,
  type RemoteModelDiscounts,
} from './billingPricing';
import {
  BINDING_ACCESS_SEGMENT_OPTIONS,
  buildModelAutoSyncOptions,
  buildUserLevelSelectOptions,
  getAccessGroupsEmptyWarning,
  normalizeModelAutoSyncMinutes,
  PRICE_GUARD_LABELS,
  createShadcnUiTokens,
  formatAutoSyncInterval,
  formatRate,
  isAutoRaiseBothEffective,
  isFormulaMarkupMode,
  isPriceSyncMarkupMode,
  resolveBindingDirectAccessState,
  type AutoRaiseBothMode,
  type BindingAccessMode,
  type ModelAutoSyncValue,
  type UserLevelOption,
} from './shared';

const { Text } = Typography;

interface RemoteModelForwardRuleRef {
  eid?: string;
  name?: string;
}

export interface RemoteModelItem {
  id?: number;
  mid?: string;
  model_id: string;
  original_id?: string;
  display_name?: string;
  category?: string;
  provider?: string;
  api_provider?: string;
  pre_deduction?: number;
  logo?: string;
  description?: string;
  feature_attributes?: string;
  forward_rules?: RemoteModelForwardRuleRef[];
  billing_invalid?: boolean;
  billing?: (RemoteModelBilling & { pid?: string; name?: string }) | null;
  discounts?: RemoteModelDiscounts | null;
}

interface LocalClassificationOption {
  id: number;
  name: string;
  name_en?: string;
  is_active: number;
  sort_order: number;
}

export interface LocalClassificationsBundle {
  providers: LocalClassificationOption[];
  api_providers: LocalClassificationOption[];
  types: LocalClassificationOption[];
}

export interface SourceModelBinding {
  id: number;
  source_id: number;
  remote_mid: string;
  remote_model_id: string;
  local_model_id: number;
  local_mid: string;
  local_model_key: string;
  local_model_name: string;
  local_is_active: number;
  local_is_listed: number;
  local_provider_id: number | null;
  local_provider_name: string;
  local_api_provider_id: number | null;
  local_api_provider_name: string;
  local_type_id: number | null;
  local_type_name: string;
  local_billing_rule_id: number | null;
  local_billing_rule_name: string;
  local_billing_rule_pid?: string;
  custom_billing_rule?: boolean;
  local_site_discount: number;
  local_site_discount_enabled: number;
  local_global_discount: number;
  local_global_discount_enabled: number;
  local_discount_schedule?: string;
  sync_discount_schedule?: number;
  auto_raise_both_mode?: number;
  auto_raise_both_effective?: boolean;
  auto_sync_minutes?: number;
  last_price_synced_at?: string | null;
  access_scope_mode?: number;
  user_groups?: string[];
  exclude_user_groups?: string[];
  effective_access_mode?: number;
  effective_user_groups?: string[];
  effective_exclude_user_groups?: string[];
  markup_mode: string;
  markup_value: number;
  last_remote_effective_discount: number | null;
  effective_cost_rate: number | null;
  billing_inflation?: number | null;
  billing_mismatch?: boolean;
  cost_inverted: number;
  remote_missing: number;
  is_active: number;
  updated_at: string;
}

interface PublishSourceSummary {
  id: number;
  source_code?: string;
  name: string;
  currency_rate: number;
  remote_currency: string;
  remote_currency_symbol: string;
  site_currency?: string;
  site_currency_symbol?: string;
  currency_same?: boolean;
  price_guard_mode?: string;
  auto_price_sync?: number;
  auto_sync_interval_minutes?: number;
  last_synced_at?: string | null;
  currency_unresolved?: boolean;
}

interface PublishModelModalProps {
  open: boolean;
  mode: 'publish' | 'pricing';
  source: PublishSourceSummary | null;
  models: RemoteModelItem[];
  bindingsMap: Map<string, SourceModelBinding>;
  localClassifications: LocalClassificationsBundle;
  userLevels: UserLevelOption[];
  isLight: boolean;
  onClose: () => void;
  onSuccess: () => void | Promise<void>;
  onClassificationsChanged: () => void;
}

type MarkupMode = 'fixed' | 'sync' | 'add' | 'mul';
type PricingMode = 'price_sync' | 'markup' | 'manual';
type SyncMarkupMethod = 'add' | 'mul';
type QuickCalcBase = 'original' | 'cost';
type BatchManualMode = 'uniform' | 'cost_once';
type ClassSelectState = number | null | 'follow_upstream';
type ModalAccessMode = 'keep' | BindingAccessMode;

function initClassSelectState(
  hasBinding: boolean,
  boundId: number | null | undefined,
  remoteName: string | undefined,
  options: LocalClassificationOption[],
): ClassSelectState {
  if (hasBinding) {
    return boundId ?? null;
  }
  const trimmed = (remoteName || '').trim();
  if (!trimmed) return null;
  const lower = trimmed.toLowerCase();
  const matched = options.find(
    (item) =>
      item.name.trim().toLowerCase() === lower ||
      (item.name_en ? item.name_en.trim().toLowerCase() === lower : false),
  );
  return matched ? matched.id : 'follow_upstream';
}

function round4(n: number): number {
  if (!Number.isFinite(n)) return 0;
  return Math.round(n * 10000) / 10000;
}

function calcCostRate(
  model: RemoteModelItem,
  syncDiscountSchedule: boolean,
  billingInflation = 1.0,
): number {
  return calcPriceSyncPair(model, syncDiscountSchedule, billingInflation).cost;
}

function calcPriceSyncPair(
  model: RemoteModelItem,
  syncDiscountSchedule: boolean,
  billingInflation = 1.0,
): { cost: number; floor: number; retail: number } {
  const profile = resolveUpstreamDiscountProfile(model.discounts);
  const costBase = syncDiscountSchedule ? profile.regularRate : profile.peakRate;
  const pubBase = syncDiscountSchedule ? profile.regularPublicRate : profile.peakPublicRate;
  const inf = Number.isFinite(billingInflation) && billingInflation > 0 ? billingInflation : 1.0;
  const rawCost = costBase * inf;
  const cost = round4(rawCost);
  const floor = round4(Math.max(0.0001, rawCost));
  const retail = round4(Math.max(floor, pubBase * inf));
  return { cost, floor, retail };
}

function calcTargetDiscount(cost: number, mode: MarkupMode, value: number, fallback: number): number {
  if (mode === 'sync') return round4(Math.max(0.0001, cost));
  if (mode === 'add') return round4(Math.max(0.0001, cost + Math.max(0, value)));
  if (mode === 'mul') return round4(Math.max(0.0001, value > 0 ? cost * value : cost));
  return round4(Math.max(0.0001, fallback));
}

function calcSyncedSlotSell(
  slotCost: number,
  regularCost: number,
  regularSell: number,
  mode: MarkupMode,
  value: number,
): number {
  if (mode === 'sync') return round4(Math.max(0.0001, slotCost));
  if (mode === 'add') return round4(Math.max(slotCost, slotCost + Math.max(0, value)));
  if (mode === 'mul') return round4(Math.max(slotCost, value > 0 ? slotCost * value : slotCost));
  const spread = Math.max(0, regularSell - regularCost);
  return round4(Math.max(slotCost, slotCost + spread));
}

const PublishModelModal: React.FC<PublishModelModalProps> = ({
  open,
  mode,
  source,
  models,
  bindingsMap,
  localClassifications,
  userLevels,
  isLight,
  onClose,
  onSuccess,
  onClassificationsChanged,
}) => {
  const { message } = App.useApp();
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs);
  const navigate = useNavigate();
  const adminPath = localStorage.getItem('tokensbyte_admin_path') || 'admin1688';
  const isBatch = models.length > 1;
  const singleModel = models[0] || null;
  const singleBinding = singleModel?.mid ? bindingsMap.get(singleModel.mid) : undefined;
  const fxRate = source?.currency_rate && source.currency_rate > 0 ? source.currency_rate : 1.0;
  const cleanFxRate = Number.isFinite(fxRate) ? Number(fxRate.toFixed(6)).toString() : '1';
  const isCurrencyUnresolved = Boolean(source?.currency_unresolved);
  const isSourcePriceSyncLocked = source?.auto_price_sync === 1;
  // 本源镜像计费规则已按汇率直接折算为本站币种单价，故原价销售倍率恒为 1.0x
  const originalPriceRate = 1.0;

  // Single-model state
  const [localName, setLocalName] = useState('');
  const [localModelKey, setLocalModelKey] = useState('');
  const [sellingActive, setSellingActive] = useState(true);
  const [providerState, setProviderState] = useState<ClassSelectState>(null);
  const [apiProviderState, setApiProviderState] = useState<ClassSelectState>(null);
  const [typeState, setTypeState] = useState<ClassSelectState>(null);
  const [managingClassType, setManagingClassType] = useState<
    'provider' | 'api_provider' | 'type' | null
  >(null);
  const initializedKeyRef = useRef<string | null>(null);
  const initialSelling = Boolean(
    singleBinding &&
      singleBinding.is_active === 1 &&
      singleBinding.local_is_active === 1 &&
      singleBinding.local_is_listed === 1,
  );

  // Pricing state (shared for single & batch) — 默认固定原价上架
  const [pricingMode, setPricingMode] = useState<PricingMode>('manual');
  const [syncMarkupMethod, setSyncMarkupMethod] = useState<SyncMarkupMethod>('add');
  const [markupValue, setMarkupValue] = useState<number | null>(0.1);
  const [siteDiscount, setSiteDiscount] = useState<number | null>(originalPriceRate);
  const [globalDiscount, setGlobalDiscount] = useState<number | null>(originalPriceRate);
  const [syncDiscountSchedule, setSyncDiscountSchedule] = useState<boolean>(false);
  const [autoRaiseBothMode, setAutoRaiseBothMode] = useState<AutoRaiseBothMode>(0);
  // 固定调价内置一次性快捷算价状态（仅用于算出固定倍率填入，保存为 fixed 不跟随源站变动）
  const [quickCalcBase, setQuickCalcBase] = useState<QuickCalcBase>('original');
  const [quickCalcMethod, setQuickCalcMethod] = useState<SyncMarkupMethod>('add');
  const [quickCalcValue, setQuickCalcValue] = useState<number | null>(0.1);
  const [batchManualMode, setBatchManualMode] = useState<BatchManualMode>('uniform');
  // 单模型独立定时同步周期（-1=跟随源站巡检，0=此模型例外关闭自动同步，>0=单模型独立同步间隔分钟；批量混合时支持 'keep'）
  const savedSourceSyncMinutes = source?.auto_sync_interval_minutes ?? 0;
  const [modelAutoSync, setModelAutoSync] = useState<ModelAutoSyncValue>(-1);
  const [accessScopeMode, setAccessScopeMode] = useState<ModalAccessMode>(3);
  const [selectedUserGroupIds, setSelectedUserGroupIds] = useState<string[]>([]);
  const [submitting, setSubmitting] = useState(false);

  const batchHasExistingBindings = useMemo(
    () => isBatch && models.some((m) => Boolean(m.mid && bindingsMap.has(m.mid))),
    [isBatch, models, bindingsMap],
  );
  const showKeepSyncOption = isBatch && (mode === 'pricing' || batchHasExistingBindings);

  const markupMode: MarkupMode =
    pricingMode === 'price_sync'
      ? 'sync'
      : pricingMode === 'markup'
        ? syncMarkupMethod
        : 'fixed';
  const supportsAutoRaiseBoth = isFormulaMarkupMode(markupMode);
  const effectiveAutoRaiseBoth = isAutoRaiseBothEffective(
    source?.price_guard_mode,
    markupMode,
    autoRaiseBothMode,
  );
  const submitAutoRaiseBothMode: AutoRaiseBothMode = supportsAutoRaiseBoth ? autoRaiseBothMode : 0;
  const effectiveMarkupValue = markupValue ?? (syncMarkupMethod === 'mul' ? 1 : 0);
  const submitMarkupValue = pricingMode === 'markup' ? effectiveMarkupValue : 0;
  const effectiveSiteDiscount = siteDiscount ?? originalPriceRate;
  const effectiveGlobalDiscount = globalDiscount ?? effectiveSiteDiscount;
  const effectiveQuickCalcValue =
    quickCalcValue !== null && Number.isFinite(quickCalcValue)
      ? quickCalcValue
      : quickCalcMethod === 'mul'
        ? 1.15
        : 0.1;
  const modelAutoSyncOptions = useMemo(
    () =>
      buildModelAutoSyncOptions(
        savedSourceSyncMinutes,
        singleBinding?.auto_sync_minutes,
        showKeepSyncOption,
      ),
    [savedSourceSyncMinutes, singleBinding?.auto_sync_minutes, showKeepSyncOption],
  );
  const isOriginalPrice = Boolean(
    pricingMode === 'manual' &&
      !syncDiscountSchedule &&
      Math.abs(effectiveSiteDiscount - originalPriceRate) < 1e-4 &&
      Math.abs(effectiveGlobalDiscount - originalPriceRate) < 1e-4,
  );

  useEffect(() => {
    if (!open || models.length === 0) {
      initializedKeyRef.current = null;
      return;
    }
    const sourceAutoPriceSync = source?.auto_price_sync === 1;
    const initKey = `${source?.id ?? 0}:${sourceAutoPriceSync ? 1 : 0}:${savedSourceSyncMinutes}:${mode}:${models.map((m) => m.mid || m.model_id).join(',')}`;
    if (initializedKeyRef.current === initKey) return;
    initializedKeyRef.current = initKey;
    setQuickCalcBase('original');
    setQuickCalcMethod('add');
    setQuickCalcValue(0.1);
    setBatchManualMode('uniform');

    if (models.length === 1 && singleModel) {
      const b = singleModel.mid ? bindingsMap.get(singleModel.mid) : undefined;

      setLocalName(b?.local_model_name || singleModel.display_name || singleModel.model_id);
      setLocalModelKey(b?.local_model_key || singleModel.model_id);
      setProviderState(
        initClassSelectState(
          Boolean(b),
          b?.local_provider_id,
          singleModel.provider,
          localClassifications.providers,
        ),
      );
      setApiProviderState(
        initClassSelectState(
          Boolean(b),
          b?.local_api_provider_id,
          singleModel.api_provider,
          localClassifications.api_providers,
        ),
      );
      setTypeState(
        initClassSelectState(
          Boolean(b),
          b?.local_type_id,
          singleModel.category,
          localClassifications.types,
        ),
      );

      if (b) {
        setSellingActive(
          b.is_active === 1 && b.local_is_active === 1 && b.local_is_listed === 1,
        );
        const mMode = (
          sourceAutoPriceSync
            ? 'sync'
            : b.markup_mode === 'sync' || b.markup_mode === 'add' || b.markup_mode === 'mul'
              ? b.markup_mode
              : 'fixed'
        ) as MarkupMode;
        const savedSync = sourceAutoPriceSync ? true : b.sync_discount_schedule !== 0;
        const isFormula = mMode === 'add' || mMode === 'mul';
        const isPriceSync = mMode === 'sync';
        setPricingMode(isPriceSync ? 'price_sync' : isFormula ? 'markup' : 'manual');
        setModelAutoSync(normalizeModelAutoSyncMinutes(b.auto_sync_minutes));
        setSyncMarkupMethod(mMode === 'mul' ? 'mul' : 'add');
        setSyncDiscountSchedule(savedSync);
        setAutoRaiseBothMode(
          isFormula && (b.auto_raise_both_mode === 1 || b.auto_raise_both_mode === 2)
            ? b.auto_raise_both_mode
            : 0,
        );
        setMarkupValue(
          isFormula && Number.isFinite(b.markup_value)
            ? b.markup_value
            : mMode === 'mul'
              ? 1.15
              : 0.1,
        );
        if (isPriceSync) {
          const syncedPair = calcPriceSyncPair(
            singleModel,
            savedSync,
            b.billing_inflation ?? 1.0,
          );
          setSiteDiscount(syncedPair.floor);
          setGlobalDiscount(syncedPair.retail);
        } else {
          const initSite =
            b.local_site_discount_enabled === 1 && b.local_site_discount > 0
              ? b.local_site_discount
              : originalPriceRate;
          const initGlobal =
            b.local_global_discount_enabled === 1 && b.local_global_discount > 0
              ? b.local_global_discount
              : Math.max(originalPriceRate, initSite);
          setSiteDiscount(initSite);
          setGlobalDiscount(initGlobal);
        }
        const resolvedAccess = resolveBindingDirectAccessState(b, userLevels);
        setAccessScopeMode(resolvedAccess.mode);
        setSelectedUserGroupIds(resolvedAccess.groupIds);
      } else {
        setSellingActive(true);
        setSyncMarkupMethod('add');
        setAutoRaiseBothMode(0);
        setMarkupValue(0.1);
        if (sourceAutoPriceSync) {
          const syncedPair = calcPriceSyncPair(singleModel, true, 1.0);
          setPricingMode('price_sync');
          setModelAutoSync(savedSourceSyncMinutes > 0 ? -1 : 60);
          setSyncDiscountSchedule(true);
          setSiteDiscount(syncedPair.floor);
          setGlobalDiscount(syncedPair.retail);
        } else {
          setPricingMode('manual');
          setModelAutoSync(-1);
          setSyncDiscountSchedule(false);
          setSiteDiscount(originalPriceRate);
          setGlobalDiscount(originalPriceRate);
        }
        setAccessScopeMode(3);
        setSelectedUserGroupIds([]);
      }
    } else {
      const allSelectedPriceSync =
        models.length > 0 &&
        models.every((m) => Boolean(m.mid && bindingsMap.get(m.mid)?.markup_mode === 'sync'));
      const defaultToPriceSync = sourceAutoPriceSync || allSelectedPriceSync;
      const boundSyncSet = new Set<number>();
      let hasUnboundInBatch = false;
      for (const m of models) {
        const b = m.mid ? bindingsMap.get(m.mid) : undefined;
        if (b) {
          boundSyncSet.add(normalizeModelAutoSyncMinutes(b.auto_sync_minutes));
        } else {
          hasUnboundInBatch = true;
        }
      }
      if (boundSyncSet.size === 0) {
        setModelAutoSync(defaultToPriceSync && savedSourceSyncMinutes <= 0 ? 60 : -1);
      } else if (boundSyncSet.size === 1 && (!hasUnboundInBatch || boundSyncSet.has(-1))) {
        setModelAutoSync(Array.from(boundSyncSet)[0]);
      } else {
        setModelAutoSync('keep');
      }
      setPricingMode(defaultToPriceSync ? 'price_sync' : 'manual');
      setSyncMarkupMethod('add');
      setSyncDiscountSchedule(defaultToPriceSync);
      setAutoRaiseBothMode(0);
      setMarkupValue(0.1);
      setSiteDiscount(originalPriceRate);
      setGlobalDiscount(originalPriceRate);
      const hasBound =
        mode === 'pricing' || models.some((m) => Boolean(m.mid && bindingsMap.has(m.mid)));
      setAccessScopeMode(hasBound ? 'keep' : 3);
      setSelectedUserGroupIds([]);
    }
  }, [
    open,
    mode,
    source?.id,
    source?.auto_price_sync,
    savedSourceSyncMinutes,
    models,
    singleModel,
    originalPriceRate,
    bindingsMap,
    localClassifications,
    userLevels,
  ]);

  const singleProfile = useMemo(
    () => (singleModel ? resolveUpstreamDiscountProfile(singleModel.discounts) : null),
    [singleModel],
  );

  const singleBillingInflation = singleBinding ? (singleBinding.billing_inflation ?? 1.0) : 1.0;
  const singleBillingMismatch = Boolean(singleBinding?.billing_mismatch);

  const singleCost = useMemo(
    () =>
      singleModel
        ? calcCostRate(singleModel, syncDiscountSchedule, singleBillingInflation)
        : 1.0,
    [singleModel, syncDiscountSchedule, singleBillingInflation],
  );

  const parsedSingleBilling = useMemo(
    () =>
      !isBatch && singleModel
        ? parseRemoteModelBilling(singleModel.billing, singleModel.discounts, singleModel.category)
        : null,
    [isBatch, singleModel],
  );

  const siteSymbol = resolveCurrencySymbol(
    source?.site_currency_symbol,
    source?.site_currency,
    source?.remote_currency_symbol,
  );

  const applySingleFormula = (
    method: SyncMarkupMethod,
    val: number,
    syncSched: boolean,
  ) => {
    if (isBatch || !singleModel) return;
    const nextCost = calcCostRate(singleModel, syncSched, singleBillingInflation);
    const target = calcTargetDiscount(nextCost, method, val, effectiveSiteDiscount);
    setSiteDiscount(target);
    setGlobalDiscount(target);
  };

  const handlePricingModeChange = (nextMode: PricingMode) => {
    const prevMode = pricingMode;
    setPricingMode(nextMode);
    if (nextMode === 'manual') return;
    setSyncDiscountSchedule(true);
    // 从固定调价主动切入自动跟随模式且源站全局巡检未开启时，若此模型为跟随源站(-1)，自动预选每 60 分钟独立同步（显式选为 0 例外关闭或 keep 时保持原选择）
    if (prevMode === 'manual' && modelAutoSync === -1 && savedSourceSyncMinutes <= 0) {
      setModelAutoSync(60);
    }
    if (nextMode === 'price_sync') {
      if (!isBatch && singleModel) {
        const syncedPair = calcPriceSyncPair(singleModel, true, singleBillingInflation);
        setSiteDiscount(syncedPair.floor);
        setGlobalDiscount(syncedPair.retail);
      }
      return;
    }
    // 主动切入「跟随加价」时默认开启「涨跌双向跟随」，避免误以为自动跟随实际不跟涨
    setAutoRaiseBothMode(source?.price_guard_mode === 'auto_raise_both' ? 0 : 1);
    const defaultVal = syncMarkupMethod === 'mul' ? 1.15 : 0.1;
    const nextVal =
      markupValue !== null &&
      Number.isFinite(markupValue) &&
      (syncMarkupMethod === 'mul' ? markupValue > 0 : markupValue >= 0)
        ? markupValue
        : defaultVal;
    setMarkupValue(nextVal);
    applySingleFormula(syncMarkupMethod, nextVal, true);
  };

  const handleSyncMethodChange = (nextMethod: SyncMarkupMethod) => {
    setSyncMarkupMethod(nextMethod);
    const defaultVal = nextMethod === 'mul' ? 1.15 : 0.1;
    setMarkupValue(defaultVal);
    applySingleFormula(nextMethod, defaultVal, syncDiscountSchedule);
  };

  const handleApplyFixedRate = (rate: number) => {
    const clean = round4(Math.max(0.0001, rate));
    setPricingMode('manual');
    setSiteDiscount(clean);
    setGlobalDiscount(clean);
  };

  const singleQuickCalcTarget = useMemo(() => {
    const base = quickCalcBase === 'original' ? originalPriceRate : singleCost;
    if (quickCalcMethod === 'mul') {
      const m = effectiveQuickCalcValue > 0 ? effectiveQuickCalcValue : 1;
      return round4(Math.max(0.0001, base * m));
    }
    return round4(Math.max(0.0001, base + effectiveQuickCalcValue));
  }, [quickCalcBase, originalPriceRate, singleCost, quickCalcMethod, effectiveQuickCalcValue]);

  const handleApplyOriginalPrice = () => {
    setPricingMode('manual');
    setBatchManualMode('uniform');
    setSyncDiscountSchedule(false);
    setSiteDiscount(originalPriceRate);
    setGlobalDiscount(originalPriceRate);
  };

  const handleMarkupValueChange = (nextVal: number | null) => {
    setMarkupValue(nextVal);
    if (!isBatch && singleModel && nextVal !== null && Number.isFinite(nextVal) && pricingMode === 'markup') {
      if (syncMarkupMethod === 'mul' && nextVal <= 0) return;
      if (syncMarkupMethod === 'add' && nextVal < 0) return;
      applySingleFormula(syncMarkupMethod, nextVal, syncDiscountSchedule);
    }
  };

  const handleToggleSyncSchedule = (checked: boolean) => {
    setSyncDiscountSchedule(checked);
    if (pricingMode === 'price_sync') {
      if (!isBatch && singleModel) {
        const syncedPair = calcPriceSyncPair(singleModel, checked, singleBillingInflation);
        setSiteDiscount(syncedPair.floor);
        setGlobalDiscount(syncedPair.retail);
      }
      return;
    }
    if (pricingMode === 'markup' && markupValue !== null && Number.isFinite(markupValue)) {
      applySingleFormula(syncMarkupMethod, markupValue, checked);
    }
  };

  const handleAutoRaiseBothToggle = (checked: boolean) => {
    // 智能映射回后端三态（0=跟随上游源 / 1=单独开启 / 2=单独关闭），保留源级联动同时对外呈现极简开关
    const sourceIsAutoRaiseAll = source?.price_guard_mode === 'auto_raise_both';
    const nextMode: AutoRaiseBothMode = checked
      ? sourceIsAutoRaiseAll
        ? 0
        : 1
      : sourceIsAutoRaiseAll
        ? 2
        : 0;
    setAutoRaiseBothMode(nextMode);
    if (checked && !isBatch && singleModel && supportsAutoRaiseBoth) {
      const target = calcTargetDiscount(
        singleCost,
        markupMode,
        effectiveMarkupValue,
        effectiveSiteDiscount,
      );
      if (effectiveSiteDiscount < target - 1e-6) {
        setSiteDiscount(target);
      }
      if (effectiveGlobalDiscount < target - 1e-6) {
        setGlobalDiscount(target);
      }
    }
  };

  // 本站底价保护始终开启，实时按底价倍率与本地计费规则膨胀系数核算毛利与防倒挂
  const singleEffectiveFloor = effectiveSiteDiscount;
  const singleMarginPct =
    !singleBillingMismatch && singleEffectiveFloor > 0
      ? ((singleEffectiveFloor - singleCost) / singleEffectiveFloor) * 100
      : null;
  const singleRetailMarginPct =
    !singleBillingMismatch && effectiveGlobalDiscount > 0
      ? ((effectiveGlobalDiscount - singleCost) / effectiveGlobalDiscount) * 100
      : null;
  const singleInverted = singleBillingMismatch || singleEffectiveFloor < singleCost - 1e-6;
  const showRetailFloorHint =
    !isBatch &&
    effectiveGlobalDiscount > 1.0 + 1e-6 &&
    effectiveGlobalDiscount > effectiveSiteDiscount + 1e-6;
  const showRetailBelowFloorHint =
    !isBatch && effectiveGlobalDiscount < effectiveSiteDiscount - 1e-6;
  const canShowUnitPrices = Boolean(
    !isBatch &&
      parsedSingleBilling &&
      parsedSingleBilling.entries.length > 0 &&
      !singleBillingMismatch &&
      Math.abs(singleBillingInflation - 1) <= 1e-4,
  );
  const singleFormulaTarget =
    !isBatch && pricingMode === 'markup'
      ? calcTargetDiscount(singleCost, syncMarkupMethod, effectiveMarkupValue, effectiveSiteDiscount)
      : null;
  const singleFormulaDrifted = Boolean(
    singleFormulaTarget !== null &&
      (Math.abs(singleFormulaTarget - effectiveSiteDiscount) > 1e-4 ||
        Math.abs(singleFormulaTarget - effectiveGlobalDiscount) > 1e-4),
  );

  interface BatchPreviewRow {
    key: string;
    model: RemoteModelItem;
    cost: number;
    targetDiscount: number;
    targetRetailDiscount: number;
    marginPct: number;
    retailMarginPct: number;
    inverted: boolean;
    billingLabel: string;
    skipped: boolean;
  }

  const batchPreviewRows: BatchPreviewRow[] = useMemo(() => {
    if (!isBatch) return [];
    return models.map((m) => {
      const existingBinding = m.mid ? bindingsMap.get(m.mid) : undefined;
      const rowInf = existingBinding ? (existingBinding.billing_inflation ?? 1.0) : 1.0;
      const rowMismatch = Boolean(existingBinding?.billing_mismatch);
      const pair = calcPriceSyncPair(m, syncDiscountSchedule, rowInf);
      const cost = pair.cost;
      let targetDiscount: number;
      let targetRetailDiscount: number;
      if (markupMode === 'sync') {
        targetDiscount = pair.floor;
        targetRetailDiscount = pair.retail;
      } else if (markupMode === 'fixed' && batchManualMode === 'cost_once') {
        targetDiscount =
          quickCalcMethod === 'mul'
            ? round4(Math.max(0.0001, cost * (effectiveQuickCalcValue > 0 ? effectiveQuickCalcValue : 1)))
            : round4(Math.max(0.0001, cost + effectiveQuickCalcValue));
        targetRetailDiscount = targetDiscount;
      } else {
        targetDiscount = calcTargetDiscount(
          cost,
          markupMode,
          effectiveMarkupValue,
          effectiveSiteDiscount,
        );
        targetRetailDiscount = targetDiscount;
      }
      const marginPct =
        !rowMismatch && targetDiscount > 0
          ? ((targetDiscount - cost) / targetDiscount) * 100
          : -100;
      const retailMarginPct =
        !rowMismatch && targetRetailDiscount > 0
          ? ((targetRetailDiscount - cost) / targetRetailDiscount) * 100
          : -100;
      const billingLabel = existingBinding
        ? existingBinding.local_billing_rule_name || '复用原规则'
        : m.billing_invalid
          ? '计费无效(跳过)'
          : '自动新建';
      return {
        key: m.mid || m.model_id,
        model: m,
        cost,
        targetDiscount,
        targetRetailDiscount,
        marginPct,
        retailMarginPct,
        inverted: rowMismatch || targetDiscount < cost - 1e-6,
        billingLabel,
        skipped: Boolean(m.billing_invalid || !m.mid),
      };
    });
  }, [
    isBatch,
    models,
    syncDiscountSchedule,
    markupMode,
    effectiveMarkupValue,
    effectiveSiteDiscount,
    batchManualMode,
    quickCalcMethod,
    effectiveQuickCalcValue,
    bindingsMap,
  ]);

  // shadcn / zinc 黑白灰设计令牌（复用 shared.tsx 统一定义）
  const ui = createShadcnUiTokens(isLight);

  const badgeStyle = (
    tone: 'neutral' | 'info' | 'success' | 'warning' | 'danger' = 'neutral',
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
    return { ...base, background: ui.surfaceMuted, border: `1px solid ${ui.border}`, color: ui.textSecondary };
  };

  const sourceGuardMode = source?.price_guard_mode || 'warn';
  const sourceGuardLabel = PRICE_GUARD_LABELS[sourceGuardMode] || '仅预警';
  const sourceAutoRaiseAll = sourceGuardMode === 'auto_raise_both';

  const renderAutoRaiseBothRow = (compact = false) => {
    const isSyncOff = modelAutoSync === 0;
    const helperText = isSyncOff
      ? `已关闭此模型自动同步，变动跟随不生效（后台巡检与全源同步均不自动调价；恢复定时同步后将按已选「${effectiveAutoRaiseBoth ? '涨跌双向跟随' : '仅跟随降价'}」生效）`
      : effectiveAutoRaiseBoth
        ? '源站涨价按公式自动提价保毛利，降价按公式自动回落'
        : sourceAutoRaiseAll
          ? '仅源站降价时按公式回落；涨价不自动提价（倒挂仅预警）'
          : `仅源站降价时按公式回落；涨价不自动提价（按源站护栏「${sourceGuardLabel}」处理）`;

    return (
      <div
        style={{
          padding: compact ? '8px 0 0' : '9px 12px',
          borderTop: `1px solid ${ui.border}`,
          background: compact ? 'transparent' : ui.surface,
          display: 'flex',
          flexDirection: 'column',
          gap: 5,
          opacity: isSyncOff ? 0.72 : 1,
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
          }}
        >
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <span
              style={{
                fontSize: 12,
                fontWeight: 500,
                color: isSyncOff ? ui.textSecondary : ui.text,
              }}
            >
              变动跟随
            </span>
            <span
              style={{
                ...badgeStyle(isSyncOff ? 'neutral' : effectiveAutoRaiseBoth ? 'success' : 'neutral'),
                fontSize: 10.5,
                padding: '0 6px',
                lineHeight: '17px',
              }}
            >
              {isSyncOff
                ? '不生效（已关自动同步）'
                : effectiveAutoRaiseBoth
                  ? '涨跌双向跟随'
                  : '仅跟随降价'}
            </span>
          </div>
          <Segmented
            size="small"
            disabled={isSyncOff}
            value={effectiveAutoRaiseBoth ? 'both' : 'drop_only'}
            onChange={(v) => handleAutoRaiseBothToggle(v === 'both')}
            options={[
              { label: '涨跌双向跟随', value: 'both' },
              { label: '仅跟随降价', value: 'drop_only' },
            ]}
          />
        </div>
        <span style={{ fontSize: 11, lineHeight: 1.45, color: ui.textMuted }}>{helperText}</span>
      </div>
    );
  };

  /** 单模型定时同步频率与例外关闭设置条（用于「价格同步」与「跟随加价」，单模型独立保存、不改动源站其他模型） */
  const renderSyncIntervalRow = (compact = false) => {
    const lastSyncRaw =
      (!isBatch && singleBinding?.last_price_synced_at) || source?.last_synced_at || '';
    const lastSyncText = lastSyncRaw ? formatApiDateTime(lastSyncRaw) : '';
    const isKeep = modelAutoSync === 'keep';
    const isExceptionOff = modelAutoSync === 0;
    const isFollowSource = modelAutoSync === -1;
    const isCustomPositive = typeof modelAutoSync === 'number' && modelAutoSync > 0;
    const effectiveActive =
      isCustomPositive || (isFollowSource && savedSourceSyncMinutes > 0);

    const statusTone: 'neutral' | 'info' | 'success' | 'warning' = isKeep
      ? 'neutral'
      : isExceptionOff
        ? 'warning'
        : isCustomPositive
          ? 'info'
          : savedSourceSyncMinutes > 0
            ? 'success'
            : 'warning';
    const statusLabel = isKeep
      ? '保持原设置'
      : isExceptionOff
        ? '已关闭（例外排除）'
        : isCustomPositive
          ? `${formatAutoSyncInterval(modelAutoSync)}（${isBatch ? '独立周期' : '单模型独立'}）`
          : savedSourceSyncMinutes > 0
            ? `跟随源站 · ${formatAutoSyncInterval(savedSourceSyncMinutes)}`
            : '源站未开启（仅手动）';
    const helperText = isKeep
      ? '保留所选已上架模型各自的定时同步周期或例外关闭状态不变'
      : isExceptionOff
        ? isBatch
          ? '所选模型将例外排除后台自动同步，仅单模型手动刷新或在此保存时更新价格'
          : '此模型已例外排除后台自动同步，仅单模型手动刷新或在此保存时更新价格'
        : isCustomPositive
          ? `${isBatch ? '所选模型按独立周期自动同步价格（不影响同源其他模型）' : '此模型按独立周期自动同步价格（不影响同源其他模型）'}${lastSyncText ? ` · 上次同步 ${lastSyncText}` : ''}`
          : savedSourceSyncMinutes > 0
            ? `默认跟随源站「${source?.name || ''}」定时巡检，也可单独改周期或例外关闭${lastSyncText ? ` · 上次同步 ${lastSyncText}` : ''}`
            : '源站全局巡检未开启，当前仅手动刷新同步；可在右侧单独指定此模型的同步周期';

    return (
      <div
        style={{
          padding: compact ? '8px 0 0' : '9px 12px',
          borderTop: `1px solid ${ui.border}`,
          background: compact ? 'transparent' : ui.surface,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 10,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0, flex: 1 }}>
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            {isExceptionOff ? (
              <PauseCircleOutlined style={{ fontSize: 12, color: ui.warnText }} />
            ) : (
              <ClockCircleOutlined
                style={{
                  fontSize: 12,
                  color: isKeep
                    ? ui.textSecondary
                    : effectiveActive
                      ? ui.okText
                      : ui.warnText,
                }}
              />
            )}
            <span style={{ fontSize: 12, fontWeight: 500, color: ui.text }}>定时同步频率</span>
            <span
              style={{
                ...badgeStyle(statusTone),
                fontSize: 10.5,
                padding: '0 6px',
                lineHeight: '17px',
              }}
            >
              {statusLabel}
            </span>
          </div>
          <span
            style={{
              fontSize: 11,
              lineHeight: 1.45,
              color: isKeep || effectiveActive ? ui.textMuted : ui.warnText,
            }}
          >
            {helperText}
          </span>
        </div>
        <Select<ModelAutoSyncValue>
          size="small"
          value={modelAutoSync}
          onChange={(val) =>
            setModelAutoSync(val === 'keep' ? 'keep' : typeof val === 'number' ? val : -1)
          }
          options={modelAutoSyncOptions}
          popupMatchSelectWidth={false}
          style={{ minWidth: 168, flexShrink: 0 }}
        />
      </div>
    );
  };

  /** 渲染单价对比表（供卡片内联前 2 项与 Popover 完整明细复用，按源站成本 / 本站最新限价 / 本站销售价三列对齐） */
  const renderUnitPriceComparisonTable = (entries: ParsedPriceEntry[], inPopover = false) => {
    const baseCurrentRate = singleProfile?.currentRate ?? 1;
    return (
      <div style={{ overflowX: 'auto', maxHeight: inPopover ? 320 : undefined }}>
        <table
          style={{
            width: '100%',
            minWidth: inPopover ? 360 : 320,
            borderCollapse: 'collapse',
            fontSize: inPopover ? 12 : 11.5,
            fontVariantNumeric: 'tabular-nums',
          }}
        >
          <thead>
            <tr
              style={{
                borderBottom: `1px solid ${ui.border}`,
                color: ui.textMuted,
                fontSize: 10.5,
              }}
            >
              <th style={{ padding: inPopover ? '4px 8px 6px 0' : '5px 8px 5px 10px', textAlign: 'left', fontWeight: 500 }}>
                计费项
              </th>
              <th style={{ padding: inPopover ? '4px 8px 6px' : '5px 8px', textAlign: 'right', fontWeight: 500 }}>
                源站成本
              </th>
              <th style={{ padding: inPopover ? '4px 8px 6px' : '5px 8px', textAlign: 'right', fontWeight: 500 }}>
                本站最新限价
              </th>
              <th style={{ padding: inPopover ? '4px 0 6px 8px' : '5px 10px 5px 8px', textAlign: 'right', fontWeight: 500 }}>
                本站销售价
              </th>
            </tr>
          </thead>
          <tbody>
            {entries.map((entry, idx) => {
              const scaledRawPrice = entry.rawPrice * fxRate;
              const localBasePrice =
                singleBillingInflation > 0 ? scaledRawPrice / singleBillingInflation : scaledRawPrice;
              const hasSpecialRemoteDisc =
                Math.abs(entry.effectiveDiscount - baseCurrentRate) > 1e-6;
              const entryCostVal = hasSpecialRemoteDisc
                ? scaledRawPrice * entry.effectiveDiscount
                : localBasePrice * singleCost;
              const entryFloorVal = localBasePrice * singleEffectiveFloor;
              const entryRetailVal = localBasePrice * effectiveGlobalDiscount;
              const isLast = idx === entries.length - 1;
              return (
                <tr
                  key={`${entry.label}-${idx}`}
                  style={{
                    borderBottom: isLast ? 'none' : `1px solid ${ui.border}`,
                  }}
                >
                  <td
                    style={{
                      padding: inPopover ? '5px 8px 5px 0' : '5px 8px 5px 10px',
                      color: ui.textSecondary,
                      maxWidth: 140,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                    title={`${entry.label} (${entry.unit})`}
                  >
                    <span>{entry.label}</span>
                    <span style={{ color: ui.textMuted, fontSize: 10.5, marginLeft: 3 }}>
                      {entry.unit}
                    </span>
                  </td>
                  <td
                    style={{
                      padding: inPopover ? '5px 8px' : '5px 8px',
                      textAlign: 'right',
                      color: ui.textSecondary,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {formatRate(entryCostVal, siteSymbol)}
                  </td>
                  <td
                    style={{
                      padding: inPopover ? '5px 8px' : '5px 8px',
                      textAlign: 'right',
                      fontWeight: 500,
                      color: singleInverted ? ui.errText : ui.text,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {formatRate(entryFloorVal, siteSymbol)}
                  </td>
                  <td
                    style={{
                      padding: inPopover ? '5px 0 5px 8px' : '5px 10px 5px 8px',
                      textAlign: 'right',
                      fontWeight: 600,
                      color: showRetailBelowFloorHint ? ui.warnText : ui.text,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {formatRate(entryRetailVal, siteSymbol)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    );
  };

  const singleWhitelistBroken = Boolean(
    !isBatch &&
      singleBinding &&
      singleBinding.effective_access_mode === -1 &&
      accessScopeMode === 1 &&
      selectedUserGroupIds.length === 0,
  );

  const renderAccessScopeCard = () => {
    const showKeepOption = isBatch && (mode === 'pricing' || batchHasExistingBindings);
    const [statusLabel, statusTone]: [string, 'neutral' | 'success' | 'warning' | 'danger'] =
      accessScopeMode === 'keep'
        ? ['保持原分组不变', 'neutral']
        : accessScopeMode === 1
          ? selectedUserGroupIds.length > 0
            ? [`指定 ${selectedUserGroupIds.length} 个等级`, 'success']
            : ['待选用户等级', 'danger']
          : accessScopeMode === 2
            ? selectedUserGroupIds.length > 0
              ? [`排除 ${selectedUserGroupIds.length} 个等级`, 'warning']
              : ['待选用户等级', 'danger']
            : ['全用户等级可用', 'success'];
    const helperText =
      accessScopeMode === 1
        ? singleWhitelistBroken
          ? '原指定用户等级已删（已停路由），请重选或切换范围'
          : '仅所选用户等级可用'
        : accessScopeMode === 2
          ? '所选用户等级不可用，其余用户等级正常可用'
          : '';
    const needPickerSection =
      accessScopeMode === 1 || accessScopeMode === 2 || singleWhitelistBroken;
    const segOptions: Array<{ label: string; value: ModalAccessMode }> = showKeepOption
      ? [{ label: '不修改', value: 'keep' }, ...BINDING_ACCESS_SEGMENT_OPTIONS]
      : BINDING_ACCESS_SEGMENT_OPTIONS;

    return (
      <div
        style={{
          borderRadius: 8,
          border: `1px solid ${singleWhitelistBroken ? ui.errBorder : ui.border}`,
          background: isBatch ? ui.surfaceSubtle : ui.surface,
          overflow: 'hidden',
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            padding: '8px 12px',
            background: ui.surfaceSubtle,
            borderBottom: needPickerSection ? `1px solid ${ui.border}` : 'none',
          }}
        >
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 12.5, fontWeight: 500, color: ui.text }}>访问用户组</span>
            <span
              style={{
                ...badgeStyle(statusTone),
                fontSize: 10.5,
                padding: '0 6px',
                lineHeight: '17px',
                maxWidth: 200,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {statusLabel}
            </span>
          </div>
          <Segmented
            size="small"
            value={accessScopeMode}
            onChange={(v) => {
              const next = v as ModalAccessMode;
              setAccessScopeMode(next);
              if (next === 'keep' || next === 3) {
                setSelectedUserGroupIds([]);
              }
            }}
            options={segOptions}
          />
        </div>
        {needPickerSection ? (
          <div
            style={{
              padding: '10px 12px',
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
            }}
          >
            {accessScopeMode === 1 || accessScopeMode === 2 ? (
              <Select
                mode="multiple"
                size={isBatch ? 'small' : undefined}
                allowClear
                showSearch
                optionFilterProp="label"
                value={selectedUserGroupIds}
                onChange={(vals) => setSelectedUserGroupIds(vals)}
                placeholder={
                  accessScopeMode === 1
                    ? '选择允许使用的用户等级（可多选）'
                    : '选择要排除的用户等级（可多选）'
                }
                options={buildUserLevelSelectOptions(userLevels)}
                style={{ width: '100%' }}
              />
            ) : null}
            {helperText ? (
              <span
                style={{
                  fontSize: 11.5,
                  lineHeight: 1.45,
                  color: singleWhitelistBroken ? ui.errText : ui.textMuted,
                }}
              >
                {helperText}
              </span>
            ) : null}
          </div>
        ) : null}
      </div>
    );
  };

  const batchColumns: ColumnsType<BatchPreviewRow> = [
    {
      title: '模型',
      key: 'model',
      width: 220,
      render: (_, r) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 1 }}>
          <Text strong style={{ fontSize: 12.5, color: ui.text }}>
            {r.model.display_name || r.model.model_id}
          </Text>
          <span
            style={{
              fontSize: 11,
              color: ui.textMuted,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
            }}
          >
            {r.model.model_id}
          </span>
        </div>
      ),
    },
    {
      title: '成本',
      key: 'cost',
      width: 96,
      render: (_, r) => (
        <span style={{ fontSize: 12, color: ui.textSecondary, fontVariantNumeric: 'tabular-nums' }}>
          {r.cost}x
        </span>
      ),
    },
    {
      title: '限价(底价)',
      key: 'floor',
      width: 88,
      render: (_, r) => (
        <span
          style={{
            fontSize: 12.5,
            fontWeight: 600,
            fontVariantNumeric: 'tabular-nums',
            color: r.inverted ? ui.errText : ui.text,
          }}
        >
          {r.targetDiscount}x
        </span>
      ),
    },
    {
      title: '销售价',
      key: 'sell',
      width: 88,
      render: (_, r) => (
        <span
          style={{
            fontSize: 12.5,
            fontWeight: 600,
            fontVariantNumeric: 'tabular-nums',
            color: ui.text,
          }}
        >
          {r.targetRetailDiscount}x
        </span>
      ),
    },
    {
      title: '售价毛利',
      key: 'margin',
      width: 92,
      render: (_, r) => (
        <span
          style={badgeStyle(
            r.inverted ? 'danger' : r.retailMarginPct >= 10 ? 'success' : 'warning',
          )}
        >
          {r.retailMarginPct >= 0 ? '+' : ''}
          {r.retailMarginPct.toFixed(1)}%
        </span>
      ),
    },
    {
      title: '计费规则',
      key: 'billing',
      render: (_, r) => (
        <span style={badgeStyle(r.skipped ? 'danger' : 'neutral')}>{r.billingLabel}</span>
      ),
    },
  ];

  const handleSubmit = async () => {
    if (!source || models.length === 0) return;

    if (isCurrencyUnresolved) {
      message.warning(
        '当前跨币种源站尚未获取有效汇率，请先在「编辑上游源」中设置手动汇率或前往支付设置刷新实时汇率，防止按 1:1 错价入库',
      );
      return;
    }

    if (!isBatch && singleModel && mode === 'publish' && !singleModel.mid) {
      message.error('该上游模型缺少唯一 MID，无法建立稳定上架绑定');
      return;
    }
    if (markupMode === 'mul' && (markupValue === null || markupValue <= 0)) {
      message.warning('请填写有效的加价系数（需大于 0）');
      return;
    }
    if (markupMode === 'add' && (markupValue === null || markupValue < 0)) {
      message.warning('请填写有效的加点数（需大于等于 0）');
      return;
    }
    if (!isBatch && (siteDiscount === null || siteDiscount <= 0 || globalDiscount === null || globalDiscount <= 0)) {
      message.warning('请填写有效的结算倍率');
      return;
    }
    if (
      isBatch &&
      markupMode === 'fixed' &&
      batchManualMode === 'uniform' &&
      (siteDiscount === null || siteDiscount <= 0)
    ) {
      message.warning('请填写有效的固定结算倍率');
      return;
    }
    if (
      isBatch &&
      markupMode === 'fixed' &&
      batchManualMode === 'cost_once' &&
      (quickCalcValue === null ||
        !Number.isFinite(quickCalcValue) ||
        (quickCalcMethod === 'mul' && quickCalcValue <= 0))
    ) {
      message.warning(
        quickCalcMethod === 'mul' ? '请填写有效的快捷系数（需大于 0）' : '请填写有效的快捷加点数',
      );
      return;
    }
    const syncIntervalApplies = pricingMode === 'price_sync' || pricingMode === 'markup';
    const itemAutoSyncPayload =
      pricingMode === 'manual'
        ? !isBatch || modelAutoSync !== 'keep'
          ? { auto_sync_minutes: -1 }
          : {}
        : modelAutoSync !== 'keep'
          ? { auto_sync_minutes: modelAutoSync }
          : {};
    const prevSingleAutoSync = singleBinding
      ? normalizeModelAutoSyncMinutes(singleBinding.auto_sync_minutes)
      : -1;
    const autoSyncToastSuffix =
      syncIntervalApplies && typeof modelAutoSync === 'number'
        ? !isBatch
          ? modelAutoSync !== prevSingleAutoSync
            ? modelAutoSync === 0
              ? ' · 此模型已例外关闭自动同步'
              : modelAutoSync > 0
                ? ` · 此模型独立同步已设为${formatAutoSyncInterval(modelAutoSync)}`
                : ' · 此模型已恢复跟随源站巡检'
            : ''
          : modelAutoSync === 0
            ? ' · 已例外关闭自动同步'
            : modelAutoSync > 0
              ? ` · 独立同步已设为${formatAutoSyncInterval(modelAutoSync)}`
              : ''
        : '';
    const accessWarn =
      typeof accessScopeMode === 'number'
        ? getAccessGroupsEmptyWarning(accessScopeMode, selectedUserGroupIds)
        : null;
    if (accessWarn) {
      message.warning(accessWarn);
      return;
    }

    const accessPayload =
      accessScopeMode === 'keep'
        ? {}
        : {
            access_scope_mode: accessScopeMode,
            user_groups: accessScopeMode === 1 ? selectedUserGroupIds : [],
            exclude_user_groups: accessScopeMode === 2 ? selectedUserGroupIds : [],
          };

    setSubmitting(true);
    let publishedSaved = false;
    try {
      if (mode === 'publish') {
        const items = isBatch
          ? batchPreviewRows
              .filter((r) => !r.skipped && r.model.mid)
              .map((r) => ({
                remote_mid: r.model.mid!,
                billing_mode: 'create_from_upstream',
                site_discount: r.targetDiscount,
                site_discount_enabled: true,
                global_discount: r.targetRetailDiscount,
                global_discount_enabled: true,
                markup_mode: markupMode,
                markup_value: submitMarkupValue,
                sync_discount_schedule: syncDiscountSchedule,
                auto_raise_both_mode: submitAutoRaiseBothMode,
                ...itemAutoSyncPayload,
                ...accessPayload,
              }))
          : [
              {
                remote_mid: singleModel!.mid!,
                local_name: localName.trim() || singleModel!.display_name || singleModel!.model_id,
                local_model_id: localModelKey.trim() || singleModel!.model_id,
                ...(providerState !== 'follow_upstream' ? { provider_id: providerState } : {}),
                ...(apiProviderState !== 'follow_upstream'
                  ? { api_provider_id: apiProviderState }
                  : {}),
                ...(typeState !== 'follow_upstream' ? { type_id: typeState } : {}),
                billing_mode: 'create_from_upstream',
                site_discount: effectiveSiteDiscount,
                site_discount_enabled: true,
                global_discount: effectiveGlobalDiscount,
                global_discount_enabled: true,
                markup_mode: markupMode,
                markup_value: submitMarkupValue,
                sync_discount_schedule: syncDiscountSchedule,
                auto_raise_both_mode: submitAutoRaiseBothMode,
                ...itemAutoSyncPayload,
                ...accessPayload,
              },
            ];

        if (items.length === 0) {
          message.warning('所选模型均无可上架项（可能缺少 MID 或计费无效）');
          return;
        }

        const res = (await request.post(
          `/plugins/tkeapi_model_source/sources/${source.id}/publish`,
          { items },
        )) as {
          published?: number;
          created_local_models?: number;
          created_billing_rules?: number;
          warnings?: string[];
        };
        publishedSaved = true;

        const blockedByAutoPause = Boolean(
          !isBatch &&
            singleBinding &&
            sellingActive &&
            singleInverted &&
            source.price_guard_mode === 'auto_pause' &&
            !effectiveAutoRaiseBoth &&
            !isPriceSyncMarkupMode(markupMode),
        );
        const shouldSyncSellingStatus = Boolean(
          !isBatch &&
            singleBinding &&
            singleBinding.remote_missing !== 1 &&
            !blockedByAutoPause &&
            (sellingActive !== initialSelling ||
              (!sellingActive && singleBinding.cost_inverted === 1 && !singleInverted)),
        );
        let statusSkippedInverted = 0;
        if (shouldSyncSellingStatus) {
          const statusRes = (await request.post(
            `/plugins/tkeapi_model_source/sources/${source.id}/bindings-status`,
            {
              remote_mids: [singleModel!.mid!],
              is_active: sellingActive ? 1 : 0,
            },
          )) as { skipped_inverted?: number };
          statusSkippedInverted = statusRes?.skipped_inverted ?? 0;
        }

        if (!isBatch && singleBinding) {
          if (blockedByAutoPause || (sellingActive && statusSkippedInverted > 0)) {
            message.warning(
              '已保存配置，但因售价仍低于拿货成本且当前源开启「自动暂停」护栏，暂未恢复售卖，请调高底价后再开启',
            );
          } else {
            message.success(
              (sellingActive !== initialSelling
                ? sellingActive
                  ? '已保存并恢复上架售卖'
                  : '已保存并下架停售（保留本站名称、折扣与计费规则）'
                : '已保存模型上架配置') + autoSyncToastSuffix,
            );
          }
        } else {
          const parts = [`已成功上架 ${res.published ?? items.length} 个模型`];
          if (res.created_local_models) parts.push(`新建模型 ${res.created_local_models} 个`);
          if (res.created_billing_rules) parts.push(`新建计费规则 ${res.created_billing_rules} 条`);
          if (autoSyncToastSuffix) {
            parts.push(autoSyncToastSuffix.replace(/^\s*·\s*/, ''));
          }
          message.success(parts.join(' · '));
        }
        if (res.warnings && res.warnings.length > 0) {
          message.warning(res.warnings.slice(0, 3).join('；'), 6);
        }
      } else {
        const items = isBatch
          ? batchPreviewRows
              .filter((r) => r.model.mid && bindingsMap.has(r.model.mid))
              .map((r) => ({
                remote_mid: r.model.mid!,
                site_discount: r.targetDiscount,
                site_discount_enabled: true,
                global_discount: r.targetRetailDiscount,
                global_discount_enabled: true,
                markup_mode: markupMode,
                markup_value: submitMarkupValue,
                sync_discount_schedule: syncDiscountSchedule,
                auto_raise_both_mode: submitAutoRaiseBothMode,
                ...itemAutoSyncPayload,
                ...accessPayload,
              }))
          : [
              {
                remote_mid: singleModel!.mid!,
                site_discount: effectiveSiteDiscount,
                site_discount_enabled: true,
                global_discount: effectiveGlobalDiscount,
                global_discount_enabled: true,
                markup_mode: markupMode,
                markup_value: submitMarkupValue,
                sync_discount_schedule: syncDiscountSchedule,
                auto_raise_both_mode: submitAutoRaiseBothMode,
                ...itemAutoSyncPayload,
                ...accessPayload,
              },
            ];

        if (items.length === 0) {
          message.warning('没有可调价的已上架模型');
          return;
        }

        const res = (await request.post(
          `/plugins/tkeapi_model_source/sources/${source.id}/update-pricing`,
          { items },
        )) as { updated?: number };
        message.success(`已更新 ${res.updated ?? items.length} 个模型的售卖折扣${autoSyncToastSuffix}`);
      }

      await onSuccess();
      onClose();
    } catch {
      if (publishedSaved) {
        void onSuccess();
      }
      // request.ts 统一提示
    } finally {
      setSubmitting(false);
    }
  };

  const modalHeading =
    mode === 'publish'
      ? isBatch
        ? '批量上架模型'
        : singleBinding
          ? '编辑已上架模型'
          : '上架模型'
      : isBatch
        ? '批量调整折扣'
        : '调整售卖折扣';

  const modalSubtitle = !isBatch && singleModel ? (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 6,
        flexWrap: 'wrap',
        marginTop: 3,
        fontSize: 12,
        fontWeight: 400,
        color: ui.textMuted,
        fontVariantNumeric: 'tabular-nums',
      }}
    >
      <span
        style={{
          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
          color: ui.textSecondary,
        }}
      >
        {singleModel.model_id}
      </span>
      {singleBinding?.local_mid ? (
        <span>· MID {singleBinding.local_mid}</span>
      ) : source?.source_code && singleModel.mid ? (
        <span>· MID {`${source.source_code}-${singleModel.mid}`}</span>
      ) : singleModel.mid ? (
        <span>· MID {singleModel.mid}</span>
      ) : null}
      {singleBinding?.custom_billing_rule ? (
        <span>
          · PID {singleBinding.local_billing_rule_pid || '--'} (自定义计费)
        </span>
      ) : singleBinding?.local_billing_rule_pid ? (
        <span>· PID {singleBinding.local_billing_rule_pid}</span>
      ) : mode === 'publish' && source?.source_code && (singleModel.billing?.pid || singleModel.mid) ? (
        <span>· PID {`${source.source_code}-${singleModel.billing?.pid || singleModel.mid}`}</span>
      ) : null}
      <span>· 上游 {round4(singleModel.discounts?.effective_discount ?? 1)}x</span>
      {source && (!source.currency_same || Math.abs(fxRate - 1) > 1e-6) ? (
        <span style={isCurrencyUnresolved ? { color: ui.warnText, fontWeight: 500 } : undefined}>
          {isCurrencyUnresolved
            ? `· ${source.remote_currency || '外币'}→${source.site_currency || '本币'} 缺实时汇率`
            : source.remote_currency &&
                source.site_currency &&
                source.remote_currency !== source.site_currency
              ? `· 汇率 1 ${source.remote_currency} = ${cleanFxRate} ${source.site_currency}`
              : `· 汇率 ${cleanFxRate}`}
        </span>
      ) : null}
    </div>
  ) : (
    <div style={{ marginTop: 2, fontSize: 12, fontWeight: 400, color: ui.textMuted }}>
      已选 {models.length} 个模型
      {mode === 'publish' ? ' · 自动创建本站模型与计费规则' : ''}
    </div>
  );

  const labelStyle: React.CSSProperties = {
    fontSize: 12,
    fontWeight: 500,
    color: ui.textSecondary,
    display: 'block',
    marginBottom: 5,
  };

  const renderClassSelect = (
    label: string,
    managerType: 'provider' | 'api_provider' | 'type',
    manageLabel: string,
    state: ClassSelectState,
    setState: (next: ClassSelectState) => void,
    options: LocalClassificationOption[],
    remoteHint?: string,
  ) => {
    const trimmedRemote = (remoteHint || '').trim();
    return (
      <div style={{ minWidth: 0 }}>
        <span style={labelStyle}>{label}</span>
        <Select<number>
          allowClear
          showSearch
          optionFilterProp="label"
          style={{ width: '100%' }}
          value={state === 'follow_upstream' ? undefined : (state ?? undefined)}
          placeholder={
            state === 'follow_upstream' && trimmedRemote
              ? `同源站 (${trimmedRemote})`
              : '未分类'
          }
          options={options.map((item) => ({
            value: item.id,
            label: item.name,
          }))}
          onChange={(val) => setState(typeof val === 'number' ? val : null)}
          popupRender={(menu) => (
            <>
              {menu}
              <div
                style={{
                  borderTop: `1px solid ${ui.border}`,
                  padding: '4px 6px 2px',
                  marginTop: 4,
                }}
              >
                <Button
                  type="text"
                  size="small"
                  icon={<SettingOutlined style={{ fontSize: 11.5 }} />}
                  style={{ width: '100%', justifyContent: 'flex-start', fontSize: 12, height: 26 }}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => setManagingClassType(managerType)}
                >
                  {manageLabel}
                </Button>
              </div>
            </>
          )}
        />
      </div>
    );
  };

  return (
    <Modal
      open={open}
      title={
        <div>
          <div style={{ fontSize: 15, fontWeight: 600, color: ui.text, lineHeight: 1.35 }}>
            {modalHeading}
          </div>
          {modalSubtitle}
        </div>
      }
      onCancel={onClose}
      width={isMobile ? 'calc(100vw - 24px)' : (isBatch ? 720 : 540)}
      style={isMobile ? { top: 16 } : undefined}
      destroyOnHidden
      styles={{
        header: { marginBottom: 14 },
        footer: { marginTop: 16 },
      }}
      footer={
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <Button onClick={onClose}>取消</Button>
          <Button type="primary" loading={submitting} onClick={() => void handleSubmit()}>
            {mode === 'publish'
              ? isBatch
                ? `确认上架 (${batchPreviewRows.filter((r) => !r.skipped).length})`
                : singleBinding
                  ? '保存修改'
                  : '确认上架'
              : '保存调价'}
          </Button>
        </div>
      }
    >
      {/* 批量预览表复用 shadcn Data Table 样式 */}
      <style>{`
        .publish-shadcn-table .ant-table-container {
          border: 1px solid ${ui.border};
          border-radius: 8px;
          overflow: hidden;
        }
        .publish-shadcn-table .ant-table-thead > tr > th {
          background: ${ui.surfaceSubtle};
          color: ${ui.textMuted};
          font-size: 11.5px;
          font-weight: 500;
          padding: 7px 10px;
          border-bottom: 1px solid ${ui.border};
        }
        .publish-shadcn-table .ant-table-thead > tr > th::before {
          display: none;
        }
        .publish-shadcn-table .ant-table-tbody > tr > td {
          padding: 7px 10px;
          border-bottom: 1px solid ${ui.border};
          vertical-align: middle;
        }
        .publish-shadcn-table .ant-table-tbody > tr:last-child > td {
          border-bottom: none;
        }
      `}</style>

      <Space vertical size={12} style={{ width: '100%' }}>
        {!isBatch && singleModel ? (
          <>
            {/* 1. 基础信息（仅上架/编辑模式展示） */}
            {mode === 'publish' ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                {singleBinding ? (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 12,
                      padding: '8px 12px',
                      marginBottom: 4,
                      borderRadius: 8,
                      background: ui.surfaceSubtle,
                      border: `1px solid ${ui.border}`,
                    }}
                  >
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <span style={{ fontSize: 12.5, fontWeight: 500, color: ui.text }}>售卖状态</span>
                        <span
                          style={badgeStyle(
                            singleBinding.remote_missing === 1
                              ? 'danger'
                              : sellingActive
                                ? 'success'
                                : 'warning',
                          )}
                        >
                          {singleBinding.remote_missing === 1
                            ? '上游异常'
                            : sellingActive
                              ? '售卖中'
                              : '已下架'}
                        </span>
                      </div>
                      <span style={{ fontSize: 11.5, color: ui.textMuted }}>
                        {singleBinding.remote_missing === 1
                          ? '上游模型已下架或暂不可用，暂不可开启售卖'
                          : sellingActive
                            ? '关闭后将临时下架，保留本站名称、ID、折扣与计费规则'
                            : '当前已下架，开启后保存即可恢复上架售卖'}
                      </span>
                    </div>
                    <Switch
                      checked={sellingActive}
                      disabled={singleBinding.remote_missing === 1}
                      onChange={setSellingActive}
                    />
                  </div>
                ) : null}
                <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 10 }}>
                  <div>
                    <span style={labelStyle}>展示名称</span>
                    <Input
                      value={localName}
                      onChange={(e) => setLocalName(e.target.value)}
                      placeholder="留空同上游"
                    />
                  </div>
                  <div>
                    <span style={labelStyle}>对外模型 ID</span>
                    <Input
                      value={localModelKey}
                      onChange={(e) => setLocalModelKey(e.target.value)}
                      placeholder="留空同上游"
                    />
                  </div>
                </div>
                {(() => {
                  const trimmedKey = localModelKey.trim();
                  const renamed = Boolean(trimmedKey && trimmedKey !== singleModel.model_id);
                  return (
                    <div
                      style={{
                        fontSize: 11.5,
                        lineHeight: 1.45,
                        color: renamed ? ui.text : ui.textMuted,
                        background: renamed ? ui.surfaceSubtle : 'transparent',
                        border: renamed ? `1px solid ${ui.border}` : 'none',
                        borderRadius: 6,
                        padding: renamed ? '5px 9px' : '0 2px',
                      }}
                    >
                      {renamed ? (
                        <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '4px 6px' }}>
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                            <span style={{ color: ui.textSecondary }}>本站模型ID：</span>
                            <code style={{ fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace', fontWeight: 600, wordBreak: 'break-all' }}>{trimmedKey}</code>
                          </span>
                          <span style={{ color: ui.textMuted }}>→</span>
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                            <span style={{ color: ui.textSecondary }}>自动映射：</span>
                            <code style={{ fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace', fontWeight: 600, wordBreak: 'break-all' }}>{singleModel.model_id}</code>
                          </span>
                        </div>
                      ) : (
                        <>
                          修改后自动映射至上游{' '}
                          <code style={{ fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace' }}>{singleModel.model_id}</code>
                        </>
                      )}
                    </div>
                  );
                })()}

                {/* 站点模型品牌 / API服务商(分类) / 模型类型快捷编辑（与模型列表实时双向同步） */}
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: isMobile ? '1fr' : 'repeat(3, minmax(0, 1fr))',
                    gap: 8,
                    marginTop: 2,
                  }}
                >
                  {renderClassSelect(
                    '官方服务商 (品牌)',
                    'provider',
                    '管理官方服务商',
                    providerState,
                    setProviderState,
                    localClassifications.providers,
                    singleModel.provider,
                  )}
                  {renderClassSelect(
                    'API服务商 (分类)',
                    'api_provider',
                    '管理API服务商',
                    apiProviderState,
                    setApiProviderState,
                    localClassifications.api_providers,
                    singleModel.api_provider,
                  )}
                  {renderClassSelect(
                    '模型类型',
                    'type',
                    '管理模型类型',
                    typeState,
                    setTypeState,
                    localClassifications.types,
                    singleModel.category,
                  )}
                </div>
                {(() => {
                  const remoteClassParts = [
                    singleModel.provider,
                    singleModel.api_provider,
                    singleModel.category,
                  ]
                    .map((s) => s?.trim())
                    .filter((s): s is string => Boolean(s));
                  if (remoteClassParts.length === 0) return null;
                  return (
                    <div
                      style={{
                        fontSize: 11.5,
                        lineHeight: 1.4,
                        color: ui.textMuted,
                        padding: '0 2px',
                      }}
                    >
                      源站：{remoteClassParts.join(' · ')}（仅改本站归属）
                    </div>
                  );
                })()}
              </div>
            ) : null}

            {/* 2. 定价与调价卡片：明确模式切换 + 源站/本站最新限价/本站销售价直视对比 + 当前模式专属控件 */}
            <div
              style={{
                borderRadius: 8,
                border: `1px solid ${singleInverted ? ui.errBorder : ui.border}`,
                background: ui.surface,
                overflow: 'hidden',
              }}
            >
              {/* 顶栏：当前模式标识 + 三段式模式切换（价格同步 / 跟随加价 / 固定调价） */}
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  flexWrap: 'wrap',
                  padding: '8px 12px',
                  background: ui.surfaceSubtle,
                  borderBottom: `1px solid ${ui.border}`,
                }}
              >
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <span style={{ fontSize: 12.5, fontWeight: 600, color: ui.text }}>定价模式</span>
                  <span
                    style={{
                      ...badgeStyle(
                        (pricingMode === 'price_sync' || pricingMode === 'markup') &&
                          modelAutoSync === 0
                          ? 'warning'
                          : pricingMode === 'price_sync'
                            ? 'success'
                            : pricingMode === 'markup'
                              ? 'info'
                              : 'neutral',
                      ),
                      fontSize: 10.5,
                      padding: '0 6px',
                      lineHeight: '17px',
                    }}
                  >
                    {pricingMode === 'price_sync'
                      ? modelAutoSync === 0
                        ? '价格同步 · 已关自动同步'
                        : isSourcePriceSyncLocked
                          ? '全源价格同步 · 自动跟随'
                          : '价格同步 · 自动跟随'
                      : pricingMode === 'markup'
                        ? modelAutoSync === 0
                          ? `跟随加价 · 成本 ${syncMarkupMethod === 'add' ? `+${round4(effectiveMarkupValue)}` : `×${round4(effectiveMarkupValue)}`} · 已关自动同步`
                          : `跟随加价 · 成本 ${syncMarkupMethod === 'add' ? `+${round4(effectiveMarkupValue)}` : `×${round4(effectiveMarkupValue)}`}`
                        : isOriginalPrice
                          ? '固定调价 · 原价 1x'
                          : '固定调价 · 锁定倍率'}
                  </span>
                </div>
                {isSourcePriceSyncLocked ? (
                  <span
                    style={{
                      ...badgeStyle('neutral'),
                      fontSize: 10.5,
                      padding: '0 7px',
                      lineHeight: '18px',
                    }}
                  >
                    由上游源统一锁定
                  </span>
                ) : (
                  <Segmented
                    size="small"
                    value={pricingMode}
                    onChange={(v) => handlePricingModeChange(v as PricingMode)}
                    options={[
                      { label: '价格同步', value: 'price_sync' },
                      { label: '跟随加价', value: 'markup' },
                      { label: '固定调价', value: 'manual' },
                    ]}
                  />
                )}
              </div>

              {/* 核心区：源站价格 / 本站最新限价 / 本站销售价 直接对比 */}
              <div
                style={{
                  padding: '10px 12px',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 8,
                }}
              >
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    flexWrap: 'wrap',
                  }}
                >
                  <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                    <span style={{ fontSize: 11.5, fontWeight: 500, color: ui.textSecondary }}>
                      价格直视对比
                    </span>
                    {source && (!source.currency_same || Math.abs(fxRate - 1) > 1e-6) ? (
                      <span
                        style={{
                          fontSize: 11,
                          color: isCurrencyUnresolved ? ui.warnText : ui.textMuted,
                        }}
                      >
                        {isCurrencyUnresolved
                          ? '· 尚未获取到跨币种实时汇率，请先配置源站汇率'
                          : `· 计费单价已按汇率 ${cleanFxRate} 折算${siteSymbol ? ` (${siteSymbol})` : ''}`}
                      </span>
                    ) : null}
                  </div>
                  <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                    <span
                      style={{
                        ...badgeStyle(
                          singleInverted
                            ? 'danger'
                            : singleMarginPct !== null && singleMarginPct >= 10
                              ? 'success'
                              : 'warning',
                        ),
                        fontSize: 11,
                        padding: '0 6px',
                        lineHeight: '18px',
                      }}
                    >
                      {singleBillingMismatch
                        ? '计费规则不匹配'
                        : pricingMode === 'price_sync' &&
                            !showRetailFloorHint &&
                            singleRetailMarginPct !== null
                          ? `${singleInverted ? '底价亏损' : '底价保本 · 售价毛利'} ${singleRetailMarginPct >= 0 ? '+' : ''}${singleRetailMarginPct.toFixed(1)}%`
                          : singleMarginPct !== null
                            ? `${singleInverted ? '底价亏损' : '底价毛利'} ${singleMarginPct >= 0 ? '+' : ''}${singleMarginPct.toFixed(1)}%`
                            : '无保底'}
                    </span>
                    {canShowUnitPrices && parsedSingleBilling && parsedSingleBilling.entries.length > 2 ? (
                      <Popover
                        trigger="click"
                        title={`完整单价对比（共 ${parsedSingleBilling.entries.length} 项）`}
                        content={renderUnitPriceComparisonTable(parsedSingleBilling.entries, true)}
                      >
                        <button
                          type="button"
                          style={{
                            background: 'transparent',
                            border: 'none',
                            padding: 0,
                            cursor: 'pointer',
                            fontSize: 11,
                            color: ui.textSecondary,
                            textDecoration: 'underline',
                            textUnderlineOffset: 2,
                          }}
                        >
                          全部 {parsedSingleBilling.entries.length} 项
                        </button>
                      </Popover>
                    ) : null}
                  </div>
                </div>

                {/* 三列倍率 + 对齐单价表统一对比框 */}
                <div
                  style={{
                    borderRadius: 6,
                    border: `1px solid ${singleInverted ? ui.errBorder : ui.border}`,
                    overflow: 'hidden',
                    background: ui.surfaceSubtle,
                  }}
                >
                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns: isMobile ? '1fr' : 'repeat(3, minmax(0, 1fr))',
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    {/* 列 1：源站价格（成本） */}
                    <div
                      style={{
                        padding: '8px 10px',
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 2,
                      }}
                    >
                      <span style={{ fontSize: 11, color: ui.textMuted }}>源站价格（成本）</span>
                      <span style={{ fontSize: 16, fontWeight: 600, color: ui.text, lineHeight: 1.3 }}>
                        {singleCost}x
                      </span>
                      <span style={{ fontSize: 10.5, color: ui.textMuted }}>
                        {!syncDiscountSchedule && singleProfile?.hasDynamicSchedule
                          ? '按峰值成本保底'
                          : Math.abs(singleBillingInflation - 1) > 1e-4
                            ? `上游 ${round4(singleModel.discounts?.effective_discount ?? 1)}x 折算规则差价`
                            : singleCost < 1 - 1e-6
                              ? '源站折后拿货'
                              : singleCost > 1 + 1e-6
                                ? '源站上浮拿货'
                                : '源站原价拿货'}
                      </span>
                    </div>

                    {/* 列 2：本站最新限价（底价） */}
                    {(() => {
                      const floorDiff = round4(singleEffectiveFloor - singleCost);
                      return (
                        <div
                          style={{
                            padding: '8px 10px',
                            borderTop: isMobile ? `1px solid ${ui.border}` : 'none',
                            borderLeft: isMobile ? 'none' : `1px solid ${ui.border}`,
                            background: singleInverted ? ui.errBg : 'transparent',
                            display: 'flex',
                            flexDirection: 'column',
                            gap: 2,
                          }}
                        >
                          <span style={{ fontSize: 11, color: ui.textMuted }}>本站最新限价（底价）</span>
                          <div style={{ display: 'flex', alignItems: 'baseline', gap: 5, flexWrap: 'wrap' }}>
                            <span
                              style={{
                                fontSize: 16,
                                fontWeight: 600,
                                lineHeight: 1.3,
                                color: singleInverted ? ui.errText : ui.text,
                              }}
                            >
                              {round4(singleEffectiveFloor)}x
                            </span>
                            {!singleBillingMismatch ? (
                              <span
                                style={{
                                  fontSize: 11,
                                  fontWeight: 500,
                                  color: floorDiff < -1e-6 ? ui.errText : floorDiff > 1e-6 ? ui.okText : ui.textMuted,
                                }}
                              >
                                {floorDiff >= 0 ? `+${floorDiff}x` : `${floorDiff}x`}
                              </span>
                            ) : null}
                          </div>
                          <span
                            style={{
                              fontSize: 10.5,
                              color: singleInverted ? ui.errText : ui.textMuted,
                            }}
                          >
                            {singleInverted ? '低于源站成本' : '折上折最低保底'}
                          </span>
                        </div>
                      );
                    })()}

                    {/* 列 3：本站销售价 */}
                    {(() => {
                      const retailEqualsFloor =
                        Math.abs(effectiveGlobalDiscount - singleEffectiveFloor) <= 1e-6;
                      return (
                        <div
                          style={{
                            padding: '8px 10px',
                            borderTop: isMobile ? `1px solid ${ui.border}` : 'none',
                            borderLeft: isMobile ? 'none' : `1px solid ${ui.border}`,
                            background: showRetailBelowFloorHint ? ui.warnBg : 'transparent',
                            display: 'flex',
                            flexDirection: 'column',
                            gap: 2,
                          }}
                        >
                          <span style={{ fontSize: 11, color: ui.textMuted }}>本站销售价</span>
                          <div style={{ display: 'flex', alignItems: 'baseline', gap: 5, flexWrap: 'wrap' }}>
                            <span
                              style={{
                                fontSize: 16,
                                fontWeight: 600,
                                lineHeight: 1.3,
                                color: showRetailBelowFloorHint ? ui.warnText : ui.text,
                              }}
                            >
                              {round4(effectiveGlobalDiscount)}x
                            </span>
                            {showRetailBelowFloorHint ? (
                              <span style={{ fontSize: 10.5, fontWeight: 500, color: ui.warnText }}>
                                实按 {round4(singleEffectiveFloor)}x
                              </span>
                            ) : !retailEqualsFloor && !showRetailFloorHint && singleRetailMarginPct !== null ? (
                              <span
                                style={{
                                  fontSize: 11,
                                  fontWeight: 500,
                                  color: singleRetailMarginPct >= 10 ? ui.okText : ui.warnText,
                                }}
                              >
                                利 {singleRetailMarginPct >= 0 ? '+' : ''}
                                {singleRetailMarginPct.toFixed(0)}%
                              </span>
                            ) : null}
                          </div>
                          <span
                            style={{
                              fontSize: 10.5,
                              color:
                                showRetailBelowFloorHint || showRetailFloorHint
                                  ? ui.warnText
                                  : ui.textMuted,
                            }}
                          >
                            {showRetailBelowFloorHint
                              ? '低于限价，按底价结算'
                              : showRetailFloorHint
                                ? '>1x 按底价保底生效'
                                : retailEqualsFloor
                                  ? '与本站最新限价一致'
                                  : '全站公开零售价'}
                          </span>
                        </div>
                      );
                    })()}
                  </div>

                  {/* 实际单价对照行（同币种 / 跨币种均已统一换算为本站币种，默认展示前 2 项如输入/输出） */}
                  {canShowUnitPrices && parsedSingleBilling ? (
                    <div
                      style={{
                        borderTop: `1px solid ${ui.border}`,
                        background: ui.surface,
                      }}
                    >
                      {renderUnitPriceComparisonTable(parsedSingleBilling.entries.slice(0, 2), false)}
                    </div>
                  ) : singleBillingMismatch || Math.abs(singleBillingInflation - 1) > 1e-4 ? (
                    <div
                      style={{
                        borderTop: `1px solid ${ui.border}`,
                        background: ui.surface,
                        padding: '6px 10px',
                        fontSize: 11,
                        color: ui.textMuted,
                      }}
                    >
                      本站已改用独立计费规则，单价明细请以模型列表为准，上方倍率已折算规则差价。
                    </div>
                  ) : null}
                </div>

                {singleInverted ? (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 5,
                      padding: '6px 9px',
                      borderRadius: 6,
                      background: ui.errBg,
                      border: `1px solid ${ui.errBorder}`,
                      fontSize: 11.5,
                      color: ui.errText,
                    }}
                  >
                    <ExclamationCircleOutlined style={{ fontSize: 12 }} />
                    <span>
                      {singleBillingMismatch
                        ? '本站计费规则与源站计费类型不匹配，无法自动折算成本，请前往模型列表恢复计费规则'
                        : '本站最新限价低于源站拿货成本，售卖将亏损，请调高限价或加价幅度'}
                    </span>
                  </div>
                ) : null}
              </div>

              {/* 模式专属配置区：三种独立策略职责分明，零混淆 */}
              {pricingMode === 'price_sync' ? (
                <>
                  <div
                    style={{
                      padding: '10px 12px',
                      borderTop: `1px solid ${ui.border}`,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 4,
                    }}
                  >
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        flexWrap: 'wrap',
                      }}
                    >
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        <span style={{ fontSize: 12, fontWeight: 500, color: ui.text }}>
                          源站公开售价与生效限价同步
                        </span>
                        <span
                          style={{
                            ...badgeStyle(modelAutoSync === 0 ? 'warning' : 'success'),
                            fontSize: 10.5,
                            padding: '0 6px',
                            lineHeight: '17px',
                          }}
                        >
                          {modelAutoSync === 0 ? '已例外关闭自动同步' : '双向自动跟随'}
                        </span>
                      </div>
                      <span
                        style={{
                          fontSize: 11.5,
                          color: ui.textSecondary,
                          fontVariantNumeric: 'tabular-nums',
                        }}
                      >
                        限价 <strong style={{ color: ui.text }}>{round4(effectiveSiteDiscount)}x</strong>
                        {' · '}售价{' '}
                        <strong style={{ color: ui.text }}>{round4(effectiveGlobalDiscount)}x</strong>
                      </span>
                    </div>
                    <span style={{ fontSize: 11, lineHeight: 1.45, color: ui.textMuted }}>
                      {modelAutoSync === 0
                        ? `已关闭此模型自动同步，后台巡检与全源同步均不自动调价；仅手动刷新单模型或在此保存时同步源站公开售价（无全站折扣按 ${originalPriceRate}x 刊例原价）与生效拿货价`
                        : `本站销售价同步源站公开售价（无全站折扣按 ${originalPriceRate}x 刊例原价），本站限价同步你的源站生效拿货价保底防亏`}
                    </span>
                  </div>
                  {renderSyncIntervalRow(false)}
                </>
              ) : pricingMode === 'markup' ? (
                <>
                  <div
                    style={{
                      padding: '10px 12px',
                      borderTop: `1px solid ${ui.border}`,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 6,
                    }}
                  >
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        flexWrap: 'wrap',
                      }}
                    >
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                        <span style={{ fontSize: 12, fontWeight: 500, color: ui.text }}>跟随公式</span>
                        <Segmented
                          size="small"
                          value={syncMarkupMethod}
                          onChange={(v) => handleSyncMethodChange(v as SyncMarkupMethod)}
                          options={[
                            { label: '加点 (+)', value: 'add' },
                            { label: '系数 (×)', value: 'mul' },
                          ]}
                        />
                        <InputNumber
                          size="small"
                          min={syncMarkupMethod === 'mul' ? 0.01 : 0}
                          max={100}
                          step={0.1}
                          precision={4}
                          prefix={
                            <span style={{ color: ui.textMuted, fontSize: 12 }}>
                              {syncMarkupMethod === 'add' ? '+' : '×'}
                            </span>
                          }
                          value={markupValue}
                          onChange={(v) => handleMarkupValueChange(typeof v === 'number' ? v : null)}
                          style={{ width: 98 }}
                        />
                      </div>
                      <span
                        style={{
                          fontSize: 11.5,
                          color: ui.textSecondary,
                          fontVariantNumeric: 'tabular-nums',
                        }}
                      >
                        源站成本 {singleCost}x {syncMarkupMethod === 'add' ? '+' : '×'}{' '}
                        {round4(effectiveMarkupValue)} ={' '}
                        <strong style={{ color: ui.text }}>{singleFormulaTarget}x</strong>
                      </span>
                    </div>
                    {singleFormulaDrifted && singleFormulaTarget !== null ? (
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          flexWrap: 'wrap',
                          fontSize: 11,
                          color: ui.warnText,
                        }}
                      >
                        <span>
                          已存倍率与公式（{singleFormulaTarget}x）不一致
                        </span>
                        <Button
                          type="link"
                          size="small"
                          style={{ padding: 0, height: 'auto', fontSize: 11 }}
                          onClick={() => {
                            setSiteDiscount(singleFormulaTarget);
                            setGlobalDiscount(singleFormulaTarget);
                          }}
                        >
                          应用 {singleFormulaTarget}x
                        </Button>
                      </div>
                    ) : (
                      <span style={{ fontSize: 11, lineHeight: 1.45, color: ui.textMuted }}>
                        {modelAutoSync === 0
                          ? '已关闭此模型自动同步：仅手动刷新单模型或在此保存时按公式重算本站限价与售价，后台巡检与全源同步均不自动调价'
                          : '动态规则：每次同步以「源站成本」为基准自动重算本站限价与售价；仅需一次性快捷加价并锁定固定倍率，请切「固定调价」'}
                      </span>
                    )}
                  </div>

                  {/* 变动跟随方式（跟随加价模式专属：涨跌双向跟随 / 仅跟随降价） */}
                  {renderAutoRaiseBothRow(false)}

                  {/* 定时同步频率展示与修改 */}
                  {renderSyncIntervalRow(false)}
                </>
              ) : (
                <div
                  style={{
                    padding: '10px 12px',
                    borderTop: `1px solid ${ui.border}`,
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 10,
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      flexWrap: 'wrap',
                    }}
                  >
                    <span style={{ fontSize: 11.5, color: ui.textMuted }}>
                      固定倍率策略：保存后锁定下方倍率，不随源站调价自动浮动
                    </span>
                    <span style={{ fontSize: 11, color: ui.textMuted }}>
                      倒挂护栏：{sourceGuardLabel}
                    </span>
                  </div>

                  {/* 一次性快捷算价工具条（仅用于填入下方固定倍率，不建立自动跟随规则） */}
                  <div
                    style={{
                      padding: '8px 10px',
                      borderRadius: 6,
                      background: ui.surfaceSubtle,
                      border: `1px solid ${ui.border}`,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 7,
                    }}
                  >
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 6,
                        flexWrap: 'wrap',
                      }}
                    >
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        <span style={{ fontSize: 11.5, fontWeight: 500, color: ui.text }}>
                          快捷算价
                        </span>
                        <span
                          style={{
                            ...badgeStyle('neutral'),
                            fontSize: 10,
                            padding: '0 5px',
                            lineHeight: '16px',
                          }}
                        >
                          仅本次填入固定倍率 · 不自动跟随
                        </span>
                      </div>
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                        {(
                          [
                            { label: `原价 ${originalPriceRate}x`, rate: originalPriceRate },
                            ...(Math.abs(singleCost - originalPriceRate) > 1e-6
                              ? [{ label: `成本 ${singleCost}x`, rate: singleCost }]
                              : []),
                            { label: '原价 +0.1', rate: round4(originalPriceRate + 0.1) },
                            { label: '成本 +0.1', rate: round4(singleCost + 0.1) },
                          ] as Array<{ label: string; rate: number }>
                        ).map((preset) => (
                          <button
                            key={preset.label}
                            type="button"
                            onClick={() => handleApplyFixedRate(preset.rate)}
                            style={{
                              border: `1px solid ${ui.border}`,
                              borderRadius: 4,
                              padding: '1px 6px',
                              fontSize: 11,
                              lineHeight: '17px',
                              background: ui.surface,
                              color: ui.textSecondary,
                              cursor: 'pointer',
                              fontVariantNumeric: 'tabular-nums',
                            }}
                          >
                            {preset.label}
                          </button>
                        ))}
                      </div>
                    </div>

                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 6,
                        flexWrap: 'wrap',
                      }}
                    >
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                        <Segmented
                          size="small"
                          value={quickCalcBase}
                          onChange={(v) => setQuickCalcBase(v as QuickCalcBase)}
                          options={[
                            { label: `原价 ${originalPriceRate}x`, value: 'original' },
                            { label: `成本 ${singleCost}x`, value: 'cost' },
                          ]}
                        />
                        <Segmented
                          size="small"
                          value={quickCalcMethod}
                          onChange={(v) => {
                            const next = v as SyncMarkupMethod;
                            setQuickCalcMethod(next);
                            setQuickCalcValue(next === 'mul' ? 1.15 : 0.1);
                          }}
                          options={[
                            { label: '+', value: 'add' },
                            { label: '×', value: 'mul' },
                          ]}
                        />
                        <InputNumber
                          size="small"
                          min={quickCalcMethod === 'mul' ? 0.01 : -0.99}
                          max={100}
                          step={0.1}
                          precision={4}
                          value={quickCalcValue}
                          onChange={(v) => setQuickCalcValue(typeof v === 'number' ? v : null)}
                          style={{ width: 84 }}
                        />
                      </div>
                      <Button
                        size="small"
                        onClick={() => handleApplyFixedRate(singleQuickCalcTarget)}
                        style={{ fontSize: 11.5, fontVariantNumeric: 'tabular-nums' }}
                      >
                        填入 {singleQuickCalcTarget}x
                      </Button>
                    </div>
                  </div>

                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr',
                      gap: 12,
                    }}
                  >
                    <div>
                      <span
                        style={{
                          fontSize: 12,
                          fontWeight: 500,
                          color: ui.text,
                          display: 'block',
                          marginBottom: 5,
                        }}
                      >
                        本站最新限价倍率（底价）
                      </span>
                      <InputNumber
                        min={0.0001}
                        max={1000}
                        step={0.1}
                        precision={4}
                        value={siteDiscount}
                        onChange={(v) => setSiteDiscount(typeof v === 'number' ? v : null)}
                        suffix={<span style={{ color: ui.textMuted, fontSize: 12 }}>倍</span>}
                        style={{ width: '100%' }}
                      />
                      <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginTop: 4 }}>
                        折上折保底线，防亏本
                      </span>
                    </div>

                    <div>
                      <span
                        style={{
                          fontSize: 12,
                          fontWeight: 500,
                          color: ui.text,
                          display: 'block',
                          marginBottom: 5,
                        }}
                      >
                        本站销售价倍率（公开售价）
                      </span>
                      <InputNumber
                        min={0.0001}
                        max={1000}
                        step={0.1}
                        precision={4}
                        value={globalDiscount}
                        onChange={(v) => setGlobalDiscount(typeof v === 'number' ? v : null)}
                        suffix={<span style={{ color: ui.textMuted, fontSize: 12 }}>倍</span>}
                        style={{ width: '100%' }}
                      />
                      <span
                        style={{
                          fontSize: 11,
                          color:
                            showRetailBelowFloorHint || showRetailFloorHint
                              ? ui.warnText
                              : ui.textMuted,
                          display: 'block',
                          marginTop: 4,
                        }}
                      >
                        {showRetailBelowFloorHint
                          ? `低于限价，实际按底价 ${round4(effectiveSiteDiscount)}x 结算`
                          : showRetailFloorHint
                            ? '倍率 > 1x 时实际按底价保底生效'
                            : '全站公开零售倍率'}
                      </span>
                    </div>
                  </div>
                </div>
              )}

              {/* 上游分时段与限时折扣同步开关与预览（仅上游存在活动折扣时展示） */}
              {singleProfile?.hasDynamicSchedule ? (
                <div
                  style={{
                    padding: '9px 12px',
                    borderTop: `1px solid ${ui.border}`,
                    background: ui.surface,
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 6,
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                      flexWrap: 'wrap',
                      fontSize: 12,
                    }}
                  >
                    <span style={{ color: ui.textSecondary }}>
                      同步上游{singleProfile.scheduleKind === 'limited' ? '限时' : '时段'}折扣
                      {!syncDiscountSchedule
                        ? `（已按峰值 ${round4(singleProfile.peakRate * singleBillingInflation)}x 保底）`
                        : ''}
                    </span>
                    <Switch
                      size="small"
                      checked={syncDiscountSchedule}
                      disabled={isSourcePriceSyncLocked}
                      onChange={handleToggleSyncSchedule}
                    />
                  </div>
                  {syncDiscountSchedule ? (
                    <div
                      style={{
                        borderRadius: 6,
                        padding: '6px 9px',
                        background: ui.surfaceSubtle,
                        border: `1px solid ${ui.border}`,
                        fontSize: 11.5,
                        color: ui.textSecondary,
                        display: 'flex',
                        flexDirection: 'column',
                        gap: 3,
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      <span style={{ fontWeight: 500, color: ui.text }}>
                        {singleProfile.scheduleKind === 'limited'
                          ? `限时折扣预览${singleProfile.endAt ? `（至 ${singleProfile.endAt}）` : ''}`
                          : `时段折扣预览（共 ${singleProfile.slots.length} 档${singleProfile.endAt ? ` · 至 ${singleProfile.endAt}` : ''}）`}
                      </span>
                      {singleProfile.scheduleKind === 'slots'
                        ? (
                          <>
                            {singleProfile.slots.slice(0, 4).map((slot, idx) => {
                              const sCost = round4(
                                slot.global_discount * singleBillingInflation,
                              );
                              const sPub = round4(
                                Math.max(
                                  sCost,
                                  (slot.public_discount ?? singleProfile.regularPublicRate) *
                                    singleBillingInflation,
                                ),
                              );
                              const sSell =
                                markupMode === 'sync'
                                  ? sPub
                                  : calcSyncedSlotSell(
                                      sCost,
                                      singleCost,
                                      effectiveSiteDiscount,
                                      markupMode,
                                      effectiveMarkupValue,
                                    );
                              return (
                                <span key={idx} style={{ color: ui.textMuted }}>
                                  {slot.all_day ? '全天' : `${slot.start}~${slot.end}`} · 拿货 {sCost}x →{' '}
                                  {markupMode === 'sync' && Math.abs(sSell - sCost) > 1e-6 ? (
                                    <>
                                      限价 <strong style={{ color: ui.text }}>{sCost}x</strong> / 售价{' '}
                                      <strong style={{ color: ui.text }}>{sSell}x</strong>
                                    </>
                                  ) : (
                                    <>
                                      本站 <strong style={{ color: ui.text }}>{sSell}x</strong>
                                    </>
                                  )}
                                </span>
                              );
                            })}
                            {singleProfile.slots.length > 4 ? (
                              <span style={{ color: ui.textMuted }}>
                                其余 +{singleProfile.slots.length - 4} 档将同步生效
                              </span>
                            ) : null}
                          </>
                        )
                        : singleProfile.limitedResolutions.length > 0
                          ? singleProfile.limitedResolutions.map((item) => {
                              const sCost = round4(item.rate * singleBillingInflation);
                              const sPub = round4(
                                Math.max(sCost, item.publicRate * singleBillingInflation),
                              );
                              const sSell =
                                markupMode === 'sync'
                                  ? sPub
                                  : calcSyncedSlotSell(
                                      sCost,
                                      singleCost,
                                      effectiveSiteDiscount,
                                      markupMode,
                                      effectiveMarkupValue,
                                    );
                              return (
                                <span key={item.resolution} style={{ color: ui.textMuted }}>
                                  {item.resolution.toUpperCase()} · 拿货 {sCost}x →{' '}
                                  {markupMode === 'sync' && Math.abs(sSell - sCost) > 1e-6 ? (
                                    <>
                                      限价 <strong style={{ color: ui.text }}>{sCost}x</strong> / 售价{' '}
                                      <strong style={{ color: ui.text }}>{sSell}x</strong>
                                    </>
                                  ) : (
                                    <>
                                      本站 <strong style={{ color: ui.text }}>{sSell}x</strong>
                                    </>
                                  )}
                                </span>
                              );
                            })
                          : singleProfile.limitedDiscount !== null
                            ? (() => {
                                const sCost = round4(
                                  singleProfile.limitedDiscount * singleBillingInflation,
                                );
                                const sPub = round4(
                                  Math.max(
                                    sCost,
                                    (singleProfile.limitedPublicDiscount ??
                                      singleProfile.currentPublicRate) *
                                      singleBillingInflation,
                                  ),
                                );
                                const sSell =
                                  markupMode === 'sync'
                                    ? sPub
                                    : calcSyncedSlotSell(
                                        sCost,
                                        singleCost,
                                        effectiveSiteDiscount,
                                        markupMode,
                                        effectiveMarkupValue,
                                      );
                                return (
                                  <span style={{ color: ui.textMuted }}>
                                    限时档 · 拿货 {sCost}x →{' '}
                                    {markupMode === 'sync' && Math.abs(sSell - sCost) > 1e-6 ? (
                                      <>
                                        限价 <strong style={{ color: ui.text }}>{sCost}x</strong> / 售价{' '}
                                        <strong style={{ color: ui.text }}>{sSell}x</strong>
                                      </>
                                    ) : (
                                      <>
                                        本站 <strong style={{ color: ui.text }}>{sSell}x</strong>
                                      </>
                                    )}
                                  </span>
                                );
                              })()
                            : null}
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>

            {/* 3. 访问用户组独立区域（支持跟随源 / 全员可用 / 仅允许 / 排除，自动按权限签名分桶托管渠道分组） */}
            {renderAccessScopeCard()}

            {/* 4. 已上架模型提示：转发与计费规则统一在模型列表中维护 */}
            {singleBinding ? (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 8,
                  padding: '7px 12px',
                  borderRadius: 8,
                  background: ui.surfaceSubtle,
                  border: `1px solid ${ui.border}`,
                  fontSize: 12,
                  color: ui.textMuted,
                }}
              >
                <span>计费与转发请在模型列表修改</span>
                <Button
                  type="link"
                  size="small"
                  icon={<ExportOutlined />}
                  style={{ padding: 0, height: 20, fontSize: 12 }}
                  onClick={() => {
                    onClose();
                    navigate(modelEditPath(adminPath, singleBinding.local_model_id));
                  }}
                >
                  前往修改
                </Button>
              </div>
            ) : null}
          </>
        ) : (
          /* Batch Mode */
          <Space vertical size={10} style={{ width: '100%' }}>
            <div
              style={{
                borderRadius: 8,
                border: `1px solid ${ui.border}`,
                background: ui.surfaceSubtle,
                padding: '10px 12px',
                display: 'flex',
                flexDirection: 'column',
                gap: 10,
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 10,
                  flexWrap: 'wrap',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <span style={{ fontSize: 12.5, fontWeight: 500, color: ui.text }}>批量定价</span>
                  {isSourcePriceSyncLocked ? (
                    <>
                      <span
                        style={{
                          ...badgeStyle('success'),
                          fontSize: 10.5,
                          padding: '0 6px',
                          lineHeight: '17px',
                        }}
                      >
                        全源统一价格同步
                      </span>
                      <span style={{ fontSize: 11.5, color: ui.textMuted }}>
                        售价同步源站公开价 · 限价同步源站生效拿货价（含活动折扣同步）
                      </span>
                    </>
                  ) : (
                    <>
                      <Segmented
                        size="small"
                        value={pricingMode}
                        onChange={(v) => handlePricingModeChange(v as PricingMode)}
                        options={[
                          { label: '价格同步', value: 'price_sync' },
                          { label: '跟随加价', value: 'markup' },
                          { label: '固定调价', value: 'manual' },
                        ]}
                      />
                      {pricingMode === 'price_sync' ? (
                        <span style={{ fontSize: 11.5, color: ui.textMuted }}>
                          售价同步源站公开价 · 限价同步源站生效拿货价
                        </span>
                      ) : pricingMode === 'markup' ? (
                        <>
                          <Segmented
                            size="small"
                            value={syncMarkupMethod}
                            onChange={(v) => handleSyncMethodChange(v as SyncMarkupMethod)}
                            options={[
                              { label: '加点 (+)', value: 'add' },
                              { label: '系数 (×)', value: 'mul' },
                            ]}
                          />
                          <InputNumber
                            size="small"
                            min={syncMarkupMethod === 'mul' ? 0.01 : 0}
                            max={100}
                            step={0.1}
                            precision={4}
                            prefix={
                              <span style={{ color: ui.textMuted, fontSize: 11.5 }}>
                                {syncMarkupMethod === 'add' ? '+' : '×'}
                              </span>
                            }
                            value={markupValue}
                            onChange={(v) => setMarkupValue(typeof v === 'number' ? v : null)}
                            style={{ width: 98 }}
                          />
                        </>
                      ) : (
                        <>
                          <Segmented
                            size="small"
                            value={batchManualMode}
                            onChange={(v) => setBatchManualMode(v as BatchManualMode)}
                            options={[
                              { label: '统一固定倍率', value: 'uniform' },
                              { label: '按当前成本快捷加价', value: 'cost_once' },
                            ]}
                          />
                          {batchManualMode === 'uniform' ? (
                            <>
                              <InputNumber
                                size="small"
                                min={0.0001}
                                max={1000}
                                step={0.1}
                                precision={4}
                                value={siteDiscount}
                                onChange={(v) => {
                                  const next = typeof v === 'number' ? v : null;
                                  setSiteDiscount(next);
                                  setGlobalDiscount(next);
                                }}
                                suffix={<span style={{ color: ui.textMuted, fontSize: 11.5 }}>倍</span>}
                                style={{ width: 96 }}
                              />
                              <button
                                type="button"
                                onClick={handleApplyOriginalPrice}
                                style={{
                                  border: `1px solid ${ui.border}`,
                                  borderRadius: 4,
                                  padding: '1px 6px',
                                  fontSize: 11,
                                  lineHeight: '18px',
                                  background: ui.surface,
                                  color: ui.textSecondary,
                                  cursor: 'pointer',
                                }}
                              >
                                原价 {originalPriceRate}x
                              </button>
                              <button
                                type="button"
                                onClick={() => handleApplyFixedRate(round4(originalPriceRate + 0.1))}
                                style={{
                                  border: `1px solid ${ui.border}`,
                                  borderRadius: 4,
                                  padding: '1px 6px',
                                  fontSize: 11,
                                  lineHeight: '18px',
                                  background: ui.surface,
                                  color: ui.textSecondary,
                                  cursor: 'pointer',
                                }}
                              >
                                原价 +0.1
                              </button>
                            </>
                          ) : (
                            <>
                              <Segmented
                                size="small"
                                value={quickCalcMethod}
                                onChange={(v) => {
                                  const next = v as SyncMarkupMethod;
                                  setQuickCalcMethod(next);
                                  setQuickCalcValue(next === 'mul' ? 1.15 : 0.1);
                                }}
                                options={[
                                  { label: '加点 (+)', value: 'add' },
                                  { label: '系数 (×)', value: 'mul' },
                                ]}
                              />
                              <InputNumber
                                size="small"
                                min={quickCalcMethod === 'mul' ? 0.01 : -0.99}
                                max={100}
                                step={0.1}
                                precision={4}
                                prefix={
                                  <span style={{ color: ui.textMuted, fontSize: 11.5 }}>
                                    {quickCalcMethod === 'add' ? '+' : '×'}
                                  </span>
                                }
                                value={quickCalcValue}
                                onChange={(v) => setQuickCalcValue(typeof v === 'number' ? v : null)}
                                style={{ width: 96 }}
                              />
                            </>
                          )}
                        </>
                      )}
                    </>
                  )}
                </div>

                {isSourcePriceSyncLocked ? (
                  <span
                    style={{
                      ...badgeStyle('neutral'),
                      fontSize: 10.5,
                      padding: '0 7px',
                      lineHeight: '18px',
                    }}
                  >
                    由上游源统一锁定
                  </span>
                ) : (
                  <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 11.5, color: ui.textMuted }}>
                    <span>同步活动折扣</span>
                    <Switch
                      size="small"
                      checked={syncDiscountSchedule}
                      onChange={handleToggleSyncSchedule}
                    />
                  </div>
                )}
              </div>
              {pricingMode === 'manual' ? (
                <span style={{ fontSize: 11, color: ui.textMuted }}>
                  {batchManualMode === 'cost_once'
                    ? '固定倍率策略：仅本次按各模型当前源站成本快捷算出固定倍率保存，后续锁定不变、不随源站变动'
                    : '固定倍率策略：保存后锁定统一倍率，不随源站变动自动浮动'}
                </span>
              ) : null}
              {pricingMode === 'markup' ? renderAutoRaiseBothRow(true) : null}
              {pricingMode === 'price_sync' || pricingMode === 'markup'
                ? renderSyncIntervalRow(true)
                : null}
            </div>

            {/* 批量访问用户组独立区域（支持保持原设置 / 跟随源 / 全员可用 / 仅允许 / 排除） */}
            {renderAccessScopeCard()}

            <Table<BatchPreviewRow>
              className="publish-shadcn-table"
              rowKey="key"
              size="small"
              columns={batchColumns}
              dataSource={batchPreviewRows}
              pagination={false}
              scroll={{ y: 280, x: 'max-content' }}
            />
          </Space>
        )}
      </Space>

      {managingClassType ? (
        <ClassificationManager
          type={managingClassType}
          visible={Boolean(managingClassType)}
          onClose={() => setManagingClassType(null)}
          onUpdate={() => onClassificationsChanged()}
        />
      ) : null}
    </Modal>
  );
};

export default PublishModelModal;
