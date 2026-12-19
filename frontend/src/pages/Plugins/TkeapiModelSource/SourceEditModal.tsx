/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import dayjs from 'dayjs';
import {
  Alert,
  App,
  Button,
  Checkbox,
  DatePicker,
  Form,
  Grid,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Segmented,
  Select,
  Space,
  Spin,
  Switch,
  Tag,
  Tooltip,
  Typography,
} from 'antd';
import {
  CheckCircleOutlined,
  ClearOutlined,
  CloseCircleOutlined,
  CloudSyncOutlined,
  CopyOutlined,
  DeleteOutlined,
  EditOutlined,
  EyeInvisibleOutlined,
  EyeOutlined,
  GlobalOutlined,
  KeyOutlined,
  PlusOutlined,
  ReloadOutlined,
  SwapOutlined,
  SyncOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../utils/request';
import { copyWithFeedback } from '../../../utils/clipboard';
import { resolveCurrencySymbol } from '../../../utils/currency';
import MaskedSecretInput from '../../../components/MaskedSecretInput';
import { usePlainTokenAction } from '../../../components/usePlainTokenAction';
import { formatApiDateTime } from '../../../utils/timedisplay';
import {
  buildAutoSyncIntervalOptions,
  extractApiError,
  formatDiscount,
  formatMoney,
  hasPositiveCreditLimit,
  isRemoteLlmTokenUsable,
  looksLikeApiRequestToken,
  MIRROR_SYNC_INTERVAL_OPTIONS,
  PRICE_GUARD_LABELS,
  WRONG_ACCOUNT_KEY_TYPE_MSG,
  type ActiveMirrorInfo,
  type MirrorJobView,
  type MirrorPreviewResponse,
  type RemoteLlmTokenDetail,
  type RemoteLlmTokenDraft,
  type ShadcnUiTokens,
  type SourceFormValues,
  type TestConnectionResult,
  type TkeapiModelSource,
} from './shared';

const { Text } = Typography;

function normalizeOriginForCompare(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return '';
  try {
    return new URL(trimmed).origin.toLowerCase();
  } catch {
    return trimmed.replace(/\/+$/, '').toLowerCase();
  }
}

const EMPTY_TOKEN_DRAFT: RemoteLlmTokenDraft = {
  name: '',
  is_active: true,
  quota_limit: null,
  daily_quota_limit: null,
  weekly_quota_limit: null,
  monthly_quota_limit: null,
  usage_limit: null,
  rpm_limit: null,
  rps_limit: null,
  expires_at: '',
  allowed_ips: '',
};

interface SourceEditModalProps {
  open: boolean;
  editingSource: TkeapiModelSource | null;
  activeMirror: ActiveMirrorInfo | null;
  siteCurrencyCode: string;
  siteCurrencySymbol: string;
  isLight: boolean;
  ui: ShadcnUiTokens;
  onClose: () => void;
  onSaved: (targetId: number | null, mirrorJob?: MirrorJobView | null) => Promise<void> | void;
  onSourcePatched: (patch: (src: TkeapiModelSource) => TkeapiModelSource) => void;
}

const SourceEditModal: React.FC<SourceEditModalProps> = ({
  open,
  editingSource: editingSourceProp,
  activeMirror,
  siteCurrencyCode,
  siteCurrencySymbol,
  isLight,
  ui,
  onClose,
  onSaved,
  onSourcePatched,
}) => {
  const { message } = App.useApp();
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs);
  const [editingSource, setEditingSource] = useState<TkeapiModelSource | null>(editingSourceProp);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [revealedLlmKey, setRevealedLlmKey] = useState<string | null>(null);
  const [showMultiDomain, setShowMultiDomain] = useState(false);
  const { requestSettingSecret, totpModal } = usePlainTokenAction();
  const [backupUrls, setBackupUrls] = useState<string[]>([]);
  const [testResult, setTestResult] = useState<TestConnectionResult | null>(null);
  const [testError, setTestError] = useState('');
  const [llmTokenDetail, setLlmTokenDetail] = useState<RemoteLlmTokenDetail | null>(null);
  const [llmTokenLoading, setLlmTokenLoading] = useState(false);
  const [llmTokenError, setLlmTokenError] = useState('');
  const [llmTokenEditing, setLlmTokenEditing] = useState(false);
  const [llmTokenSaving, setLlmTokenSaving] = useState(false);
  const [llmTokenResetting, setLlmTokenResetting] = useState(false);
  const [llmTokenKeyResetting, setLlmTokenKeyResetting] = useState(false);
  const [llmTokenDraft, setLlmTokenDraft] = useState<RemoteLlmTokenDraft>(EMPTY_TOKEN_DRAFT);
  const [mirrorEnabled, setMirrorEnabled] = useState(false);
  const [mirrorPricingMode, setMirrorPricingMode] = useState<'sync' | 'add' | 'mul'>('sync');
  const [mirrorMarkupValue, setMirrorMarkupValue] = useState<number>(0.1);
  const [mirrorSyncMetadata, setMirrorSyncMetadata] = useState<boolean>(true);
  const [mirrorIntervalMinutes, setMirrorIntervalMinutes] = useState<number>(30);
  const [mirrorDisableManualChannels, setMirrorDisableManualChannels] = useState<boolean>(true);
  const [mirrorDisableMode, setMirrorDisableMode] = useState<'keep' | 'restore'>('keep');
  const [mirrorDisableUnlistModels, setMirrorDisableUnlistModels] = useState<boolean>(true);
  const [mirrorPreview, setMirrorPreview] = useState<MirrorPreviewResponse | null>(null);
  const [mirrorPreviewLoading, setMirrorPreviewLoading] = useState(false);
  const [form] = Form.useForm<SourceFormValues>();
  const currencyRateMode = Form.useWatch('currency_rate_mode', form) || 'auto';
  const watchedBaseUrl = Form.useWatch('base_url', form);
  const watchedAccountKey = Form.useWatch('account_api_key', form);
  const watchedPriceGuardMode =
    Form.useWatch('price_guard_mode', form) || (editingSource ? 'warn' : 'auto_raise_both');
  const watchedAutoPriceSync = Boolean(Form.useWatch('auto_price_sync', form));
  const patrolRequired = watchedAutoPriceSync || watchedPriceGuardMode !== 'warn';
  const tokenReqSeqRef = useRef(0);
  const mirrorPreviewReqSeqRef = useRef(0);
  const activeMirrorRef = useRef(activeMirror);
  activeMirrorRef.current = activeMirror;

  const domainPoolChanged = useMemo(() => {
    if (!editingSource || !editingSource.has_key) return false;
    const known = new Set(
      [editingSource.base_url, ...(editingSource.backup_base_urls || [])]
        .map(normalizeOriginForCompare)
        .filter(Boolean),
    );
    const currentOrigins = [String(watchedBaseUrl || ''), ...backupUrls]
      .map(normalizeOriginForCompare)
      .filter(Boolean);
    return currentOrigins.some((o) => !known.has(o));
  }, [editingSource, watchedBaseUrl, backupUrls]);

  useEffect(() => {
    if (!revealedLlmKey) return;
    const t = window.setTimeout(() => setRevealedLlmKey(null), 60_000);
    return () => window.clearTimeout(t);
  }, [revealedLlmKey]);

  const applyLlmTokenDetailToLocalState = useCallback(
    (sourceId: number, detail: RemoteLlmTokenDetail) => {
      setLlmTokenDetail(detail);
      const verified = isRemoteLlmTokenUsable(detail) ? 1 : 0;
      const patch = (src: TkeapiModelSource): TkeapiModelSource =>
        src.id === sourceId
          ? {
              ...src,
              has_llm_key: Boolean(detail.key_masked || src.has_llm_key),
              llm_token_id: detail.id || src.llm_token_id,
              llm_token_kid: detail.kid || src.llm_token_kid,
              llm_key_masked: detail.key_masked || src.llm_key_masked,
              llm_key_verified: verified,
              llm_token_name: detail.name,
              llm_token_allowed_models: detail.allowed_models,
              llm_token_expires_at: detail.expires_at ?? null,
            }
          : src;
      setEditingSource((prev) => (prev ? patch(prev) : prev));
      onSourcePatched(patch);
    },
    [onSourcePatched],
  );

  const loadLlmTokenDetail = useCallback(
    async (sourceId: number, silent = false) => {
      const seq = ++tokenReqSeqRef.current;
      setLlmTokenLoading(true);
      setLlmTokenError('');
      try {
        const res = (await request.get(
          `/plugins/tkeapi_model_source/sources/${sourceId}/llm-token`,
        )) as RemoteLlmTokenDetail;
        if (seq !== tokenReqSeqRef.current) return;
        applyLlmTokenDetailToLocalState(sourceId, res);
        if (!silent) {
          message.success('已同步插件专用调用密钥额度与状态');
        }
      } catch (err: unknown) {
        if (seq !== tokenReqSeqRef.current) return;
        setLlmTokenError(extractApiError(err, '同步调用密钥额度失败'));
      } finally {
        if (seq === tokenReqSeqRef.current) {
          setLlmTokenLoading(false);
        }
      }
    },
    [applyLlmTokenDetailToLocalState, message],
  );

  const loadMirrorPreview = useCallback(async (sourceId: number) => {
    const seq = ++mirrorPreviewReqSeqRef.current;
    setMirrorPreviewLoading(true);
    try {
      const res = (await request.get(
        `/plugins/tkeapi_model_source/sources/${sourceId}/mirror/preview`,
      )) as MirrorPreviewResponse;
      if (seq === mirrorPreviewReqSeqRef.current) {
        setMirrorPreview(res);
      }
    } catch {
      // request.ts 统一提示
    } finally {
      if (seq === mirrorPreviewReqSeqRef.current) {
        setMirrorPreviewLoading(false);
      }
    }
  }, []);

  const handleMirrorSwitchChange = (checked: boolean) => {
    setMirrorEnabled(checked);
    if (checked) {
      form.setFieldValue('is_enabled', true);
    }
    if (
      editingSource &&
      checked !== (editingSource.mirror_enabled === 1) &&
      !mirrorPreview &&
      !mirrorPreviewLoading
    ) {
      void loadMirrorPreview(editingSource.id);
    }
  };

  useEffect(() => {
    if (!open) {
      tokenReqSeqRef.current += 1;
      mirrorPreviewReqSeqRef.current += 1;
      setRevealedLlmKey(null);
      return;
    }
    setEditingSource(editingSourceProp);
    setTestResult(null);
    setTestError('');
    setLlmTokenDetail(null);
    setLlmTokenError('');
    setLlmTokenEditing(false);
    setRevealedLlmKey(null);
    setMirrorPreview(null);
    setMirrorPreviewLoading(false);
    setMirrorDisableManualChannels(true);
    setMirrorDisableMode('keep');
    setMirrorDisableUnlistModels(true);
    if (editingSourceProp) {
      const initMirrorMode =
        editingSourceProp.mirror_pricing_mode === 'add' ||
        editingSourceProp.mirror_pricing_mode === 'mul'
          ? editingSourceProp.mirror_pricing_mode
          : 'sync';
      setMirrorEnabled(editingSourceProp.mirror_enabled === 1);
      setMirrorPricingMode(initMirrorMode);
      setMirrorMarkupValue(
        initMirrorMode === 'mul'
          ? editingSourceProp.mirror_markup_value || 1.15
          : initMirrorMode === 'add'
            ? editingSourceProp.mirror_markup_value || 0.1
            : 0.1,
      );
      setMirrorSyncMetadata(editingSourceProp.mirror_sync_metadata !== 0);
      setMirrorIntervalMinutes(
        editingSourceProp.auto_sync_interval_minutes >= 5
          ? editingSourceProp.auto_sync_interval_minutes
          : 30,
      );
      const existingBackups = Array.isArray(editingSourceProp.backup_base_urls)
        ? editingSourceProp.backup_base_urls.filter((u) => typeof u === 'string' && u.trim())
        : [];
      setBackupUrls(existingBackups);
      setShowMultiDomain(existingBackups.length > 0);
      const initialMode = editingSourceProp.currency_rate_mode === 'manual' ? 'manual' : 'auto';
      const hasSavedManualBackup =
        editingSourceProp.currency_rate > 0 &&
        Math.abs(editingSourceProp.currency_rate - 1.0) > 1e-6;
      const initialRate = !editingSourceProp.currency_same
        ? initialMode === 'manual'
          ? editingSourceProp.currency_rate > 0
            ? editingSourceProp.currency_rate
            : (editingSourceProp.fx_live_rate ?? undefined)
          : hasSavedManualBackup
            ? editingSourceProp.currency_rate
            : (editingSourceProp.fx_live_rate ?? undefined)
        : 1.0;
      const initAutoPriceSync = editingSourceProp.auto_price_sync === 1;
      const initGuardMode = editingSourceProp.price_guard_mode || 'warn';
      const initSyncRaw = editingSourceProp.auto_sync_interval_minutes || 0;
      const initSyncMinutes =
        initSyncRaw <= 0 && (initAutoPriceSync || initGuardMode !== 'warn') ? 60 : initSyncRaw;
      form.setFieldsValue({
        name: editingSourceProp.name,
        base_url: editingSourceProp.base_url,
        account_api_key: '',
        currency_rate: initialRate,
        currency_rate_mode: initialMode,
        auto_sync_interval_minutes: initSyncMinutes,
        price_guard_mode: initGuardMode,
        auto_price_sync: initAutoPriceSync,
        min_balance_pause: editingSourceProp.min_balance_pause,
        remark: editingSourceProp.remark,
        sort_order: editingSourceProp.sort_order,
        is_enabled: editingSourceProp.is_enabled === 1,
      });
      if (editingSourceProp.has_llm_key) {
        void loadLlmTokenDetail(editingSourceProp.id, true);
      }
    } else {
      setMirrorEnabled(false);
      setMirrorPricingMode('sync');
      setMirrorMarkupValue(0.1);
      setMirrorSyncMetadata(true);
      setMirrorIntervalMinutes(30);
      setBackupUrls([]);
      setShowMultiDomain(false);
      form.setFieldsValue({
        name: '',
        base_url: '',
        account_api_key: '',
        currency_rate: 1.0,
        currency_rate_mode: 'auto',
        auto_sync_interval_minutes: 60,
        price_guard_mode: 'auto_raise_both',
        auto_price_sync: false,
        min_balance_pause: 100,
        remark: '',
        sort_order: 0,
        is_enabled: !activeMirrorRef.current,
      });
    }
  }, [open, editingSourceProp, form, loadLlmTokenDetail]);

  const openLlmTokenEditor = (detail: RemoteLlmTokenDetail) => {
    setLlmTokenDraft({
      name: detail.name || '',
      is_active: detail.is_active === 1,
      quota_limit: detail.quota_limit >= 0 ? detail.quota_limit : null,
      daily_quota_limit: detail.daily_quota_limit >= 0 ? detail.daily_quota_limit : null,
      weekly_quota_limit: detail.weekly_quota_limit >= 0 ? detail.weekly_quota_limit : null,
      monthly_quota_limit: detail.monthly_quota_limit >= 0 ? detail.monthly_quota_limit : null,
      usage_limit: detail.usage_limit >= 0 ? detail.usage_limit : null,
      rpm_limit: detail.rpm_limit > 0 ? detail.rpm_limit : null,
      rps_limit: detail.rps_limit > 0 ? detail.rps_limit : null,
      expires_at: detail.expires_at || '',
      allowed_ips: detail.allowed_ips || '',
    });
    setLlmTokenEditing(true);
  };

  const handleSaveLlmToken = async () => {
    if (!editingSource || !llmTokenDetail) return;
    setLlmTokenSaving(true);
    try {
      const payload: Record<string, unknown> = {
        is_active: llmTokenDraft.is_active ? 1 : 0,
        quota_limit: llmTokenDraft.quota_limit !== null ? llmTokenDraft.quota_limit : -1,
        daily_quota_limit:
          llmTokenDraft.daily_quota_limit !== null ? llmTokenDraft.daily_quota_limit : -1,
        weekly_quota_limit:
          llmTokenDraft.weekly_quota_limit !== null ? llmTokenDraft.weekly_quota_limit : -1,
        monthly_quota_limit:
          llmTokenDraft.monthly_quota_limit !== null ? llmTokenDraft.monthly_quota_limit : -1,
        usage_limit: llmTokenDraft.usage_limit !== null ? llmTokenDraft.usage_limit : -1,
        rpm_limit: llmTokenDraft.rpm_limit !== null ? llmTokenDraft.rpm_limit : 0,
        rps_limit: llmTokenDraft.rps_limit !== null ? llmTokenDraft.rps_limit : 0,
        expires_at: llmTokenDraft.expires_at.trim(),
        allowed_ips: llmTokenDraft.allowed_ips.trim(),
      };
      if (!llmTokenDetail.is_system_locked && llmTokenDraft.name.trim()) {
        payload.name = llmTokenDraft.name.trim();
      }
      const res = (await request.put(
        `/plugins/tkeapi_model_source/sources/${editingSource.id}/llm-token`,
        payload,
      )) as RemoteLlmTokenDetail;
      applyLlmTokenDetailToLocalState(editingSource.id, res);
      setLlmTokenEditing(false);
      message.success('已保存插件专用调用密钥配置');
    } catch {
      // request.ts 统一提示
    } finally {
      setLlmTokenSaving(false);
    }
  };

  const handleResetLlmTokenUsage = async (target = 'all') => {
    if (!editingSource) return;
    setLlmTokenResetting(true);
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${editingSource.id}/llm-token/reset-usage`,
        { target },
      )) as RemoteLlmTokenDetail;
      applyLlmTokenDetailToLocalState(editingSource.id, res);
      message.success('已清零插件专用调用密钥的已用额度与次数');
    } catch {
      // request.ts 统一提示
    } finally {
      setLlmTokenResetting(false);
    }
  };

  const handleResetLlmTokenKey = async () => {
    if (!editingSource) return;
    const seq = ++tokenReqSeqRef.current;
    setLlmTokenKeyResetting(true);
    setLlmTokenError('');
    try {
      const res = (await request.post(
        `/plugins/tkeapi_model_source/sources/${editingSource.id}/llm-token/reset-key`,
      )) as RemoteLlmTokenDetail;
      if (seq !== tokenReqSeqRef.current) return;
      setRevealedLlmKey(null);
      setLlmTokenEditing(false);
      applyLlmTokenDetailToLocalState(editingSource.id, res);
      message.success('已重置插件专用调用密钥并同步至受管渠道');
    } catch (err: unknown) {
      if (seq !== tokenReqSeqRef.current) return;
      setLlmTokenError(extractApiError(err, '重置插件专用调用密钥失败'));
    } finally {
      if (seq === tokenReqSeqRef.current) {
        setLlmTokenKeyResetting(false);
      }
    }
  };

  const collectCleanBackupUrls = (): string[] | null => {
    const cleaned: string[] = [];
    for (const raw of backupUrls) {
      const t = raw.trim();
      if (!t) continue;
      if (!/^https?:\/\//i.test(t)) {
        setShowMultiDomain(true);
        message.warning(`备用域名必须以 http:// 或 https:// 开头：${t}`);
        return null;
      }
      cleaned.push(t);
    }
    return cleaned;
  };

  const handleSwapPrimaryDomain = (index: number) => {
    const targetBackup = (backupUrls[index] || '').trim();
    if (!targetBackup) {
      message.warning('请先填写该备用域名后再设为主域名');
      return;
    }
    const currentPrimary = String(form.getFieldValue('base_url') || '').trim();
    form.setFieldValue('base_url', targetBackup);
    setBackupUrls((prev) => {
      const next = [...prev];
      if (currentPrimary) {
        next[index] = currentPrimary;
      } else {
        next.splice(index, 1);
      }
      return next;
    });
  };

  const handleTestConnection = async () => {
    const base_url = (form.getFieldValue('base_url') || '').trim();
    const account_api_key = (form.getFieldValue('account_api_key') || '').trim();
    if (!base_url) {
      message.warning('请先填写上游 TKEAPI 站点地址');
      return;
    }
    if (!account_api_key && !editingSource) {
      message.warning('请先填写账户权限密钥');
      return;
    }
    if (account_api_key && looksLikeApiRequestToken(account_api_key)) {
      setTestResult(null);
      setTestError(WRONG_ACCOUNT_KEY_TYPE_MSG);
      return;
    }
    const cleanBackups = collectCleanBackupUrls();
    if (cleanBackups === null) return;
    setTesting(true);
    setTestResult(null);
    setTestError('');
    try {
      const res = (await request.post('/plugins/tkeapi_model_source/test-connection', {
        base_url,
        backup_base_urls: cleanBackups,
        account_api_key: account_api_key || undefined,
        source_id: editingSource?.id,
      })) as TestConnectionResult;
      setTestResult(res);
      if (res.currency_fx) {
        const curMode = form.getFieldValue('currency_rate_mode');
        const curVal = form.getFieldValue('currency_rate');
        if (!res.currency_fx.currency_same) {
          if (curMode !== 'manual' || !curVal || Math.abs(Number(curVal) - 1) < 1e-6) {
            form.setFieldValue('currency_rate', res.currency_fx.fx_live_rate ?? undefined);
          }
        } else if (curMode !== 'manual') {
          form.setFieldValue('currency_rate', 1.0);
        }
      }
    } catch (err: unknown) {
      setTestError(extractApiError(err, '连接测试失败'));
    } finally {
      setTesting(false);
    }
  };

  const ensurePatrolIntervalWhenRequired = (
    nextAutoPriceSync: boolean,
    nextGuardMode: string,
  ) => {
    if (
      (nextAutoPriceSync || nextGuardMode !== 'warn') &&
      Number(form.getFieldValue('auto_sync_interval_minutes') || 0) <= 0
    ) {
      form.setFieldValue('auto_sync_interval_minutes', 60);
    }
  };

  const handleAutoPriceSyncToggle = (checked: boolean) => {
    ensurePatrolIntervalWhenRequired(
      checked,
      String(form.getFieldValue('price_guard_mode') || 'warn'),
    );
  };

  const handlePriceGuardModeChange = (nextGuard: string) => {
    ensurePatrolIntervalWhenRequired(
      Boolean(form.getFieldValue('auto_price_sync')),
      nextGuard || 'warn',
    );
  };

  const handleSaveSource = async () => {
    let validated: SourceFormValues;
    try {
      validated = await form.validateFields();
    } catch {
      return;
    }
    const values = {
      ...(form.getFieldsValue(true) as Partial<SourceFormValues>),
      ...validated,
    } as SourceFormValues;
    const cleanBackups = collectCleanBackupUrls();
    if (cleanBackups === null) return;
    const inputAccountKey = (values.account_api_key || '').trim();
    if (inputAccountKey && looksLikeApiRequestToken(inputAccountKey)) {
      message.error(WRONG_ACCOUNT_KEY_TYPE_MSG);
      return;
    }
    setSaving(true);
    try {
      let targetId: number | null = editingSource?.id ?? null;
      const minBal =
        values.min_balance_pause !== null &&
        values.min_balance_pause !== undefined &&
        Number.isFinite(Number(values.min_balance_pause))
          ? Number(values.min_balance_pause)
          : undefined;
      const rateMode = values.currency_rate_mode === 'manual' ? 'manual' : 'auto';
      const parsedManualRate = Number(values.currency_rate);
      const detectedRemote = (
        testResult
          ? testResult.currency_fx?.remote_currency || testResult.account?.currency || ''
          : editingSource?.remote_currency || ''
      )
        .trim()
        .toUpperCase();
      const detectedSite = (
        testResult?.currency_fx?.site_currency ||
        siteCurrencyCode ||
        editingSource?.site_currency ||
        ''
      )
        .trim()
        .toUpperCase();
      const isKnownCrossCurrency =
        Boolean(detectedRemote && detectedSite) && detectedRemote !== detectedSite;
      const currentLiveRate = testResult
        ? (testResult.currency_fx?.fx_live_rate ?? null)
        : (editingSource?.fx_live_rate ?? null);
      const hasManualBackup = Boolean(
        editingSource &&
          editingSource.currency_rate > 0 &&
          Math.abs(editingSource.currency_rate - 1.0) > 1e-6,
      );
      if (isKnownCrossCurrency && rateMode === 'auto' && currentLiveRate === null && !hasManualBackup) {
        message.warning(
          `暂未获取到 ${detectedRemote}→${detectedSite} 实时汇率，请切换为「手动指定」填写汇率，或先前往支付设置刷新实时汇率`,
        );
        return;
      }
      const submitCurrencyRate =
        rateMode === 'manual' && Number.isFinite(parsedManualRate) && parsedManualRate > 0
          ? parsedManualRate
          : undefined;
      const wasMirror = editingSource?.mirror_enabled === 1;
      const turningMirrorOn = mirrorEnabled && !wasMirror;
      const turningMirrorOff = !mirrorEnabled && wasMirror;
      const stayingMirrorOn = mirrorEnabled && wasMirror;
      const standbyUnderMirror =
        (Boolean(editingSource?.locked_by_mirror) && !mirrorEnabled) ||
        (!editingSource && Boolean(activeMirror) && !mirrorEnabled);
      const origMirrorMode =
        editingSource?.mirror_pricing_mode === 'add' ||
        editingSource?.mirror_pricing_mode === 'mul'
          ? editingSource.mirror_pricing_mode
          : 'sync';
      const mirrorConfigChanged =
        stayingMirrorOn &&
        Boolean(editingSource) &&
        (origMirrorMode !== mirrorPricingMode ||
          (mirrorPricingMode !== 'sync' &&
            Math.abs((editingSource?.mirror_markup_value || 0) - mirrorMarkupValue) > 1e-6) ||
          (editingSource?.mirror_sync_metadata !== 0) !== mirrorSyncMetadata ||
          (editingSource?.auto_sync_interval_minutes || 0) !== mirrorIntervalMinutes);
      const submitIsEnabled =
        turningMirrorOn && editingSource?.locked_by_mirror
          ? 0
          : wasMirror
            ? 1
            : standbyUnderMirror
              ? 0
              : mirrorEnabled
                ? 1
                : values.is_enabled
                  ? 1
                  : 0;
      const submitAutoSync = !(
        turningMirrorOn ||
        turningMirrorOff ||
        mirrorConfigChanged ||
        standbyUnderMirror
      );

      const basePayload = {
        name: values.name.trim(),
        base_url: values.base_url.trim(),
        backup_base_urls: cleanBackups,
        ...(submitCurrencyRate !== undefined ? { currency_rate: submitCurrencyRate } : {}),
        currency_rate_mode: rateMode,
        auto_sync_interval_minutes: mirrorEnabled
          ? mirrorIntervalMinutes
          : Number(values.auto_sync_interval_minutes || 0),
        price_guard_mode: values.price_guard_mode || 'warn',
        auto_price_sync: values.auto_price_sync ? 1 : 0,
        min_balance_pause: minBal,
        remark: (values.remark || '').trim(),
        sort_order: values.sort_order ?? 0,
        is_enabled: submitIsEnabled,
        auto_sync: submitAutoSync,
      };
      let startedMirrorJob: MirrorJobView | null = null;
      if (editingSource) {
        const res = (await request.put(
          `/plugins/tkeapi_model_source/sources/${editingSource.id}`,
          {
            ...basePayload,
            account_api_key: values.account_api_key?.trim() || undefined,
            clear_min_balance_pause: minBal === undefined,
          },
        )) as { source?: TkeapiModelSource; mirror_job?: MirrorJobView | null };
        targetId = res.source?.id ?? editingSource.id;
        startedMirrorJob = res.mirror_job ?? null;
      } else {
        const res = (await request.post('/plugins/tkeapi_model_source/sources', {
          ...basePayload,
          account_api_key: (values.account_api_key || '').trim(),
        })) as { source?: TkeapiModelSource };
        targetId = res.source?.id ?? null;
      }

      if (targetId !== null && (turningMirrorOn || turningMirrorOff || mirrorConfigChanged)) {
        try {
          if (turningMirrorOn) {
            const mRes = (await request.post(
              `/plugins/tkeapi_model_source/sources/${targetId}/mirror/enable`,
              {
                pricing_mode: mirrorPricingMode,
                markup_value: mirrorPricingMode === 'sync' ? 0 : mirrorMarkupValue,
                sync_metadata: mirrorSyncMetadata,
                disable_manual_channels: mirrorDisableManualChannels,
                auto_sync_interval_minutes: mirrorIntervalMinutes,
                confirm_switch_from_other: Boolean(
                  activeMirror && activeMirror.source_id !== targetId,
                ),
              },
            )) as { job?: MirrorJobView | null };
            startedMirrorJob = mRes.job ?? startedMirrorJob;
            message.success(
              editingSource ? '已保存并开启源站镜像' : '已绑定并开启源站镜像',
            );
          } else if (turningMirrorOff) {
            const mRes = (await request.post(
              `/plugins/tkeapi_model_source/sources/${targetId}/mirror/disable`,
              {
                restore_backup:
                  mirrorDisableMode === 'restore' && Boolean(mirrorPreview?.has_backup_snapshot),
                unlist_mirror_models: mirrorDisableUnlistModels,
              },
            )) as { job?: MirrorJobView | null; restoring?: boolean };
            startedMirrorJob = mRes.job ?? null;
            message.success(
              mRes.restoring ? '已关闭源站镜像，正在后台还原快照' : '已关闭源站镜像',
            );
          } else if (mirrorConfigChanged) {
            const mRes = (await request.put(
              `/plugins/tkeapi_model_source/sources/${targetId}/mirror/config`,
              {
                pricing_mode: mirrorPricingMode,
                markup_value: mirrorPricingMode === 'sync' ? 0 : mirrorMarkupValue,
                sync_metadata: mirrorSyncMetadata,
                auto_sync_interval_minutes: mirrorIntervalMinutes,
                trigger_sync: true,
              },
            )) as { job?: MirrorJobView | null };
            startedMirrorJob = mRes.job ?? startedMirrorJob;
            message.success('已保存镜像策略，正在异步同步');
          }
        } catch {
          // 上游源本身已创建/更新成功，先刷新列表避免重复创建
          onClose();
          await onSaved(targetId, null);
          return;
        }
      } else if (standbyUnderMirror) {
        message.success(
          editingSource ? '已保存配置' : '已绑定备用源（镜像模式中默认停用）',
        );
      } else {
        message.success(editingSource ? '已保存并同步' : '已绑定并同步');
      }

      onClose();
      await onSaved(targetId, startedMirrorJob);
    } catch {
      // request.ts 拦截器已统一弹出错误提示
    } finally {
      setSaving(false);
    }
  };

  const wasMirrorOriginally = editingSource?.mirror_enabled === 1;
  const switchingFromOtherMirror = Boolean(
    activeMirror && activeMirror.source_id !== editingSource?.id,
  );
  const isLockedOtherSource = Boolean(editingSource?.locked_by_mirror) && !mirrorEnabled;
  const isStandbyUnderMirror =
    isLockedOtherSource || (!editingSource && Boolean(activeMirror) && !mirrorEnabled);
  const showNormalOpsSection = !mirrorEnabled && !wasMirrorOriginally && !isStandbyUnderMirror;
  const submitButtonLabel =
    mirrorEnabled && !wasMirrorOriginally
      ? switchingFromOtherMirror
        ? '保存并切换镜像'
        : '保存并开启镜像'
      : !mirrorEnabled && wasMirrorOriginally
        ? '保存并关闭镜像'
        : isStandbyUnderMirror
          ? '保存'
          : '保存并同步';

  const detectedRemoteCurrency = (
    testResult
      ? testResult.currency_fx?.remote_currency || testResult.account?.currency || ''
      : editingSource?.remote_currency || ''
  )
    .trim()
    .toUpperCase();
  const detectedSiteCurrency = (
    testResult?.currency_fx?.site_currency ||
    siteCurrencyCode ||
    editingSource?.site_currency ||
    ''
  )
    .trim()
    .toUpperCase();
  const detectedSiteSymbol = resolveCurrencySymbol(
    testResult?.currency_fx?.site_currency_symbol ||
      siteCurrencySymbol ||
      editingSource?.site_currency_symbol,
    detectedSiteCurrency,
  );
  const detectedRemoteSymbol = resolveCurrencySymbol(
    testResult ? testResult.account?.currency_symbol : editingSource?.remote_currency_symbol,
    detectedRemoteCurrency,
    detectedSiteSymbol,
  );
  const isCrossCurrency =
    Boolean(detectedRemoteCurrency && detectedSiteCurrency) &&
    detectedRemoteCurrency !== detectedSiteCurrency;
  const liveFxRate = testResult
    ? (testResult.currency_fx?.fx_live_rate ?? null)
    : (editingSource?.fx_live_rate ?? null);
  const pauseCurrencyPrefix =
    resolveCurrencySymbol(
      testResult ? testResult.account?.currency_symbol : editingSource?.remote_currency_symbol,
      testResult
        ? testResult.currency_fx?.remote_currency || testResult.account?.currency
        : editingSource?.remote_currency,
      siteCurrencySymbol || editingSource?.site_currency_symbol,
    ) || undefined;

  return (
    <>
      <Modal
        title={editingSource ? `编辑上游源 · ${editingSource.name}` : '绑定上游源'}
        open={open}
        onCancel={() => onClose()}
        width={isMobile ? 'calc(100vw - 24px)' : 640}
        style={isMobile ? { top: 16 } : undefined}
        destroyOnHidden
        footer={
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
            <Button loading={testing} onClick={() => void handleTestConnection()}>
              测试连接
            </Button>
            <Space size={8}>
              <Button onClick={() => onClose()}>取消</Button>
              <Tooltip title={llmTokenEditing ? '请先保存或取消上方的密钥配置编辑' : undefined}>
                <Button
                  type="primary"
                  loading={saving}
                  disabled={llmTokenEditing}
                  onClick={() => void handleSaveSource()}
                >
                  {submitButtonLabel}
                </Button>
              </Tooltip>
            </Space>
          </div>
        }
      >
        <Form<SourceFormValues> form={form} layout="vertical" style={{ marginTop: 10 }}>
          <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: isMobile ? 0 : 12 }}>
            <Form.Item
              label="名称"
              name="name"
              rules={[{ required: true, message: '请填写名称' }]}
              style={{ marginBottom: 12 }}
            >
              <Input placeholder="例如：主站一号源" maxLength={64} />
            </Form.Item>

            <Form.Item
              label={
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    width: '100%',
                    gap: 8,
                    flexWrap: 'nowrap',
                  }}
                >
                  <span style={{ whiteSpace: 'nowrap' }}>站点地址</span>
                  <Button
                    type={showMultiDomain || backupUrls.filter((u) => u.trim()).length > 0 ? 'link' : 'text'}
                    size="small"
                    icon={<GlobalOutlined />}
                    onClick={() => {
                      const next = !showMultiDomain;
                      setShowMultiDomain(next);
                      if (next && backupUrls.length === 0) {
                        setBackupUrls(['']);
                      }
                    }}
                    style={{
                      padding: '0 4px',
                      height: 22,
                      lineHeight: '22px',
                      fontSize: 12,
                      flexShrink: 0,
                      whiteSpace: 'nowrap',
                      color:
                        showMultiDomain || backupUrls.filter((u) => u.trim()).length > 0
                          ? undefined
                          : ui.textSecondary,
                    }}
                  >
                    多域名
                    {backupUrls.filter((u) => u.trim()).length > 0
                      ? ` (${backupUrls.filter((u) => u.trim()).length})`
                      : ''}
                  </Button>
                </div>
              }
              name="base_url"
              rules={[{ required: true, message: '请填写站点地址' }]}
              labelCol={{ style: { width: '100%' } }}
              style={{ marginBottom: 12 }}
            >
              <Input placeholder="https://api.example.com" maxLength={256} />
            </Form.Item>
          </div>

          {showMultiDomain ? (
            <div
              style={{
                marginBottom: 12,
                padding: '9px 11px',
                borderRadius: 8,
                background: ui.surfaceSubtle,
                border: `1px solid ${ui.border}`,
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  marginBottom: 6,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                  <GlobalOutlined style={{ color: ui.textSecondary, fontSize: 13 }} />
                  <Text strong style={{ fontSize: 12.5, whiteSpace: 'nowrap' }}>
                    备用域名
                  </Text>
                  <span
                    style={{
                      fontSize: 11,
                      color: ui.textMuted,
                      fontVariantNumeric: 'tabular-nums',
                      padding: '0 6px',
                      lineHeight: '18px',
                      borderRadius: 4,
                      background: ui.surfaceMuted,
                      border: `1px solid ${ui.border}`,
                    }}
                  >
                    {backupUrls.filter((u) => u.trim()).length} / 10
                  </span>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>
                    主域名异常自动切换
                  </Text>
                </div>
                <Button
                  size="small"
                  icon={<PlusOutlined />}
                  disabled={backupUrls.length >= 10}
                  onClick={() => setBackupUrls((prev) => [...prev, ''])}
                >
                  添加
                </Button>
              </div>
              <Space vertical size={6} style={{ width: '100%' }}>
                {backupUrls.map((urlVal, idx) => (
                  <div key={idx} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span
                      style={{
                        flexShrink: 0,
                        minWidth: 34,
                        textAlign: 'center',
                        fontSize: 11,
                        lineHeight: '22px',
                        borderRadius: 5,
                        color: ui.textSecondary,
                        background: ui.surfaceMuted,
                        border: `1px solid ${ui.border}`,
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      备{idx + 1}
                    </span>
                    <Input
                      placeholder="https://backup.example.com"
                      maxLength={256}
                      value={urlVal}
                      onChange={(e) => {
                        const v = e.target.value;
                        setBackupUrls((prev) => prev.map((item, i) => (i === idx ? v : item)));
                      }}
                      style={{ flex: 1 }}
                    />
                    <Tooltip title="设为主域名">
                      <Button
                        size="small"
                        type="text"
                        icon={<SwapOutlined />}
                        onClick={() => handleSwapPrimaryDomain(idx)}
                      />
                    </Tooltip>
                    <Tooltip title="删除">
                      <Button
                        size="small"
                        type="text"
                        danger
                        icon={<DeleteOutlined />}
                        onClick={() =>
                          setBackupUrls((prev) => prev.filter((_, i) => i !== idx))
                        }
                      />
                    </Tooltip>
                  </div>
                ))}
                {backupUrls.length === 0 ? (
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    点右上角「添加」增加备用线路
                  </Text>
                ) : null}
              </Space>
            </div>
          ) : null}

          {/* 账户权限密钥：默认脱敏展示，支持直接粘贴覆盖及二次验证查看/复制 */}
          <Form.Item
            name="account_api_key"
            label="账户密钥"
            style={{ marginBottom: 12 }}
            extra={
              domainPoolChanged
                ? '域名已变更，需重填密钥'
                : editingSource?.has_key
                  ? '留空不变；改域名需重填'
                  : '源站「个人设置 → 高级接口」获取'
            }
            rules={
              editingSource?.has_key && !domainPoolChanged
                ? []
                : [
                    {
                      required: true,
                      message: domainPoolChanged ? '请重填账户密钥' : '请填写账户密钥',
                    },
                  ]
            }
          >
            <MaskedSecretInput
              placeholder={
                domainPoolChanged
                  ? '输入新站点的账户密钥'
                  : editingSource?.has_key
                    ? '留空保留原密钥'
                    : '输入账户权限密钥'
              }
              savedMask={editingSource?.has_key && !domainPoolChanged ? (editingSource.key_masked || '****') : undefined}
              maxLength={256}
              onRequestPlain={
                editingSource?.id && editingSource.has_key
                  ? requestSettingSecret('tkeapi_model_source', 'account_api_key', String(editingSource.id))
                  : undefined
              }
            />
          </Form.Item>

          {/* 插件专用调用密钥状态、实时额度同步、编辑与重置（仅编辑上游源时展示） */}
          {editingSource ? (
            <Form.Item label="调用密钥" style={{ marginBottom: 12 }}>
              {(() => {
                const tokSym = resolveCurrencySymbol(
                  editingSource.remote_currency_symbol,
                  editingSource.remote_currency,
                  editingSource.site_currency_symbol || siteCurrencySymbol,
                );
                const detail = llmTokenDetail;
                const isReady = detail
                  ? isRemoteLlmTokenUsable(detail)
                  : editingSource.llm_key_verified === 1;
                const unavailableMap: Record<string, string> = {
                  arrears: '账户穿仓欠费',
                  no_funds: '账户余额不足',
                  expired: '密钥已过期',
                  quota_total: '密钥总额度已耗尽',
                  quota_daily: '密钥日额度已耗尽',
                  quota_weekly: '密钥周额度已耗尽',
                  quota_monthly: '密钥月额度已耗尽',
                  quota_count: '密钥调用次数已耗尽',
                };
                const quotaItems = detail
                  ? [
                      { label: '总额度', used: detail.quota_used, limit: detail.quota_limit, isMoney: true },
                      { label: '日额度', used: detail.daily_quota_used, limit: detail.daily_quota_limit, isMoney: true },
                      { label: '周额度', used: detail.weekly_quota_used, limit: detail.weekly_quota_limit, isMoney: true },
                      { label: '月额度', used: detail.monthly_quota_used, limit: detail.monthly_quota_limit, isMoney: true },
                      { label: '调用次数', used: detail.usage_used, limit: detail.usage_limit, isMoney: false },
                    ].filter((it, idx) => idx === 0 || it.limit >= 0 || it.used > 0)
                  : [];

                return (
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 8,
                      padding: '9px 12px',
                      borderRadius: 6,
                      background: isReady
                        ? isLight
                          ? 'rgba(34, 197, 94, 0.06)'
                          : 'rgba(34, 197, 94, 0.12)'
                        : editingSource.has_llm_key
                          ? ui.errBg
                          : ui.surfaceSubtle,
                      border: isReady
                        ? '1px solid rgba(34, 197, 94, 0.32)'
                        : editingSource.has_llm_key
                          ? `1px solid ${ui.errBorder}`
                          : `1px solid ${ui.border}`,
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
                      <Space size={6} wrap>
                        {isReady ? (
                          <>
                            <CheckCircleOutlined style={{ color: '#22c55e' }} />
                            <Tag color="success" style={{ margin: 0 }}>
                              就绪
                            </Tag>
                          </>
                        ) : editingSource.has_llm_key ? (
                          <>
                            <CloseCircleOutlined style={{ color: ui.errText }} />
                            <Tag color="error" style={{ margin: 0 }}>
                              {detail?.unavailable_reason
                                ? unavailableMap[detail.unavailable_reason] || detail.unavailable_reason
                                : detail && detail.is_active === 0
                                  ? '已停用'
                                  : '失效'}
                            </Tag>
                          </>
                        ) : (
                          <>
                            <KeyOutlined style={{ color: ui.textMuted }} />
                            <Tag style={{ margin: 0 }}>未同步</Tag>
                          </>
                        )}
                        {editingSource.has_llm_key ? (
                          <Space size={2}>
                            <Text code style={{ fontSize: 12 }}>
                              {revealedLlmKey || detail?.key_masked || editingSource.llm_key_masked || '已绑定'}
                            </Text>
                            <Tooltip title={revealedLlmKey ? '隐藏明文' : '查看明文（60秒后隐藏）'}>
                              <Button
                                size="small"
                                type="text"
                                icon={revealedLlmKey ? <EyeInvisibleOutlined /> : <EyeOutlined />}
                                onClick={() => {
                                  if (revealedLlmKey) setRevealedLlmKey(null);
                                  else requestSettingSecret('tkeapi_model_source', 'llm_api_key', String(editingSource.id))((plain) => setRevealedLlmKey(plain));
                                }}
                              />
                            </Tooltip>
                            <Tooltip title="复制密钥">
                              <Button
                                size="small"
                                type="text"
                                icon={<CopyOutlined />}
                                onClick={() => {
                                  if (revealedLlmKey) void copyWithFeedback(revealedLlmKey, '已复制');
                                  else requestSettingSecret('tkeapi_model_source', 'llm_api_key', String(editingSource.id))(async (plain) => { await copyWithFeedback(plain, '已复制'); });
                                }}
                              />
                            </Tooltip>
                          </Space>
                        ) : (
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            保存后自动签发
                          </Text>
                        )}
                      </Space>

                      {editingSource.has_llm_key || editingSource.has_key ? (
                        <Space size={5} wrap>
                          {editingSource.has_llm_key ? (
                            <Tooltip title="同步调用密钥额度与状态">
                              <Button
                                size="small"
                                icon={<SyncOutlined spin={llmTokenLoading} />}
                                loading={llmTokenLoading}
                                disabled={llmTokenKeyResetting}
                                onClick={() => void loadLlmTokenDetail(editingSource.id, false)}
                              >
                                同步
                              </Button>
                            </Tooltip>
                          ) : null}
                          {editingSource.has_key ? (
                            <Popconfirm
                              title={editingSource.has_llm_key ? '重置调用密钥？' : '签发调用密钥？'}
                              description={
                                editingSource.has_llm_key
                                  ? '旧密钥立即失效并签发新密钥同步至受管渠道'
                                  : '向源站签发专用密钥并同步至受管渠道'
                              }
                              okText="确认"
                              okButtonProps={{ danger: true }}
                              cancelText="取消"
                              disabled={domainPoolChanged || llmTokenKeyResetting}
                              onConfirm={() => void handleResetLlmTokenKey()}
                            >
                              <Tooltip
                                title={
                                  domainPoolChanged
                                    ? '域名已变更，请先保存'
                                    : editingSource.has_llm_key
                                      ? '重置专用调用密钥'
                                      : '签发专用调用密钥'
                                }
                              >
                                <Button
                                  size="small"
                                  icon={<ReloadOutlined />}
                                  loading={llmTokenKeyResetting}
                                  disabled={domainPoolChanged}
                                >
                                  重置
                                </Button>
                              </Tooltip>
                            </Popconfirm>
                          ) : null}
                          {editingSource.has_llm_key && detail && detail.supports_manage ? (
                            <>
                              <Tooltip title="配置限额与到期时间">
                                <Button
                                  size="small"
                                  type={llmTokenEditing ? 'primary' : 'default'}
                                  icon={<EditOutlined />}
                                  disabled={llmTokenKeyResetting}
                                  onClick={() => {
                                    if (llmTokenEditing) setLlmTokenEditing(false);
                                    else openLlmTokenEditor(detail);
                                  }}
                                >
                                  {llmTokenEditing ? '收起' : '配置'}
                                </Button>
                              </Tooltip>
                              <Popconfirm
                                title="清零已用额度与次数？"
                                okText="确认"
                                cancelText="取消"
                                onConfirm={() => void handleResetLlmTokenUsage('all')}
                              >
                                <Tooltip title="清零已用额度与调用次数">
                                  <Button
                                    size="small"
                                    icon={<ClearOutlined />}
                                    loading={llmTokenResetting}
                                    disabled={llmTokenKeyResetting}
                                  >
                                    清零
                                  </Button>
                                </Tooltip>
                              </Popconfirm>
                            </>
                          ) : null}
                        </Space>
                      ) : null}
                    </div>

                    {llmTokenError ? (
                      <Text type="danger" style={{ fontSize: 11.5 }}>
                        {llmTokenError}
                      </Text>
                    ) : null}

                    {/* 实时额度与调用统计网格 */}
                    {detail ? (
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: 'repeat(auto-fit, minmax(128px, 1fr))',
                          gap: 6,
                          padding: '6px 8px',
                          borderRadius: 6,
                          background: isLight ? 'rgba(255,255,255,0.75)' : 'rgba(0,0,0,0.22)',
                          border: `1px solid ${ui.border}`,
                          fontVariantNumeric: 'tabular-nums',
                        }}
                      >
                        {quotaItems.map((it) => {
                          const hasCap = it.limit >= 0;
                          const pct = !hasCap
                            ? 0
                            : it.limit === 0
                              ? 100
                              : Math.min(100, Math.round((it.used / it.limit) * 100));
                          const usedText = it.isMoney
                            ? formatMoney(it.used, tokSym)
                            : `${it.used} 次`;
                          const limitText = !hasCap
                            ? '无限'
                            : it.isMoney
                              ? formatMoney(it.limit, tokSym)
                              : `${it.limit} 次`;
                          return (
                            <div
                              key={it.label}
                              style={{ display: 'flex', flexDirection: 'column', gap: 2 }}
                            >
                              <span style={{ fontSize: 11, color: ui.textMuted }}>{it.label}</span>
                              <span style={{ fontSize: 12, fontWeight: 600, color: ui.text }}>
                                {usedText}
                                <span
                                  style={{
                                    fontWeight: 400,
                                    color: ui.textMuted,
                                    marginLeft: 3,
                                    fontSize: 11,
                                  }}
                                >
                                  / {limitText}
                                </span>
                              </span>
                              {hasCap ? (
                                <div
                                  style={{
                                    height: 3,
                                    borderRadius: 2,
                                    background: isLight
                                      ? 'rgba(0,0,0,0.08)'
                                      : 'rgba(255,255,255,0.12)',
                                    overflow: 'hidden',
                                  }}
                                >
                                  <div
                                    style={{
                                      width: `${pct}%`,
                                      height: '100%',
                                      background: pct >= 95 ? ui.errDot : ui.okDot,
                                    }}
                                  />
                                </div>
                              ) : null}
                            </div>
                          );
                        })}
                        {(detail.rpm_limit > 0 || detail.rps_limit > 0) ? (
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                            <span style={{ fontSize: 11, color: ui.textMuted }}>速率限制</span>
                            <span style={{ fontSize: 12, fontWeight: 600, color: ui.text }}>
                              {[
                                detail.rpm_limit > 0 ? `RPM ${detail.rpm_limit}` : '',
                                detail.rps_limit > 0 ? `RPS ${detail.rps_limit}` : '',
                              ]
                                .filter(Boolean)
                                .join(' · ')}
                            </span>
                          </div>
                        ) : null}
                      </div>
                    ) : null}

                    {/* 基础元信息 */}
                    {editingSource.has_llm_key ? (
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: 10,
                          flexWrap: 'wrap',
                          fontSize: 11.5,
                          color: ui.textMuted,
                        }}
                      >
                        {(detail?.name || editingSource.llm_token_name) ? (
                          <span>令牌：{detail?.name || editingSource.llm_token_name}</span>
                        ) : null}
                        <span>
                          模型白名单：
                          {(detail?.allowed_models ?? editingSource.llm_token_allowed_models)
                            .length > 0
                            ? `${(detail?.allowed_models ?? editingSource.llm_token_allowed_models).length} 个指定模型`
                            : '不限（全部模型）'}
                        </span>
                        {(detail?.expires_at || editingSource.llm_token_expires_at) ? (
                          <span>
                            到期：
                            {formatApiDateTime(
                              (detail?.expires_at || editingSource.llm_token_expires_at) as string,
                            )}
                          </span>
                        ) : null}
                        {detail?.last_used_at ? (
                          <span>最近调用：{formatApiDateTime(detail.last_used_at)}</span>
                        ) : null}
                      </div>
                    ) : null}

                    {/* 内联编辑表单 */}
                    {llmTokenEditing && detail ? (
                      <div
                        style={{
                          marginTop: 2,
                          padding: '10px 10px 8px',
                          borderRadius: 6,
                          background: ui.surface,
                          border: `1px solid ${ui.border}`,
                          display: 'flex',
                          flexDirection: 'column',
                          gap: 8,
                        }}
                      >
                        <div
                          style={{
                            display: 'grid',
                            gridTemplateColumns: isMobile ? '1fr' : '1fr auto',
                            gap: 10,
                            alignItems: 'center',
                          }}
                        >
                          <div>
                            <span style={{ fontSize: 11.5, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              令牌名称{detail.is_system_locked ? '（系统专用名称不可修改）' : ''}
                            </span>
                            <Input
                              size="small"
                              disabled={detail.is_system_locked}
                              value={llmTokenDraft.name}
                              onChange={(e) =>
                                setLlmTokenDraft((prev) => ({ ...prev, name: e.target.value }))
                              }
                              maxLength={64}
                            />
                          </div>
                          <div>
                            <span style={{ fontSize: 11.5, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              密钥状态
                            </span>
                            <Switch
                              size="small"
                              checked={llmTokenDraft.is_active}
                              checkedChildren="启用"
                              unCheckedChildren="停用"
                              onChange={(checked) =>
                                setLlmTokenDraft((prev) => ({ ...prev, is_active: checked }))
                              }
                            />
                          </div>
                        </div>

                        <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr 1fr' : 'repeat(4, 1fr)', gap: 8 }}>
                          {(
                            [
                              ['quota_limit', '总额度上限'],
                              ['daily_quota_limit', '日额度上限'],
                              ['weekly_quota_limit', '周额度上限'],
                              ['monthly_quota_limit', '月额度上限'],
                            ] as const
                          ).map(([field, lbl]) => (
                            <div key={field}>
                              <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                                {lbl}
                              </span>
                              <InputNumber
                                size="small"
                                min={0}
                                step={10}
                                precision={4}
                                prefix={tokSym}
                                placeholder="不限"
                                value={llmTokenDraft[field]}
                                onChange={(val) =>
                                  setLlmTokenDraft((prev) => ({
                                    ...prev,
                                    [field]: typeof val === 'number' ? val : null,
                                  }))
                                }
                                style={{ width: '100%' }}
                              />
                            </div>
                          ))}
                        </div>

                        <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : 'repeat(3, 1fr)', gap: 8 }}>
                          <div>
                            <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              次数上限
                            </span>
                            <InputNumber
                              size="small"
                              min={0}
                              step={100}
                              precision={0}
                              placeholder="不限"
                              value={llmTokenDraft.usage_limit}
                              onChange={(val) =>
                                setLlmTokenDraft((prev) => ({
                                  ...prev,
                                  usage_limit: typeof val === 'number' ? val : null,
                                }))
                              }
                              style={{ width: '100%' }}
                            />
                          </div>
                          <div>
                            <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              RPM 限频
                            </span>
                            <InputNumber
                              size="small"
                              min={0}
                              step={10}
                              precision={0}
                              placeholder="不限"
                              value={llmTokenDraft.rpm_limit}
                              onChange={(val) =>
                                setLlmTokenDraft((prev) => ({
                                  ...prev,
                                  rpm_limit: typeof val === 'number' ? val : null,
                                }))
                              }
                              style={{ width: '100%' }}
                            />
                          </div>
                          <div>
                            <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              RPS 限频
                            </span>
                            <InputNumber
                              size="small"
                              min={0}
                              step={1}
                              precision={0}
                              placeholder="不限"
                              value={llmTokenDraft.rps_limit}
                              onChange={(val) =>
                                setLlmTokenDraft((prev) => ({
                                  ...prev,
                                  rps_limit: typeof val === 'number' ? val : null,
                                }))
                              }
                              style={{ width: '100%' }}
                            />
                          </div>
                        </div>

                        <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 1fr', gap: 8 }}>
                          <div>
                            <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              到期时间
                            </span>
                            <DatePicker
                              size="small"
                              showTime
                              allowClear
                              placeholder="留空永不过期"
                              style={{ width: '100%' }}
                              value={
                                llmTokenDraft.expires_at && dayjs(llmTokenDraft.expires_at).isValid()
                                  ? dayjs(llmTokenDraft.expires_at)
                                  : null
                              }
                              onChange={(d) =>
                                setLlmTokenDraft((prev) => ({
                                  ...prev,
                                  expires_at: d ? d.format('YYYY-MM-DD HH:mm:ss') : '',
                                }))
                              }
                            />
                          </div>
                          <div>
                            <span style={{ fontSize: 11, color: ui.textMuted, display: 'block', marginBottom: 3 }}>
                              IP 白名单
                            </span>
                            <Input
                              size="small"
                              placeholder="逗号分隔，留空不限"
                              value={llmTokenDraft.allowed_ips}
                              onChange={(e) =>
                                setLlmTokenDraft((prev) => ({
                                  ...prev,
                                  allowed_ips: e.target.value,
                                }))
                              }
                            />
                          </div>
                        </div>

                        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6, marginTop: 2 }}>
                          <Button size="small" onClick={() => setLlmTokenEditing(false)}>
                            取消
                          </Button>
                          <Button
                            size="small"
                            type="primary"
                            loading={llmTokenSaving}
                            onClick={() => void handleSaveLlmToken()}
                          >
                            保存密钥配置
                          </Button>
                        </div>
                      </div>
                    ) : null}
                  </div>
                );
              })()}
            </Form.Item>
          ) : null}

          {/* 运营与同步分组标题（同币种内联展示小标，零多余卡片；跨币种展开紧凑汇率条） */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 8,
              margin: '4px 0 10px',
              paddingTop: 10,
              borderTop: `1px solid ${ui.border}`,
            }}
          >
            <Text strong style={{ fontSize: 12.5, color: ui.textSecondary }}>
              运营与同步
            </Text>
            {!isCrossCurrency ? (
              <span
                style={{
                  fontSize: 11.5,
                  color: ui.textMuted,
                  padding: '0 7px',
                  lineHeight: '20px',
                  borderRadius: 999,
                  background: isLight ? 'rgba(0,0,0,0.035)' : 'rgba(255,255,255,0.06)',
                }}
              >
                {detectedRemoteCurrency && detectedSiteCurrency
                  ? `同币种 ${detectedRemoteCurrency}${detectedRemoteSymbol ? ` ${detectedRemoteSymbol}` : ''}`
                  : detectedSiteCurrency
                    ? `币种自动匹配 (${detectedSiteCurrency})`
                    : '币种自动匹配'}
              </span>
            ) : null}
          </div>

          {!isCrossCurrency ? (
            <>
              <Form.Item name="currency_rate_mode" hidden>
                <Input />
              </Form.Item>
              <Form.Item name="currency_rate" hidden>
                <InputNumber />
              </Form.Item>
            </>
          ) : (
            <div
              style={{
                marginBottom: 12,
                padding: '9px 11px',
                borderRadius: 8,
                background: ui.surfaceSubtle,
                border: `1px solid ${ui.borderStrong}`,
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  flexWrap: 'wrap',
                  marginBottom: 6,
                }}
              >
                <Space size={6}>
                  <Text strong style={{ fontSize: 12.5 }}>
                    汇率换算
                  </Text>
                  <Tag style={{ margin: 0 }}>
                    {detectedRemoteCurrency} → {detectedSiteCurrency}
                  </Tag>
                </Space>
                <Form.Item name="currency_rate_mode" noStyle>
                  <Segmented
                    size="small"
                    onChange={(nextMode) => {
                      if (nextMode === 'manual') {
                        const curVal = form.getFieldValue('currency_rate');
                        if (!curVal || Math.abs(Number(curVal) - 1) < 1e-6) {
                          form.setFieldValue('currency_rate', liveFxRate ?? undefined);
                        }
                      }
                    }}
                    options={[
                      { label: '实时汇率', value: 'auto' },
                      { label: '手动指定', value: 'manual' },
                    ]}
                  />
                </Form.Item>
              </div>
              {currencyRateMode === 'manual' ? (
                <Form.Item
                  name="currency_rate"
                  style={{ marginBottom: 0 }}
                  rules={[{ required: true, message: '请填写换算汇率' }]}
                >
                  <InputNumber
                    size="small"
                    min={0.000001}
                    max={1000000}
                    step={0.01}
                    addonBefore={`1 ${detectedRemoteCurrency} =`}
                    addonAfter={detectedSiteCurrency}
                    style={{ width: '100%' }}
                  />
                </Form.Item>
              ) : (
                <>
                  <Form.Item name="currency_rate" hidden>
                    <InputNumber />
                  </Form.Item>
                  {liveFxRate !== null ? (
                    <Text style={{ fontSize: 12 }}>
                      <Text strong>{`1 ${detectedRemoteCurrency} = ${Number(liveFxRate.toFixed(6))} ${detectedSiteCurrency}`}</Text>
                      <Text type="secondary" style={{ marginLeft: 8, fontSize: 11.5 }}>
                        同步自支付设置
                      </Text>
                    </Text>
                  ) : (
                    <Text type="warning" style={{ fontSize: 12 }}>
                      暂未获取到实时汇率，请先刷新支付设置汇率或切「手动指定」
                    </Text>
                  )}
                </>
              )}
            </div>
          )}

          {/* 源站镜像开关与策略（与普通选品模式严格互斥） */}
          <div
            style={{
              marginBottom: 12,
              padding: '10px 12px',
              borderRadius: 8,
              background: mirrorEnabled
                ? isLight
                  ? 'rgba(79, 70, 229, 0.045)'
                  : 'rgba(99, 102, 241, 0.1)'
                : isStandbyUnderMirror
                  ? isLight
                    ? 'rgba(217, 119, 6, 0.05)'
                    : 'rgba(245, 158, 11, 0.08)'
                  : isLight
                    ? 'rgba(0,0,0,0.025)'
                    : 'rgba(255,255,255,0.04)',
              border: mirrorEnabled
                ? `1.5px solid ${isLight ? 'rgba(79, 70, 229, 0.45)' : 'rgba(129, 140, 248, 0.55)'}`
                : isStandbyUnderMirror
                  ? `1px solid ${isLight ? 'rgba(217, 119, 6, 0.35)' : 'rgba(245, 158, 11, 0.4)'}`
                  : isLight
                    ? '1px solid rgba(0,0,0,0.08)'
                    : '1px solid rgba(255,255,255,0.09)',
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
              <Space size={7} wrap>
                <CloudSyncOutlined
                  style={{
                    fontSize: 14,
                    color: mirrorEnabled ? (isLight ? '#4f46e5' : '#a5b4fc') : ui.textSecondary,
                  }}
                />
                <Text strong style={{ fontSize: 13 }}>
                  源站镜像
                </Text>
                {mirrorEnabled ? (
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      padding: '0 8px',
                      borderRadius: 999,
                      fontSize: 11,
                      fontWeight: 700,
                      lineHeight: '19px',
                      color: '#ffffff',
                      background: 'linear-gradient(135deg, #4f46e5 0%, #7c3aed 100%)',
                    }}
                  >
                    {!wasMirrorOriginally
                      ? switchingFromOtherMirror
                        ? '将切换'
                        : '将开启'
                      : '镜像中'}
                  </span>
                ) : wasMirrorOriginally ? (
                  <Tag color="warning" style={{ margin: 0 }}>
                    将关闭
                  </Tag>
                ) : isStandbyUnderMirror ? (
                  <Tag color="warning" style={{ margin: 0 }}>
                    镜像锁定
                  </Tag>
                ) : (
                  <Tag style={{ margin: 0 }}>关闭</Tag>
                )}
              </Space>
              <Switch
                checked={mirrorEnabled}
                checkedChildren="开"
                unCheckedChildren="关"
                onChange={handleMirrorSwitchChange}
              />
            </div>

            {!mirrorEnabled && !wasMirrorOriginally ? (
              <div
                style={{
                  marginTop: 5,
                  fontSize: 12,
                  color: isStandbyUnderMirror
                    ? isLight
                      ? '#b45309'
                      : '#fbbf24'
                    : ui.textSecondary,
                }}
              >
                {isLockedOtherSource && activeMirror
                  ? `已被「${activeMirror.source_name}」镜像接管锁定；打开此开关可切换镜像源`
                  : !editingSource && activeMirror
                    ? `当前「${activeMirror.source_name}」镜像中，新源默认停用；打开此开关可直接切换`
                    : '全站 1:1 异步同步此源上下架与价格，同时停用其他源（支持单模型屏蔽与还原）'}
              </div>
            ) : null}

            {mirrorEnabled ? (
              <div style={{ marginTop: 9, display: 'flex', flexDirection: 'column', gap: 9 }}>
                {!wasMirrorOriginally &&
                editingSource &&
                editingSource.llm_key_verified !== 1 &&
                !(watchedAccountKey || '').trim() ? (
                  <div
                    style={{
                      padding: '6px 10px',
                      borderRadius: 6,
                      fontSize: 12,
                      color: ui.errText,
                      background: ui.errBg,
                      border: `1px solid ${ui.errBorder}`,
                    }}
                  >
                    调用密钥未就绪，请先点击上方「重置」或重填账户密钥
                  </div>
                ) : null}

                {!wasMirrorOriginally ? (
                  <div
                    style={{
                      padding: '6px 10px',
                      borderRadius: 6,
                      fontSize: 12,
                      lineHeight: 1.5,
                      color: switchingFromOtherMirror
                        ? isLight
                          ? '#b45309'
                          : '#fbbf24'
                        : ui.textSecondary,
                      background: switchingFromOtherMirror
                        ? isLight
                          ? 'rgba(217, 119, 6, 0.08)'
                          : 'rgba(245, 158, 11, 0.12)'
                        : isLight
                          ? 'rgba(79, 70, 229, 0.06)'
                          : 'rgba(99, 102, 241, 0.12)',
                    }}
                  >
                    {mirrorPreviewLoading ? (
                      <Space size={6}>
                        <Spin size="small" />
                        <span>评估影响范围...</span>
                      </Space>
                    ) : (
                      <>
                        {switchingFromOtherMirror && activeMirror
                          ? `将替换「${activeMirror.source_name}」成为全站镜像源（原快照保留） · `
                          : ''}
                        {editingSource && mirrorPreview
                          ? `软下架站内模型 ${mirrorPreview.local_listed_models_to_unlist} 个 · 停用其他源 ${mirrorPreview.other_enabled_sources_count} 个 · 关闭可还原`
                          : '软下架站内其他模型 · 停用其他源 · 后台异步同步，关闭可还原'}
                      </>
                    )}
                  </div>
                ) : null}

                <div
                  style={{
                    padding: '9px 11px',
                    borderRadius: 6,
                    background: isLight ? 'rgba(255,255,255,0.75)' : 'rgba(0,0,0,0.22)',
                    border: `1px solid ${ui.border}`,
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 9,
                  }}
                >
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 5 }}>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        flexWrap: 'wrap',
                      }}
                    >
                      <Text strong style={{ fontSize: 12 }}>
                        定价模式
                      </Text>
                      <Space size={6} wrap>
                        <Segmented
                          size="small"
                          value={mirrorPricingMode}
                          onChange={(val) => {
                            const next = val as 'sync' | 'add' | 'mul';
                            setMirrorPricingMode(next);
                            if (next === 'mul' && mirrorMarkupValue < 1) setMirrorMarkupValue(1.15);
                            if (next === 'add' && mirrorMarkupValue >= 1) setMirrorMarkupValue(0.1);
                          }}
                          options={[
                            { label: '价格同步', value: 'sync' },
                            { label: '加点 +', value: 'add' },
                            { label: '乘系数 ×', value: 'mul' },
                          ]}
                        />
                        {mirrorPricingMode !== 'sync' ? (
                          <InputNumber
                            size="small"
                            min={mirrorPricingMode === 'mul' ? 1 : 0}
                            max={100}
                            step={0.05}
                            precision={4}
                            value={mirrorMarkupValue}
                            onChange={(v) =>
                              setMirrorMarkupValue(
                                typeof v === 'number' ? v : mirrorPricingMode === 'mul' ? 1 : 0,
                              )
                            }
                            style={{ width: 88 }}
                          />
                        ) : null}
                      </Space>
                    </div>
                    <Text type="secondary" style={{ fontSize: 11.5 }}>
                      {mirrorPricingMode === 'sync'
                        ? '售价对齐源站公开价，底价对齐拿货价，自动防倒挂'
                        : mirrorPricingMode === 'add'
                          ? '拿货折扣 + 固定点数（内置防倒挂）'
                          : '拿货折扣 × 固定倍率（内置防倒挂）'}
                    </Text>
                  </div>

                  <div
                    style={{
                      display: 'grid',
                      gridTemplateColumns: isMobile ? '1fr' : '1fr auto',
                      gap: 10,
                      alignItems: 'center',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <Text strong style={{ fontSize: 12, whiteSpace: 'nowrap' }}>
                        同步频率
                      </Text>
                      <Select
                        size="small"
                        value={mirrorIntervalMinutes}
                        onChange={setMirrorIntervalMinutes}
                        options={MIRROR_SYNC_INTERVAL_OPTIONS}
                        style={{ flex: 1, maxWidth: 180 }}
                      />
                    </div>
                    <Tooltip title="自动对齐源站的模型名称、分类、Logo 与排序">
                      <Space size={6} style={{ cursor: 'help' }}>
                        <Text strong style={{ fontSize: 12 }}>
                          同步展示信息
                        </Text>
                        <Switch
                          size="small"
                          checked={mirrorSyncMetadata}
                          onChange={setMirrorSyncMetadata}
                        />
                      </Space>
                    </Tooltip>
                  </div>

                  {!wasMirrorOriginally ? (
                    <div
                      style={{
                        paddingTop: 7,
                        borderTop: `1px dashed ${ui.border}`,
                      }}
                    >
                      <Tooltip title="防止旧通配符或同名手工渠道抢占镜像流量；仅停用不删除，退出镜像可还原">
                        <Checkbox
                          checked={mirrorDisableManualChannels}
                          onChange={(e) => setMirrorDisableManualChannels(e.target.checked)}
                        >
                          <Text style={{ fontSize: 12 }}>
                            暂停其他活跃手工渠道（推荐
                            {mirrorPreview
                              ? ` · ${mirrorPreview.active_manual_channels_count} 个${
                                  mirrorPreview.wildcard_manual_channels_count > 0
                                    ? `，含 ${mirrorPreview.wildcard_manual_channels_count} 个 "*"`
                                    : ''
                                }`
                              : ''}
                            ）
                          </Text>
                        </Checkbox>
                      </Tooltip>
                    </div>
                  ) : null}
                </div>
              </div>
            ) : null}

            {wasMirrorOriginally && !mirrorEnabled ? (
              <div
                style={{
                  marginTop: 9,
                  padding: '9px 11px',
                  borderRadius: 6,
                  background: isLight ? 'rgba(255,255,255,0.75)' : 'rgba(0,0,0,0.22)',
                  border: `1px solid ${ui.border}`,
                }}
              >
                {mirrorPreviewLoading ? (
                  <Space size={6}>
                    <Spin size="small" />
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      读取恢复快照...
                    </Text>
                  </Space>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        flexWrap: 'wrap',
                      }}
                    >
                      <Text strong style={{ fontSize: 12 }}>
                        关闭方式
                      </Text>
                      <Segmented
                        size="small"
                        value={mirrorDisableMode}
                        onChange={(v) => setMirrorDisableMode(v as 'keep' | 'restore')}
                        options={[
                          { label: '保留现状', value: 'keep' },
                          {
                            label: '还原快照',
                            value: 'restore',
                            disabled: !mirrorPreview?.has_backup_snapshot,
                          },
                        ]}
                      />
                    </div>
                    <Text type="secondary" style={{ fontSize: 11.5 }}>
                      {mirrorDisableMode === 'restore' && mirrorPreview?.has_backup_snapshot
                        ? `后台异步恢复：原模型 ${mirrorPreview.backup_summary.unlisted_local_models} 个 · 原模型源 ${mirrorPreview.backup_summary.disabled_other_sources} 个 · 原手工渠道 ${mirrorPreview.backup_summary.disabled_manual_channels} 个`
                        : mirrorPreview?.has_backup_snapshot
                          ? '已同步模型留在架上转为手动管理，其他源解除锁定'
                          : '无历史清场快照，关闭后保留现状并解除其他源锁定'}
                    </Text>
                    {mirrorDisableMode === 'restore' && mirrorPreview?.has_backup_snapshot ? (
                      <Checkbox
                        checked={mirrorDisableUnlistModels}
                        onChange={(e) => setMirrorDisableUnlistModels(e.target.checked)}
                      >
                        <Text style={{ fontSize: 12 }}>同时下架镜像模型（推荐）</Text>
                      </Checkbox>
                    ) : null}
                  </div>
                )}
              </div>
            ) : null}
          </div>

          {/* 普通选品运营配置（严格互斥：仅非镜像、非待关闭、非镜像锁定态展示） */}
          {showNormalOpsSection ? (
            <>
              {(() => {
                const boundCount = editingSource
                  ? (editingSource.bound_count ?? editingSource.published_count ?? 0)
                  : 0;
                const syncedCount = editingSource ? (editingSource.price_sync_count ?? 0) : 0;
                const nonSyncCount = Math.max(0, boundCount - syncedCount);

                return (
                  <div
                    style={{
                      marginBottom: 12,
                      padding: '9px 12px',
                      borderRadius: 8,
                      background: watchedAutoPriceSync
                        ? isLight
                          ? 'rgba(22, 163, 74, 0.045)'
                          : 'rgba(34, 197, 94, 0.07)'
                        : isLight
                          ? 'rgba(0,0,0,0.025)'
                          : 'rgba(255,255,255,0.04)',
                      border: watchedAutoPriceSync
                        ? `1px solid ${ui.okBorder}`
                        : isLight
                          ? '1px solid rgba(0,0,0,0.08)'
                          : '1px solid rgba(255,255,255,0.09)',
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
                      <Space size={7} wrap>
                        <SyncOutlined
                          style={{
                            fontSize: 13,
                            color: watchedAutoPriceSync ? ui.okText : ui.textSecondary,
                          }}
                        />
                        <Text strong style={{ fontSize: 13 }}>
                          全源价格同步
                        </Text>
                        <Tag color={watchedAutoPriceSync ? 'success' : 'default'} style={{ margin: 0 }}>
                          {watchedAutoPriceSync ? '已开启' : '独立定价'}
                        </Tag>
                      </Space>
                      <Form.Item name="auto_price_sync" valuePropName="checked" noStyle>
                        <Switch
                          checkedChildren="开"
                          unCheckedChildren="关"
                          onChange={handleAutoPriceSyncToggle}
                        />
                      </Form.Item>
                    </div>
                    <div style={{ marginTop: 5, fontSize: 12, color: ui.textSecondary }}>
                      {watchedAutoPriceSync
                        ? editingSource && boundCount > 0 && nonSyncCount > 0
                          ? `售价对齐源站公开价、底价对齐拿货价（含防倒挂），保存后同步覆盖 ${nonSyncCount} 个已有模型`
                          : '售价对齐源站公开价、底价对齐拿货价，涨跌双向同步（已含防倒挂，无需单独倒挂护栏）'
                        : '按单模型独立定价，由下方「倒挂护栏」防亏'}
                    </div>
                  </div>
                );
              })()}

              <div
                style={{
                  display: 'grid',
                  gridTemplateColumns: isMobile
                    ? '1fr'
                    : watchedAutoPriceSync
                      ? '1fr 1fr'
                      : '1fr 1.2fr 1fr',
                  gap: isMobile ? 0 : 12,
                }}
              >
                <Form.Item
                  label="巡检频率"
                  name="auto_sync_interval_minutes"
                  style={{ marginBottom: 12 }}
                  extra={patrolRequired ? '自动同步/护栏须开启' : undefined}
                >
                  <Select
                    options={buildAutoSyncIntervalOptions(
                      editingSource?.auto_sync_interval_minutes,
                      patrolRequired,
                    )}
                  />
                </Form.Item>

                {!watchedAutoPriceSync ? (
                  <Form.Item
                    label="倒挂护栏"
                    name="price_guard_mode"
                    style={{ marginBottom: 12 }}
                  >
                    <Select
                      popupMatchSelectWidth={false}
                      onChange={handlePriceGuardModeChange}
                      options={[
                        { label: PRICE_GUARD_LABELS.warn, value: 'warn' },
                        { label: PRICE_GUARD_LABELS.auto_raise, value: 'auto_raise' },
                        { label: PRICE_GUARD_LABELS.auto_raise_both, value: 'auto_raise_both' },
                        { label: PRICE_GUARD_LABELS.auto_pause, value: 'auto_pause' },
                      ]}
                    />
                  </Form.Item>
                ) : null}

                <Form.Item
                  label="低余额熔断"
                  name="min_balance_pause"
                  style={{ marginBottom: 12 }}
                  extra="留空仅穿仓熔断"
                >
                  <InputNumber
                    min={0}
                    step={10}
                    precision={2}
                    prefix={pauseCurrencyPrefix}
                    placeholder="选填，如 10"
                    style={{ width: '100%' }}
                  />
                </Form.Item>
              </div>
            </>
          ) : null}

          {/* 通用底栏：普通模式显示「备注 + 排序 + 启用」；镜像/待关闭/锁定态合并「低余额熔断 + 排序 + 备注」，隐藏无效启用开关 */}
          {showNormalOpsSection ? (
            <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '1fr 100px 76px', gap: isMobile ? 0 : 12 }}>
              <Form.Item label="备注" name="remark" style={{ marginBottom: 4 }}>
                <Input placeholder="选填" maxLength={300} />
              </Form.Item>
              <Form.Item label="排序" name="sort_order" style={{ marginBottom: 4 }}>
                <InputNumber style={{ width: '100%' }} precision={0} />
              </Form.Item>
              <Form.Item
                label="启用"
                name="is_enabled"
                valuePropName="checked"
                style={{ marginBottom: 4 }}
              >
                <Switch checkedChildren="开" unCheckedChildren="关" />
              </Form.Item>
            </div>
          ) : (
            <div style={{ display: 'grid', gridTemplateColumns: isMobile ? '1fr' : '150px 96px 1fr', gap: isMobile ? 0 : 12 }}>
              <Form.Item
                label="低余额熔断"
                name="min_balance_pause"
                style={{ marginBottom: 4 }}
                extra="留空仅穿仓熔断"
              >
                <InputNumber
                  min={0}
                  step={10}
                  precision={2}
                  prefix={pauseCurrencyPrefix}
                  placeholder="选填"
                  style={{ width: '100%' }}
                />
              </Form.Item>
              <Form.Item label="排序" name="sort_order" style={{ marginBottom: 4 }}>
                <InputNumber style={{ width: '100%' }} precision={0} />
              </Form.Item>
              <Form.Item label="备注" name="remark" style={{ marginBottom: 4 }}>
                <Input placeholder="选填" maxLength={300} />
              </Form.Item>
            </div>
          )}
        </Form>

        {testError ? (
          <Alert
            type="error"
            showIcon
            title="连接测试失败"
            description={testError}
            style={{ marginTop: 8 }}
          />
        ) : null}

        {testResult ? (
          <Alert
            type={
              testResult.llm_verification &&
              (!testResult.llm_verification.supported ||
                !testResult.llm_verification.same_account ||
                !testResult.llm_verification.usable)
                ? 'error'
                : testResult.account_supported && !testResult.warning
                  ? 'success'
                  : 'warning'
            }
            showIcon
            style={{ marginTop: 8 }}
            title={`连接成功（${testResult.latency_ms} ms）· 可见运营模型 ${testResult.model_count} 个`}
            description={
              <Space vertical size={4} style={{ width: '100%', fontSize: 12.5 }}>
                {testResult.account ? (() => {
                  const testAcctSym = resolveCurrencySymbol(
                    testResult.account.currency_symbol,
                    testResult.account.currency,
                    siteCurrencySymbol,
                  );
                  return (
                  <>
                    <span>
                      上游站点：{testResult.account.site_name || testResult.origin} · 账户 ID：
                      <Text code>{testResult.account.uid || testResult.account.user_id || '--'}</Text>
                      {testResult.account.username ? ` (${testResult.account.username})` : ''}
                    </span>
                    <span>
                      可用余额：
                      <Text strong>
                        {formatMoney(
                          testResult.account.available_funds,
                          testAcctSym,
                        )}
                      </Text>{' '}
                      {testResult.account.currency || ''}
                      {testResult.account.cash_in_arrears ? (
                        <Tag color="error" style={{ margin: '0 0 0 6px' }}>
                          穿仓欠费
                        </Tag>
                      ) : null}
                      {testResult.account.level_name
                        ? ` · 等级：${testResult.account.level_name} (${formatDiscount(testResult.account.level_discount)})`
                        : ''}
                    </span>
                    {hasPositiveCreditLimit(testResult.account.credit_limit) ? (
                      <Space size={6} wrap align="center">
                        <Tag color="blue" style={{ margin: 0 }}>
                          信控额度{' '}
                          {formatMoney(
                            testResult.account.credit_limit,
                            testAcctSym,
                          )}
                          {testResult.account.currency ? ` ${testResult.account.currency}` : ''}
                        </Tag>
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          现金{' '}
                          {formatMoney(
                            testResult.account.balance,
                            testAcctSym,
                          )}{' '}
                          · 赠金{' '}
                          {formatMoney(
                            testResult.account.gift_balance,
                            testAcctSym,
                          )}
                        </Text>
                      </Space>
                    ) : null}
                  </>
                  );
                })() : (
                  <span>{testResult.warning}</span>
                )}
                {testResult.warning && testResult.account ? (
                  <Text type="warning" style={{ fontSize: 12 }}>
                    {testResult.warning}
                  </Text>
                ) : null}
                {testResult.domain_results && testResult.domain_results.length > 1 ? (
                  <div
                    style={{
                      marginTop: 4,
                      padding: '6px 8px',
                      borderRadius: 6,
                      background: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.04)',
                      border: `1px solid ${ui.border}`,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 4,
                    }}
                  >
                    <Text type="secondary" style={{ fontSize: 11.5, fontWeight: 500 }}>
                      多域名连通性检测（{testResult.domain_results.filter((d) => d.ok).length}/
                      {testResult.domain_results.length} 可用）：
                    </Text>
                    {testResult.domain_results.map((d, idx) => (
                      <div
                        key={`${d.origin}-${idx}`}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          flexWrap: 'wrap',
                          fontSize: 11.5,
                        }}
                      >
                        <Space size={6} wrap>
                          <Tag color={d.is_primary ? 'blue' : 'default'} style={{ margin: 0, fontSize: 10.5 }}>
                            {d.is_primary ? '主域名' : `备用 ${idx}`}
                          </Tag>
                          <Text code style={{ fontSize: 11 }}>
                            {d.origin}
                          </Text>
                        </Space>
                        <Space size={6} wrap>
                          {d.ok ? (
                            <Tag color="success" style={{ margin: 0, fontSize: 10.5 }}>
                              可用 · {d.latency_ms}ms
                            </Tag>
                          ) : (
                            <Tooltip title={d.error || '连接失败'}>
                              <Tag color="error" style={{ margin: 0, fontSize: 10.5 }}>
                                不可达
                              </Tag>
                            </Tooltip>
                          )}
                          {d.account_match === false ? (
                            <Tag color="warning" style={{ margin: 0, fontSize: 10.5 }}>
                              账号不一致
                            </Tag>
                          ) : null}
                        </Space>
                      </div>
                    ))}
                  </div>
                ) : null}
                {testResult.llm_verification ? (
                  testResult.llm_verification.supported &&
                  testResult.llm_verification.same_account &&
                  testResult.llm_verification.usable ? (
                    <Space size={6} wrap>
                      <Tag color="success" style={{ margin: 0 }}>
                        同账号调用密钥校验通过 ✓
                      </Tag>
                      <span>
                        令牌：{testResult.llm_verification.token?.name || '--'} (
                        {testResult.llm_verification.token?.key_masked || 'sk-***'})
                        {testResult.llm_verification.token?.allowed_models?.length
                          ? ` · 限 ${testResult.llm_verification.token.allowed_models.length} 个模型`
                          : ' · 全部模型可用'}
                      </span>
                    </Space>
                  ) : (
                    <Space size={6} wrap>
                      <Tag color="error" style={{ margin: 0 }}>
                        同账号调用密钥校验未通过
                      </Tag>
                      <Text type="danger">{testResult.llm_verification.reason || '校验失败'}</Text>
                    </Space>
                  )
                ) : null}
              </Space>
            }
          />
        ) : null}
      </Modal>
      {totpModal}
    </>

  );
};

export default SourceEditModal;
