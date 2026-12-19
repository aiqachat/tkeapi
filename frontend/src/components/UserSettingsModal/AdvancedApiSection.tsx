/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Button,
  DatePicker,
  Input,
  type InputRef,
  Select,
  Space,
  Tooltip,
} from 'antd';
import {
  CheckOutlined,
  CloseOutlined,
  CopyOutlined,
  DeleteOutlined,
  EditOutlined,
  ExclamationCircleOutlined,
  KeyOutlined,
  PlusOutlined,
  ReloadOutlined,
  SafetyCertificateOutlined,
} from '@ant-design/icons';
import { ArrowUpRight } from 'lucide-react';
import dayjs from 'dayjs';
import { useTranslation } from 'react-i18next';
import AppSwitch from '../AppSwitch';
import useAuthStore from '../../store/auth';
import { useThemeStore } from '../../store/theme';
import useUserSettingsModalStore from '../../store/userSettingsModal';
import { ActionPillButton } from './inlineSection';
import { USM_CONTROL_RADIUS } from './inlineSectionUtils';
import { copyToClipboard } from '../../utils/clipboard';
import request from '../../utils/request';
import {
  formatWallClock,
  parseApiTimeAsUtc,
  resolveSiteTimedisplay,
  shouldShowTimezoneSuffix,
} from '../../utils/timedisplay';

const COLLAPSE_DURATION_MS = 280;

const formatSiteOperationTime = (raw?: string | null): string => {
  const parsed = parseApiTimeAsUtc(raw);
  if (!parsed) return '-';
  const full = formatWallClock(resolveSiteTimedisplay(), parsed);
  return shouldShowTimezoneSuffix() ? full : full.replace(/\s*\([^)]+\)$/, '');
};

const isAccountKeyExpired = (raw?: string | null): boolean => {
  const parsed = parseApiTimeAsUtc(raw);
  return Boolean(parsed && dayjs(parsed).isBefore(dayjs()));
};

const extractApiError = (err: unknown, fallback: string): string => {
  const errObj = err as {
    response?: { data?: { error?: { message?: string }; message?: string } };
    message?: string;
  };
  return (
    errObj?.response?.data?.error?.message ||
    errObj?.response?.data?.message ||
    errObj?.message ||
    fallback
  );
};

interface AccountApiKeyRecord {
  id: number;
  user_id: string;
  name: string;
  key_prefix: string;
  key_masked: string;
  allowed_ips: string;
  is_active: number;
  expires_at?: string | null;
  last_used_at?: string | null;
  last_used_ip?: string;
  created_at: string;
  updated_at: string;
}

interface AdvancedApiStatusPayload {
  plugin_enabled: boolean;
  level_allowed: boolean;
  site_totp_enabled: boolean;
  user_totp_enabled: number;
  two_fa_satisfied: boolean;
  max_keys: number;
  keys: AccountApiKeyRecord[];
}

interface AdvancedApiPalette {
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  cardBg: string;
  cardBorder: string;
  rowDivider: string;
}

interface AdvancedApiSectionProps {
  palette: AdvancedApiPalette;
  isMobile?: boolean;
}

type ExpiryMode = 'never' | '7d' | '30d' | '90d' | '365d' | 'custom';

type ActiveInlinePanel =
  | { kind: 'create' }
  | { kind: 'edit'; id: number }
  | { kind: 'toggle_totp'; id: number; nextActive: boolean }
  | null;

interface KeyFormDraft {
  name: string;
  nameError: string;
  expiryMode: ExpiryMode;
  customExpiresAt: dayjs.Dayjs | null;
  expiryError: string;
  allowedIps: string;
  requireTotp: boolean;
  totpCode: string;
  totpError: string;
  formError: string;
  confirmingDelete: boolean;
}

interface PlainKeyBannerState {
  plainKey: string;
  name: string;
  open: boolean;
}

interface CopyFeedbackState {
  marker: string;
  ok: boolean;
}

const createEmptyDraft = (name = ''): KeyFormDraft => ({
  name,
  nameError: '',
  expiryMode: 'never',
  customExpiresAt: null,
  expiryError: '',
  allowedIps: '',
  requireTotp: false,
  totpCode: '',
  totpError: '',
  formError: '',
  confirmingDelete: false,
});

const createDraftFromRecord = (record: AccountApiKeyRecord): KeyFormDraft => {
  let customExpiresAt: dayjs.Dayjs | null = null;
  if (record.expires_at) {
    const siteWall = formatSiteOperationTime(record.expires_at);
    const datePart = siteWall !== '-' ? siteWall.slice(0, 10) : '';
    const pickerVal = datePart ? dayjs(datePart, 'YYYY-MM-DD') : dayjs(record.expires_at);
    customExpiresAt = pickerVal.isValid() ? pickerVal : null;
  }
  return {
    name: record.name,
    nameError: '',
    expiryMode: record.expires_at ? 'custom' : 'never',
    customExpiresAt,
    expiryError: '',
    allowedIps: record.allowed_ips || '',
    requireTotp: false,
    totpCode: '',
    totpError: '',
    formError: '',
    confirmingDelete: false,
  };
};

interface SmoothCollapseProps {
  open: boolean;
  onAfterClose?: () => void;
  autoScroll?: boolean;
  className?: string;
  children: React.ReactNode;
}

/**
 * 双帧挂载 + 延迟卸载折叠容器：
 * 展开时首帧以 0fr 挂载 DOM，次帧切至 1fr，确保全浏览器 100% 插值过渡；
 * 收起时保持 DOM 280ms 待动画结束后再卸载，彻底杜绝内容瞬闪与高度跳变。
 */
const SmoothCollapse: React.FC<SmoothCollapseProps> = ({
  open,
  onAfterClose,
  autoScroll = false,
  className,
  children,
}) => {
  const [mounted, setMounted] = useState(open);
  const [visualOpen, setVisualOpen] = useState(open);
  const bodyRef = useRef<HTMLDivElement | null>(null);
  const onAfterCloseRef = useRef(onAfterClose);

  useEffect(() => {
    onAfterCloseRef.current = onAfterClose;
  }, [onAfterClose]);

  if (open && !mounted) {
    setMounted(true);
  }
  if (!open && visualOpen) {
    setVisualOpen(false);
  }

  useEffect(() => {
    if (open) {
      let raf2 = 0;
      const raf1 = window.requestAnimationFrame(() => {
        raf2 = window.requestAnimationFrame(() => {
          setVisualOpen(true);
        });
      });
      const scrollTimer = autoScroll
        ? window.setTimeout(() => {
            bodyRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
          }, 220)
        : null;
      return () => {
        window.cancelAnimationFrame(raf1);
        if (raf2) window.cancelAnimationFrame(raf2);
        if (scrollTimer !== null) window.clearTimeout(scrollTimer);
      };
    }

    if (!mounted) return;
    const closeTimer = window.setTimeout(() => {
      setMounted(false);
      onAfterCloseRef.current?.();
    }, COLLAPSE_DURATION_MS);
    return () => window.clearTimeout(closeTimer);
  }, [open, mounted, autoScroll]);

  return (
    <div className={`usm-adv-collapse${visualOpen ? ' is-open' : ''}${className ? ` ${className}` : ''}`}>
      <div className="usm-adv-collapse-inner">
        {mounted ? (
          <div ref={bodyRef} className="usm-adv-collapse-body">
            {children}
          </div>
        ) : null}
      </div>
    </div>
  );
};

const AdvancedApiSection: React.FC<AdvancedApiSectionProps> = ({
  palette,
  isMobile = false,
}) => {
  const { t } = useTranslation();
  const { user } = useAuthStore();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { openUserSettingsModal } = useUserSettingsModalStore();

  const [loading, setLoading] = useState(true);
  const [loadFailed, setLoadFailed] = useState(false);
  const [statusData, setStatusData] = useState<AdvancedApiStatusPayload | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [togglingId, setTogglingId] = useState<number | null>(null);

  // 内联展开面板状态（全程零弹窗：新建、行内编辑、删除确认、2FA 核验均在卡片内平滑展开）
  const [activePanel, setActivePanel] = useState<ActiveInlinePanel>(null);
  const [rowModeMap, setRowModeMap] = useState<
    Record<number, { kind: 'edit' | 'toggle_totp'; nextActive?: boolean }>
  >({});
  // 按槽位隔离草稿（create / row-<id>），切换行或收起时旧面板保持自身画面平滑折叠，杜绝串影闪烁
  const [draftBySlot, setDraftBySlot] = useState<Record<string, KeyFormDraft>>({});
  const [toggleTotpByRow, setToggleTotpByRow] = useState<
    Record<number, { code: string; error: string }>
  >({});

  // 行级入场 / 删除退场 / 保存高亮反馈状态
  const [enteringIds, setEnteringIds] = useState<number[]>([]);
  const [removingIds, setRemovingIds] = useState<number[]>([]);
  const [flashIds, setFlashIds] = useState<Record<number, 'created' | 'saved'>>({});

  // 新建成功后的一次性明文内联展示区（独立平滑展开/收起）
  const [plainKeyBanner, setPlainKeyBanner] = useState<PlainKeyBannerState | null>(null);
  const [copyFeedback, setCopyFeedback] = useState<CopyFeedbackState | null>(null);

  const nameInputRef = useRef<InputRef | null>(null);
  const totpInputRef = useRef<InputRef | null>(null);
  const focusTimerRef = useRef<number | null>(null);
  const copyTimerRef = useRef<number | null>(null);
  const flashTimersRef = useRef<Record<number, number>>({});
  const removeTimersRef = useRef<Record<number, number>>({});
  const activePanelRef = useRef<ActiveInlinePanel>(null);

  useEffect(() => {
    activePanelRef.current = activePanel;
  }, [activePanel]);

  useEffect(() => {
    const flashTimers = flashTimersRef.current;
    const removeTimers = removeTimersRef.current;
    return () => {
      if (focusTimerRef.current !== null) window.clearTimeout(focusTimerRef.current);
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
      Object.values(flashTimers).forEach((timer) => window.clearTimeout(timer));
      Object.values(removeTimers).forEach((timer) => window.clearTimeout(timer));
    };
  }, []);

  // 新建行双帧触发入场展开动画
  useEffect(() => {
    if (enteringIds.length === 0) return;
    let raf2 = 0;
    const raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(() => {
        setEnteringIds([]);
      });
    });
    return () => {
      window.cancelAnimationFrame(raf1);
      if (raf2) window.cancelAnimationFrame(raf2);
    };
  }, [enteringIds]);

  const scheduleFocus = useCallback(
    (targetRef: React.RefObject<InputRef | null>, selectAll = false) => {
      if (focusTimerRef.current !== null) {
        window.clearTimeout(focusTimerRef.current);
      }
      focusTimerRef.current = window.setTimeout(() => {
        focusTimerRef.current = null;
        targetRef.current?.focus({
          preventScroll: true,
          ...(selectAll ? { cursor: 'all' } : {}),
        });
      }, 90);
    },
    [],
  );

  const triggerRowFlash = useCallback((id: number, kind: 'created' | 'saved') => {
    if (flashTimersRef.current[id]) {
      window.clearTimeout(flashTimersRef.current[id]);
    }
    setFlashIds((prev) => ({ ...prev, [id]: kind }));
    flashTimersRef.current[id] = window.setTimeout(() => {
      delete flashTimersRef.current[id];
      setFlashIds((prev) => {
        if (!(id in prev)) return prev;
        const next = { ...prev };
        delete next[id];
        return next;
      });
    }, 2000);
  }, []);

  const loadStatus = useCallback(async (opts?: { silent?: boolean }) => {
    if (!opts?.silent) {
      setLoading(true);
      setLoadFailed(false);
    }
    try {
      const res = (await request.get('/plugins/site-advanced-api/keys', {
        skipErrorHandler: true,
      } as Record<string, unknown>)) as unknown as AdvancedApiStatusPayload | null;
      if (res) {
        setStatusData(res);
        setLoadFailed(false);
      }
    } catch {
      if (!opts?.silent) {
        setLoadFailed(true);
      }
    } finally {
      if (!opts?.silent) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    request
      .get('/plugins/site-advanced-api/keys', {
        skipErrorHandler: true,
      } as Record<string, unknown>)
      .then((res) => {
        if (!cancelled && res) {
          setStatusData(res as unknown as AdvancedApiStatusPayload);
          setLoadFailed(false);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setLoadFailed(true);
        }
      })
      .finally(() => {
        if (!cancelled) {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [user?.totp_enabled]);

  const twoFaSatisfied = statusData?.two_fa_satisfied ?? true;
  const siteTotpEnabled = statusData?.site_totp_enabled ?? false;
  const userTotpEnabled = statusData?.user_totp_enabled ?? Number(user?.totp_enabled || 0);
  const keys = statusData?.keys ?? [];
  const maxKeys = statusData?.max_keys ?? 0;
  const isAtKeyLimit = maxKeys > 0 && keys.length >= maxKeys;

  const inlinePanelBg = isLight ? '#fafafa' : 'rgba(255, 255, 255, 0.025)';
  const codeBg = isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.06)';
  const codeBorder = isLight ? '#e4e4e7' : 'rgba(255, 255, 255, 0.1)';
  const dangerText = isLight ? '#dc2626' : '#f87171';
  const dangerBg = isLight ? 'rgba(220, 38, 38, 0.05)' : 'rgba(248, 113, 113, 0.09)';
  const dangerBorder = isLight ? 'rgba(220, 38, 38, 0.22)' : 'rgba(248, 113, 113, 0.26)';
  const successText = isLight ? '#15803d' : '#4ade80';
  const advancedApiBaseUrl =
    typeof window !== 'undefined' ? window.location.origin : '';

  const patchDraft = useCallback((slotKey: string, patch: Partial<KeyFormDraft>) => {
    setDraftBySlot((prev) => ({
      ...prev,
      [slotKey]: { ...(prev[slotKey] ?? createEmptyDraft()), ...patch },
    }));
  }, []);

  const cleanupSlotAfterClose = useCallback((slotKey: string) => {
    const cur = activePanelRef.current;
    const curSlot = !cur ? null : cur.kind === 'create' ? 'create' : `row-${cur.id}`;
    if (curSlot === slotKey) return;
    setDraftBySlot((prev) => {
      if (!(slotKey in prev)) return prev;
      const next = { ...prev };
      delete next[slotKey];
      return next;
    });
    if (slotKey.startsWith('row-')) {
      const rowId = Number(slotKey.slice(4));
      if (!Number.isNaN(rowId)) {
        setToggleTotpByRow((prev) => {
          if (!(rowId in prev)) return prev;
          const next = { ...prev };
          delete next[rowId];
          return next;
        });
      }
    }
  }, []);

  const closeInlinePanel = useCallback(() => {
    if (submitting || togglingId !== null) return;
    setActivePanel(null);
  }, [submitting, togglingId]);

  const handleCopyText = async (text: string, marker: string) => {
    const ok = await copyToClipboard(text);
    setCopyFeedback({ marker, ok });
    if (copyTimerRef.current !== null) {
      window.clearTimeout(copyTimerRef.current);
    }
    copyTimerRef.current = window.setTimeout(() => {
      copyTimerRef.current = null;
      setCopyFeedback((prev) => (prev?.marker === marker ? null : prev));
    }, 1800);
  };

  const buildDefaultKeyName = () => {
    const prefix = 'account-key';
    const existing = new Set(keys.map((k) => k.name.trim()));
    let seq = keys.length + 1;
    let candidate = `${prefix}-${seq}`;
    while (existing.has(candidate)) {
      seq += 1;
      candidate = `${prefix}-${seq}`;
    }
    return candidate;
  };

  const toggleCreatePanel = () => {
    if (submitting || togglingId !== null) return;
    if (activePanel?.kind === 'create') {
      setActivePanel(null);
      return;
    }
    setDraftBySlot((prev) => ({
      ...prev,
      create: createEmptyDraft(buildDefaultKeyName()),
    }));
    setActivePanel({ kind: 'create' });
    scheduleFocus(nameInputRef, true);
  };

  const toggleEditPanel = (record: AccountApiKeyRecord) => {
    if (submitting || togglingId !== null || removingIds.includes(record.id)) return;
    if (activePanel !== null && activePanel.kind !== 'create' && activePanel.id === record.id) {
      setActivePanel(null);
      return;
    }
    const slotKey = `row-${record.id}`;
    setDraftBySlot((prev) => ({
      ...prev,
      [slotKey]: createDraftFromRecord(record),
    }));
    setRowModeMap((prev) => ({
      ...prev,
      [record.id]: { kind: 'edit' },
    }));
    setActivePanel({ kind: 'edit', id: record.id });
    scheduleFocus(nameInputRef, false);
  };

  const resolvePayloadExpiry = (draft: KeyFormDraft, isEditing: boolean) => {
    if (draft.expiryMode === 'never') {
      return { expires_at: isEditing ? '' : undefined, expire_days: undefined };
    }
    if (draft.expiryMode === 'custom') {
      if (!draft.customExpiresAt) {
        return { error: t('advanced_api.select_expiry_date', '请选择自定义过期时间') };
      }
      return { expires_at: draft.customExpiresAt.format('YYYY-MM-DD'), expire_days: undefined };
    }
    const dayMap: Record<string, number> = { '7d': 7, '30d': 30, '90d': 90, '365d': 365 };
    return { expires_at: undefined, expire_days: dayMap[draft.expiryMode] };
  };

  const handleSubmitForm = async (slotKey: string, editingId?: number) => {
    if (submitting || togglingId !== null) return;
    const draft = draftBySlot[slotKey] ?? createEmptyDraft();
    const trimmedName = draft.name.trim();
    if (!trimmedName) {
      patchDraft(slotKey, {
        nameError: t('advanced_api.key_name_required', '请输入密钥名称'),
        formError: '',
      });
      scheduleFocus(nameInputRef, false);
      return;
    }
    if (trimmedName.length > 48) {
      patchDraft(slotKey, {
        nameError: t('advanced_api.key_name_max', '名称最多 48 个字符'),
        formError: '',
      });
      scheduleFocus(nameInputRef, false);
      return;
    }

    const expiryResolved = resolvePayloadExpiry(draft, Boolean(editingId));
    if ('error' in expiryResolved && expiryResolved.error) {
      patchDraft(slotKey, {
        nameError: '',
        expiryError: expiryResolved.error,
        formError: '',
      });
      return;
    }

    if (draft.requireTotp && !draft.totpCode.trim()) {
      patchDraft(slotKey, {
        nameError: '',
        expiryError: '',
        totpError: t('auth.totp_action_prompt', '请输入 6 位两步验证动态口令或备用恢复代码：'),
        formError: '',
      });
      scheduleFocus(totpInputRef, false);
      return;
    }

    patchDraft(slotKey, {
      nameError: '',
      expiryError: '',
      totpError: '',
      formError: '',
    });

    setSubmitting(true);
    try {
      const payload = {
        name: trimmedName,
        allowed_ips: draft.allowedIps.trim(),
        expires_at: expiryResolved.expires_at,
        expire_days: expiryResolved.expire_days,
        totp_code: draft.totpCode.trim() || undefined,
      };

      if (editingId) {
        const updated = (await request.put(
          `/plugins/site-advanced-api/keys/${editingId}`,
          payload,
          { skipErrorHandler: true } as Record<string, unknown>,
        )) as unknown as AccountApiKeyRecord | null;
        if (updated?.id) {
          setStatusData((prev) =>
            prev
              ? {
                  ...prev,
                  keys: prev.keys.map((k) => (k.id === updated.id ? updated : k)),
                }
              : prev,
          );
        } else {
          void loadStatus({ silent: true });
        }
        setActivePanel(null);
        triggerRowFlash(editingId, 'saved');
      } else {
        const res = (await request.post(
          '/plugins/site-advanced-api/keys',
          payload,
          { skipErrorHandler: true } as Record<string, unknown>,
        )) as unknown as { key?: AccountApiKeyRecord; plain_key?: string } | null;

        setActivePanel(null);
        if (res?.key) {
          const createdKey = res.key;
          setEnteringIds((prev) => (prev.includes(createdKey.id) ? prev : [...prev, createdKey.id]));
          setStatusData((prev) =>
            prev
              ? {
                  ...prev,
                  keys: [createdKey, ...prev.keys.filter((k) => k.id !== createdKey.id)],
                }
              : prev,
          );
          triggerRowFlash(createdKey.id, 'created');
        } else {
          void loadStatus({ silent: true });
        }
        if (res?.plain_key) {
          setPlainKeyBanner({
            plainKey: res.plain_key,
            name: res.key?.name || trimmedName,
            open: true,
          });
        }
      }
    } catch (err: unknown) {
      const rawMsg = extractApiError(err, t('common.action_failed', '操作失败'));
      if (rawMsg.startsWith('ACTION_REQUIRE_TOTP:')) {
        patchDraft(slotKey, {
          requireTotp: true,
          totpError: '',
          formError: '',
        });
        scheduleFocus(totpInputRef, false);
      } else if (rawMsg.startsWith('REQUIRE_TOTP_BIND:')) {
        setActivePanel(null);
        await loadStatus({ silent: true });
      } else if (draft.requireTotp && /totp|口令|验证|恢复码|code/i.test(rawMsg)) {
        patchDraft(slotKey, { totpError: rawMsg, formError: '' });
        scheduleFocus(totpInputRef, true);
      } else {
        patchDraft(slotKey, { formError: rawMsg });
        if (!editingId) {
          void loadStatus({ silent: true });
        }
      }
    } finally {
      setSubmitting(false);
    }
  };

  const handleToggleKeyActive = async (
    record: AccountApiKeyRecord,
    nextActive: boolean,
    extraTotpCode?: string,
  ) => {
    if (submitting || togglingId !== null) return;
    if (extraTotpCode !== undefined && !extraTotpCode.trim()) {
      setToggleTotpByRow((prev) => ({
        ...prev,
        [record.id]: {
          code: prev[record.id]?.code ?? '',
          error: t('auth.totp_action_prompt', '请输入 6 位两步验证动态口令或备用恢复代码：'),
        },
      }));
      scheduleFocus(totpInputRef, false);
      return;
    }

    const slotKey = `row-${record.id}`;
    if (extraTotpCode !== undefined) {
      setToggleTotpByRow((prev) => ({
        ...prev,
        [record.id]: { code: extraTotpCode, error: '' },
      }));
    } else {
      patchDraft(slotKey, { formError: '' });
    }

    setTogglingId(record.id);
    try {
      const updated = (await request.put(
        `/plugins/site-advanced-api/keys/${record.id}`,
        {
          is_active: nextActive ? 1 : 0,
          totp_code: extraTotpCode?.trim() || undefined,
        },
        { skipErrorHandler: true } as Record<string, unknown>,
      )) as unknown as AccountApiKeyRecord | null;

      setStatusData((prev) =>
        prev
          ? {
              ...prev,
              keys: prev.keys.map((k) =>
                k.id === record.id
                  ? updated?.id
                    ? updated
                    : { ...k, is_active: nextActive ? 1 : 0 }
                  : k,
              ),
            }
          : prev,
      );

      if (activePanelRef.current?.kind === 'toggle_totp' && activePanelRef.current.id === record.id) {
        setActivePanel(null);
      }
    } catch (err: unknown) {
      const rawMsg = extractApiError(
        err,
        t('advanced_api.toggle_status_failed', '状态修改失败'),
      );
      if (rawMsg.startsWith('ACTION_REQUIRE_TOTP:')) {
        setToggleTotpByRow((prev) => ({
          ...prev,
          [record.id]: { code: '', error: '' },
        }));
        setRowModeMap((prev) => ({
          ...prev,
          [record.id]: { kind: 'toggle_totp', nextActive },
        }));
        setActivePanel({ kind: 'toggle_totp', id: record.id, nextActive });
        scheduleFocus(totpInputRef, false);
      } else if (rawMsg.startsWith('REQUIRE_TOTP_BIND:')) {
        setActivePanel(null);
        await loadStatus({ silent: true });
      } else if (extraTotpCode !== undefined) {
        setToggleTotpByRow((prev) => ({
          ...prev,
          [record.id]: { code: prev[record.id]?.code ?? '', error: rawMsg },
        }));
        scheduleFocus(totpInputRef, true);
      } else {
        patchDraft(slotKey, { formError: rawMsg });
      }
    } finally {
      setTogglingId(null);
    }
  };

  const handleDeleteKey = async (id: number) => {
    if (submitting || togglingId !== null) return;
    const slotKey = `row-${id}`;
    patchDraft(slotKey, { formError: '' });
    setSubmitting(true);
    try {
      await request.delete(`/plugins/site-advanced-api/keys/${id}`, {
        skipErrorHandler: true,
      } as Record<string, unknown>);

      // 先触发整行平滑折叠退场动画，280ms 后从数据移除，消除生硬跳变
      setRemovingIds((prev) => (prev.includes(id) ? prev : [...prev, id]));
      removeTimersRef.current[id] = window.setTimeout(() => {
        delete removeTimersRef.current[id];
        setStatusData((prev) =>
          prev
            ? {
                ...prev,
                keys: prev.keys.filter((k) => k.id !== id),
              }
            : prev,
        );
        setRemovingIds((prev) => prev.filter((item) => item !== id));
        setActivePanel((prev) =>
          prev && prev.kind !== 'create' && prev.id === id ? null : prev,
        );
        setDraftBySlot((prev) => {
          if (!(slotKey in prev)) return prev;
          const next = { ...prev };
          delete next[slotKey];
          return next;
        });
      }, COLLAPSE_DURATION_MS);
    } catch (err: unknown) {
      patchDraft(slotKey, {
        formError: extractApiError(err, t('common.action_failed', '操作失败')),
      });
    } finally {
      setSubmitting(false);
    }
  };

  const handleGoBind2FA = () => {
    openUserSettingsModal({
      tab: 'account',
      securityAction: userTotpEnabled === 2 ? undefined : 'setup_totp',
    });
  };

  const handlePanelKeyDown = (
    e: React.KeyboardEvent,
    slotKey: string,
    confirmingDelete?: boolean,
  ) => {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    if (submitting || togglingId !== null) return;
    if (confirmingDelete) {
      patchDraft(slotKey, { confirmingDelete: false, formError: '' });
      return;
    }
    setActivePanel(null);
  };

  const renderInlineErrorBanner = (errorText: string) => (
    <SmoothCollapse open={Boolean(errorText)}>
      <div style={{ paddingTop: 10 }}>
        <div
          role="alert"
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 7,
            padding: '8px 11px',
            borderRadius: 8,
            background: dangerBg,
            border: `1px solid ${dangerBorder}`,
            color: dangerText,
            fontSize: 12,
            lineHeight: 1.45,
          }}
        >
          <ExclamationCircleOutlined style={{ fontSize: 13, flexShrink: 0 }} />
          <span style={{ wordBreak: 'break-word' }}>{errorText}</span>
        </div>
      </div>
    </SmoothCollapse>
  );

  const renderKeyFormFields = (
    slotKey: string,
    isSlotActive: boolean,
    editingRecord?: AccountApiKeyRecord,
  ) => {
    const editingId = editingRecord?.id;
    const draft = draftBySlot[slotKey] ?? createEmptyDraft();
    const isRowToggling = Boolean(editingId && togglingId === editingId);
    const isBusy = submitting || isRowToggling;

    return (
      <form
        className="usm-inline-form"
        onKeyDown={(e) => handlePanelKeyDown(e, slotKey, draft.confirmingDelete)}
        onSubmit={(e) => {
          e.preventDefault();
          void handleSubmitForm(slotKey, editingId);
        }}
        style={{ display: 'flex', flexDirection: 'column' }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 12,
          }}
        >
          <div style={{ fontSize: 13, fontWeight: 600, color: palette.textPrimary }}>
            {editingId
              ? t('advanced_api.edit_key_title', '编辑账户权限密钥')
              : t('advanced_api.create_key_title', '创建账户权限密钥')}
          </div>
          {editingRecord ? (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
              <span
                style={{
                  fontSize: 12,
                  color: editingRecord.is_active === 1 ? palette.textPrimary : palette.textMuted,
                  transition: 'color 0.2s ease',
                }}
              >
                {editingRecord.is_active === 1
                  ? t('common.enabled', '已启用')
                  : t('common.disabled', '已停用')}
              </span>
              <AppSwitch
                checked={editingRecord.is_active === 1}
                loading={isRowToggling}
                disabled={submitting || (!twoFaSatisfied && editingRecord.is_active !== 1)}
                onChange={(checked) => void handleToggleKeyActive(editingRecord, checked)}
              />
            </div>
          ) : null}
        </div>

        <div
          style={{
            display: 'grid',
            gridTemplateColumns: isMobile ? '1fr' : 'minmax(0, 1.2fr) minmax(0, 1fr)',
            gap: 12,
            marginTop: 12,
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column' }}>
            <label style={{ fontSize: 12, color: palette.textSecondary, marginBottom: 5 }}>
              {t('advanced_api.key_name', '密钥名称')}
            </label>
            <Input
              ref={isSlotActive ? nameInputRef : undefined}
              value={draft.name}
              maxLength={48}
              disabled={isBusy}
              status={draft.nameError ? 'error' : undefined}
              onChange={(e) =>
                patchDraft(slotKey, {
                  name: e.target.value,
                  ...(draft.nameError ? { nameError: '' } : {}),
                  ...(draft.formError ? { formError: '' } : {}),
                })
              }
              placeholder={t('advanced_api.key_name_placeholder', '例如：CI/CD 自动发布脚本')}
            />
            <SmoothCollapse open={Boolean(draft.nameError)}>
              <span style={{ display: 'block', fontSize: 11.5, color: dangerText, paddingTop: 4 }}>
                {draft.nameError}
              </span>
            </SmoothCollapse>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column' }}>
            <label style={{ fontSize: 12, color: palette.textSecondary, marginBottom: 5 }}>
              {t('advanced_api.expiry', '有效期')}
            </label>
            <Select<ExpiryMode>
              value={draft.expiryMode}
              disabled={isBusy}
              onChange={(val) =>
                patchDraft(slotKey, {
                  expiryMode: val,
                  expiryError: '',
                  ...(draft.formError ? { formError: '' } : {}),
                })
              }
              options={[
                { value: 'never', label: t('advanced_api.permanent', '长期有效') },
                { value: '7d', label: t('advanced_api.days_7', '7 天') },
                { value: '30d', label: t('advanced_api.days_30', '30 天') },
                { value: '90d', label: t('advanced_api.days_90', '90 天') },
                { value: '365d', label: t('advanced_api.days_365', '365 天') },
                { value: 'custom', label: t('advanced_api.custom_date', '自定义日期') },
              ]}
            />
          </div>
        </div>

        <SmoothCollapse open={draft.expiryMode === 'custom'}>
          <div style={{ display: 'flex', flexDirection: 'column', paddingTop: 12 }}>
            <label style={{ fontSize: 12, color: palette.textSecondary, marginBottom: 5 }}>
              {t('advanced_api.expiry_date', '到期日期')}
            </label>
            <DatePicker
              className="w-full"
              disabled={isBusy}
              status={draft.expiryError ? 'error' : undefined}
              value={draft.customExpiresAt}
              disabledDate={(cur) => Boolean(cur && cur.isBefore(dayjs().startOf('day')))}
              onChange={(val) =>
                patchDraft(slotKey, {
                  customExpiresAt: val,
                  expiryError: '',
                  ...(draft.formError ? { formError: '' } : {}),
                })
              }
            />
            <SmoothCollapse open={Boolean(draft.expiryError)}>
              <span style={{ display: 'block', fontSize: 11.5, color: dangerText, paddingTop: 4 }}>
                {draft.expiryError}
              </span>
            </SmoothCollapse>
          </div>
        </SmoothCollapse>

        <div style={{ display: 'flex', flexDirection: 'column', marginTop: 12 }}>
          <label style={{ fontSize: 12, color: palette.textSecondary, marginBottom: 5 }}>
            {t('advanced_api.allowed_ips', 'IP 白名单（可选，逗号分隔，留空不限制）')}
          </label>
          <Input
            value={draft.allowedIps}
            disabled={isBusy}
            onChange={(e) =>
              patchDraft(slotKey, {
                allowedIps: e.target.value,
                ...(draft.formError ? { formError: '' } : {}),
              })
            }
            placeholder="203.0.113.10, 198.51.100.2"
          />
        </div>

        <SmoothCollapse open={draft.requireTotp}>
          <div style={{ display: 'flex', flexDirection: 'column', paddingTop: 12 }}>
            <label style={{ fontSize: 12, color: palette.textSecondary, marginBottom: 5 }}>
              {t('auth.totp_action_prompt', '请输入 6 位两步验证动态口令或备用恢复代码：')}
            </label>
            <Input
              ref={isSlotActive && draft.requireTotp ? totpInputRef : undefined}
              value={draft.totpCode}
              disabled={isBusy}
              status={draft.totpError ? 'error' : undefined}
              onChange={(e) =>
                patchDraft(slotKey, {
                  totpCode: e.target.value.replace(/\s+/g, ''),
                  ...(draft.totpError ? { totpError: '' } : {}),
                  ...(draft.formError ? { formError: '' } : {}),
                })
              }
              placeholder="000000"
              maxLength={16}
              autoComplete="one-time-code"
            />
            <SmoothCollapse open={Boolean(draft.totpError)}>
              <span style={{ display: 'block', fontSize: 11.5, color: dangerText, paddingTop: 4 }}>
                {draft.totpError}
              </span>
            </SmoothCollapse>
          </div>
        </SmoothCollapse>

        {renderInlineErrorBanner(draft.formError)}

        {/* 删除二次确认区与常规底部按钮栏之间双向平滑切换，无高度跳变 */}
        <div style={{ marginTop: 14 }}>
          {editingId ? (
            <SmoothCollapse open={draft.confirmingDelete}>
              <div
                style={{
                  display: 'flex',
                  alignItems: isMobile ? 'flex-start' : 'center',
                  flexDirection: isMobile ? 'column' : 'row',
                  justifyContent: 'space-between',
                  gap: 10,
                  padding: '10px 12px',
                  borderRadius: 8,
                  background: dangerBg,
                  border: `1px solid ${dangerBorder}`,
                }}
              >
                <span style={{ fontSize: 12.5, color: dangerText, lineHeight: 1.5 }}>
                  {t(
                    'advanced_api.delete_confirm',
                    '确认销毁该账户密钥？销毁后立即失效且不可恢复。',
                  )}
                </span>
                <Space size={8} style={{ flexShrink: 0 }}>
                  <Button
                    onClick={() => patchDraft(slotKey, { confirmingDelete: false, formError: '' })}
                    disabled={isBusy}
                  >
                    {t('common.cancel', '取消')}
                  </Button>
                  <Button
                    type="primary"
                    danger
                    loading={submitting}
                    disabled={isRowToggling}
                    onClick={() => void handleDeleteKey(editingId)}
                  >
                    {t('common.confirm', '确认')}
                  </Button>
                </Space>
              </div>
            </SmoothCollapse>
          ) : null}

          <SmoothCollapse open={!editingId || !draft.confirmingDelete}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: editingId ? 'space-between' : 'flex-end',
                gap: 8,
                flexWrap: 'wrap',
              }}
            >
              {editingId ? (
                <ActionPillButton
                  danger
                  icon={<DeleteOutlined style={{ fontSize: 12.5 }} />}
                  label={t('common.delete', '删除')}
                  disabled={isBusy}
                  onClick={() => patchDraft(slotKey, { confirmingDelete: true, formError: '' })}
                />
              ) : null}
              <Space size={8}>
                <Button onClick={closeInlinePanel} disabled={isBusy}>
                  {t('common.cancel', '取消')}
                </Button>
                <Button
                  type="primary"
                  htmlType="submit"
                  loading={submitting}
                  disabled={isRowToggling}
                >
                  {t('common.save', '保存')}
                </Button>
              </Space>
            </div>
          </SmoothCollapse>
        </div>
      </form>
    );
  };

  const baseUrlCopyState = copyFeedback?.marker === 'base-url' ? copyFeedback : null;
  const plainKeyCopyState = copyFeedback?.marker === 'plain_key' ? copyFeedback : null;

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        width: '100%',
        marginTop: isMobile ? 14 : 22,
      }}
    >
      <style>{`
        .usm-adv-collapse {
          display: grid;
          grid-template-rows: 0fr;
          opacity: 0;
          pointer-events: none;
          transition:
            grid-template-rows 0.24s cubic-bezier(0.22, 1, 0.36, 1),
            opacity 0.17s ease;
        }
        .usm-adv-collapse.is-open {
          grid-template-rows: 1fr;
          opacity: 1;
          pointer-events: auto;
          transition:
            grid-template-rows 0.28s cubic-bezier(0.22, 1, 0.36, 1),
            opacity 0.22s ease 0.03s;
        }
        .usm-adv-collapse-inner {
          overflow: hidden;
          min-height: 0;
          min-width: 0;
        }
        .usm-adv-collapse-body {
          transform: translateY(-5px);
          transition: transform 0.26s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .usm-adv-collapse.is-open > .usm-adv-collapse-inner > .usm-adv-collapse-body {
          transform: translateY(0);
        }
        .usm-adv-row-shell {
          display: grid;
          grid-template-rows: 1fr;
          opacity: 1;
          transform: translateY(0);
          transition:
            grid-template-rows 0.28s cubic-bezier(0.22, 1, 0.36, 1),
            opacity 0.2s ease,
            transform 0.26s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .usm-adv-row-shell.is-entering,
        .usm-adv-row-shell.is-removing {
          grid-template-rows: 0fr;
          opacity: 0;
          transform: translateY(-4px);
          pointer-events: none;
        }
        .usm-adv-row-inner {
          overflow: hidden;
          min-height: 0;
          min-width: 0;
        }
        .usm-adv-row-header {
          transition: background-color 0.18s ease;
        }
        .usm-adv-row-header:hover {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.018)' : 'rgba(255, 255, 255, 0.025)'};
        }
        .usm-adv-row-header.is-editing {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.028)' : 'rgba(255, 255, 255, 0.035)'};
        }
        @keyframes usmAdvRowFlash {
          0% {
            background-color: ${isLight ? 'rgba(24, 24, 27, 0.075)' : 'rgba(255, 255, 255, 0.095)'};
          }
          100% {
            background-color: transparent;
          }
        }
        .usm-adv-row-header.is-flash {
          animation: usmAdvRowFlash 1.5s cubic-bezier(0.22, 1, 0.36, 1);
        }
        @keyframes usmAdvFadeIn {
          from {
            opacity: 0;
            transform: translateY(4px);
          }
          to {
            opacity: 1;
            transform: translateY(0);
          }
        }
        .usm-adv-fade-in {
          animation: usmAdvFadeIn 0.22s cubic-bezier(0.22, 1, 0.36, 1);
        }
        @keyframes usmAdvPop {
          0% {
            opacity: 0;
            transform: scale(0.75);
          }
          100% {
            opacity: 1;
            transform: scale(1);
          }
        }
        .usm-adv-pop {
          display: inline-flex;
          align-items: center;
          animation: usmAdvPop 0.2s cubic-bezier(0.22, 1, 0.36, 1);
        }
        @keyframes usmAdvPulse {
          0%, 100% {
            opacity: 0.45;
          }
          50% {
            opacity: 0.9;
          }
        }
        .usm-adv-skeleton-bar {
          border-radius: 6px;
          background: ${isLight ? 'rgba(24, 24, 27, 0.08)' : 'rgba(255, 255, 255, 0.08)'};
          animation: usmAdvPulse 1.35s ease-in-out infinite;
        }
        .usm-adv-status-badge {
          transition:
            background-color 0.2s ease,
            border-color 0.2s ease,
            color 0.2s ease;
        }
        .usm-adv-copy-code {
          cursor: pointer;
          transition: border-color 0.16s ease, background-color 0.16s ease;
        }
        .usm-adv-copy-code:hover {
          border-color: ${isLight ? '#a1a1aa' : 'rgba(255, 255, 255, 0.26)'} !important;
        }
        @media (prefers-reduced-motion: reduce) {
          .usm-adv-collapse,
          .usm-adv-collapse.is-open,
          .usm-adv-collapse-body,
          .usm-adv-row-shell,
          .usm-adv-row-header,
          .usm-adv-fade-in,
          .usm-adv-pop,
          .usm-adv-skeleton-bar,
          .usm-adv-status-badge {
            transition: none !important;
            animation: none !important;
          }
        }
      `}</style>

      {/* 高级接口请求地址 */}
      <div
        className="usm-adv-fade-in"
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 10,
          flexWrap: 'wrap',
          padding: '10px 14px',
          borderRadius: USM_CONTROL_RADIUS,
          background: palette.cardBg,
          border: `1px solid ${palette.cardBorder}`,
        }}
      >
        <span
          style={{
            fontSize: 12.5,
            fontWeight: 500,
            color: palette.textSecondary,
            whiteSpace: 'nowrap',
            flexShrink: 0,
          }}
        >
          {t('advanced_api.request_base_url', '高级接口请求地址')}
        </span>
        <div
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            minWidth: 0,
          }}
        >
          <code
            className="usm-adv-copy-code"
            onClick={() => void handleCopyText(advancedApiBaseUrl, 'base-url')}
            title={t('common.copy', '复制')}
            style={{
              padding: '3px 8px',
              borderRadius: 6,
              background: codeBg,
              border: `1px solid ${codeBorder}`,
              color: palette.textPrimary,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
              fontSize: 12.5,
              lineHeight: 1.4,
              wordBreak: 'break-all',
            }}
          >
            {advancedApiBaseUrl}
          </code>
          <Tooltip
            title={
              baseUrlCopyState
                ? baseUrlCopyState.ok
                  ? t('common.copied', '已复制')
                  : t('common.copy_failed', '复制失败')
                : t('common.copy', '复制')
            }
          >
            <Button
              type="text"
              size="small"
              aria-label={t('common.copy', '复制')}
              icon={
                <span key={baseUrlCopyState ? (baseUrlCopyState.ok ? 'ok' : 'err') : 'idle'} className="usm-adv-pop">
                  {baseUrlCopyState ? (
                    baseUrlCopyState.ok ? (
                      <CheckOutlined />
                    ) : (
                      <CloseOutlined />
                    )
                  ) : (
                    <CopyOutlined />
                  )}
                </span>
              }
              onClick={() => void handleCopyText(advancedApiBaseUrl, 'base-url')}
              style={{
                color: baseUrlCopyState
                  ? baseUrlCopyState.ok
                    ? successText
                    : dangerText
                  : palette.textSecondary,
                flexShrink: 0,
                transition: 'color 0.18s ease',
              }}
            />
          </Tooltip>
        </div>
      </div>

      {/* 站点开启 2FA 时的状态指引卡（数据就绪后平滑展开，避免生硬顶跳） */}
      <SmoothCollapse open={Boolean(statusData && siteTotpEnabled && !twoFaSatisfied)}>
        <div style={{ paddingTop: 18 }}>
          <div
            style={{
              padding: '14px 16px',
              borderRadius: USM_CONTROL_RADIUS,
              background: palette.cardBg,
              border: `1px solid ${palette.cardBorder}`,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <SafetyCertificateOutlined style={{ color: palette.textPrimary, fontSize: 15 }} />
              <span style={{ fontSize: 13.5, fontWeight: 600, color: palette.textPrimary }}>
                {t('advanced_api.require_2fa_title', '需要先绑定并启用两步验证（2FA）')}
              </span>
            </div>
            <div style={{ fontSize: 12.5, color: palette.textSecondary, lineHeight: 1.55 }}>
              {userTotpEnabled === 2
                ? t(
                    'advanced_api.require_2fa_paused_desc',
                    '站点安全已开启 2FA，您当前已暂停两步验证。请先在「用户安全」恢复启用 2FA 后，才可创建或通过高级接口密钥发起 API 调用。',
                  )
                : t(
                    'advanced_api.require_2fa_unbound_desc',
                    '站点安全已开启 2FA，创建账户权限高级接口密钥以及通过接口操作 API 密钥均要求账户先绑定 2FA。',
                  )}
            </div>
            <div>
              <Button type="primary" onClick={handleGoBind2FA}>
                {userTotpEnabled === 2
                  ? t('advanced_api.go_resume_2fa', '前往恢复启用 2FA')
                  : t('advanced_api.go_bind_2fa', '立即绑定 2FA')}
              </Button>
            </div>
          </div>
        </div>
      </SmoothCollapse>

      <SmoothCollapse open={Boolean(statusData && siteTotpEnabled && twoFaSatisfied)}>
        <div style={{ paddingTop: 18 }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 8,
              padding: '10px 14px',
              borderRadius: USM_CONTROL_RADIUS,
              background: palette.cardBg,
              border: `1px solid ${palette.cardBorder}`,
              fontSize: 12.5,
              color: palette.textSecondary,
            }}
          >
            <SafetyCertificateOutlined style={{ color: palette.textSecondary, fontSize: 15 }} />
            <span>
              {t(
                'advanced_api.two_fa_ok',
                '两步验证（2FA）已绑定生效，当前账户可安全创建与调用高级接口密钥。',
              )}
            </span>
          </div>
        </div>
      </SmoothCollapse>

      {/* 账户权限密钥管理主卡片 */}
      <div
        className="usm-adv-fade-in"
        style={{
          marginTop: 18,
          background: palette.cardBg,
          border: `1px solid ${palette.cardBorder}`,
          borderRadius: USM_CONTROL_RADIUS,
          overflow: 'hidden',
        }}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 12,
            padding: '14px 16px',
            borderBottom: `1px solid ${palette.rowDivider}`,
            flexWrap: 'wrap',
          }}
        >
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 13.5, fontWeight: 600, color: palette.textPrimary }}>
                {t('advanced_api.keys_card_title', '账户权限密钥')}
              </span>
              {statusData && maxKeys > 0 ? (
                <span
                  style={{
                    fontSize: 11,
                    fontWeight: 500,
                    fontVariantNumeric: 'tabular-nums',
                    padding: '1px 7px',
                    borderRadius: 999,
                    background: isAtKeyLimit ? dangerBg : codeBg,
                    border: `1px solid ${isAtKeyLimit ? dangerBorder : codeBorder}`,
                    color: isAtKeyLimit ? dangerText : palette.textSecondary,
                    transition: 'background-color 0.2s ease, border-color 0.2s ease, color 0.2s ease',
                  }}
                >
                  {keys.length} / {maxKeys}
                </span>
              ) : null}
            </div>
            <div style={{ fontSize: 12, color: palette.textMuted, marginTop: 2 }}>
              {t(
                'advanced_api.keys_card_desc',
                '站点数据功能和用户管理功能的实现接口调用',
              )}
            </div>
          </div>

          {activePanel?.kind === 'create' ? null : (
            <Tooltip
              title={
                isAtKeyLimit
                  ? t('advanced_api.max_keys_reached', {
                      max: maxKeys,
                      defaultValue: `已达到密钥数量上限（最多 ${maxKeys} 个）`,
                    })
                  : undefined
              }
            >
              <Button
                type="primary"
                icon={<PlusOutlined />}
                disabled={loading || !twoFaSatisfied || isAtKeyLimit || submitting}
                onClick={toggleCreatePanel}
              >
                {t('advanced_api.create_key_btn', '创建账户密钥')}
              </Button>
            </Tooltip>
          )}
        </div>

        {/* 顶部内联新建面板 */}
        <SmoothCollapse
          open={activePanel?.kind === 'create'}
          autoScroll
          onAfterClose={() => cleanupSlotAfterClose('create')}
        >
          <div
            style={{
              background: inlinePanelBg,
              padding: isMobile ? '14px' : '16px 18px',
              borderBottom: `1px solid ${palette.rowDivider}`,
            }}
          >
            {renderKeyFormFields('create', activePanel?.kind === 'create')}
          </div>
        </SmoothCollapse>

        {/* 新建成功后的一次性明文密钥内联卡片（平滑展开/收起，替代创建成功弹窗） */}
        <SmoothCollapse
          open={Boolean(plainKeyBanner?.open)}
          autoScroll
          onAfterClose={() => setPlainKeyBanner(null)}
        >
          {plainKeyBanner ? (
            <div
              style={{
                padding: isMobile ? '14px' : '14px 18px',
                background: inlinePanelBg,
                borderBottom: `1px solid ${palette.rowDivider}`,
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
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 6,
                    fontSize: 13,
                    fontWeight: 600,
                    color: palette.textPrimary,
                  }}
                >
                  <CheckOutlined style={{ fontSize: 12.5, color: successText }} />
                  <span>
                    {t('advanced_api.plain_key_modal_title', '账户权限密钥已创建')}
                    {plainKeyBanner.name ? ` · ${plainKeyBanner.name}` : ''}
                  </span>
                </span>
                <span style={{ fontSize: 11.5, color: palette.textMuted }}>
                  {t(
                    'advanced_api.plain_key_once_notice',
                    '为保障账户资产安全，此密钥完整明文仅在创建时展示一次，关闭窗口后仅显示首尾脱敏字符串。',
                  )}
                </span>
              </div>

              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 10,
                  flexWrap: isMobile ? 'wrap' : 'nowrap',
                  padding: '9px 12px',
                  borderRadius: 8,
                  background: codeBg,
                  border: `1px solid ${codeBorder}`,
                }}
              >
                <code
                  onClick={() => void handleCopyText(plainKeyBanner.plainKey, 'plain_key')}
                  title={t('common.copy', '复制')}
                  style={{
                    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                    fontSize: 12.5,
                    color: palette.textPrimary,
                    wordBreak: 'break-all',
                    background: 'transparent',
                    padding: 0,
                    border: 'none',
                    cursor: 'pointer',
                  }}
                >
                  {plainKeyBanner.plainKey}
                </code>
                <Space size={6} style={{ flexShrink: 0 }}>
                  <Button
                    type="primary"
                    icon={
                      <span
                        key={plainKeyCopyState ? (plainKeyCopyState.ok ? 'ok' : 'err') : 'idle'}
                        className="usm-adv-pop"
                      >
                        {plainKeyCopyState?.ok ? <CheckOutlined /> : <CopyOutlined />}
                      </span>
                    }
                    onClick={() => void handleCopyText(plainKeyBanner.plainKey, 'plain_key')}
                  >
                    {plainKeyCopyState
                      ? plainKeyCopyState.ok
                        ? t('common.copied', '已复制')
                        : t('common.copy_failed', '复制失败')
                      : t('common.copy', '复制')}
                  </Button>
                  <Button
                    onClick={() =>
                      setPlainKeyBanner((prev) => (prev ? { ...prev, open: false } : null))
                    }
                  >
                    {t('common.done', '我已保存')}
                  </Button>
                </Space>
              </div>
            </div>
          ) : null}
        </SmoothCollapse>

        {/* 密钥列表区：首次加载骨架屏 / 失败重试 / 空状态 / 列表行 */}
        {loading && !statusData ? (
          <div aria-busy="true" aria-live="polite">
            {[0, 1].map((idx) => (
              <div
                key={idx}
                style={{
                  padding: '14px 16px',
                  borderTop: idx === 0 ? 'none' : `1px solid ${palette.rowDivider}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 12,
                }}
              >
                <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <div className="usm-adv-skeleton-bar" style={{ width: idx === 0 ? 128 : 96, height: 14 }} />
                    <div className="usm-adv-skeleton-bar" style={{ width: 48, height: 18 }} />
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                    <div className="usm-adv-skeleton-bar" style={{ width: 144, height: 18 }} />
                    <div className="usm-adv-skeleton-bar" style={{ width: 72, height: 13 }} />
                  </div>
                </div>
                <div className="usm-adv-skeleton-bar" style={{ width: 64, height: 30, borderRadius: USM_CONTROL_RADIUS }} />
              </div>
            ))}
          </div>
        ) : loadFailed && !statusData ? (
          <div
            className="usm-adv-fade-in"
            style={{
              padding: '26px 16px',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 10,
              textAlign: 'center',
              color: palette.textMuted,
              fontSize: 12.5,
            }}
          >
            <span>{t('common.load_failed', '加载失败，请重试')}</span>
            <ActionPillButton
              icon={<ReloadOutlined style={{ fontSize: 12 }} />}
              label={t('common.retry', '重试')}
              onClick={() => void loadStatus()}
            />
          </div>
        ) : keys.length === 0 ? (
          <div
            className="usm-adv-fade-in"
            style={{
              padding: '28px 16px',
              textAlign: 'center',
              color: palette.textMuted,
              fontSize: 12.5,
            }}
          >
            {t('advanced_api.empty_keys', '暂无账户权限密钥，点击右上角创建')}
          </div>
        ) : (
          <div className="usm-adv-fade-in">
            {keys.map((item, idx) => {
              const expired = isAccountKeyExpired(item.expires_at);
              const rowSlotKey = `row-${item.id}`;
              const isRowOpen =
                activePanel !== null && activePanel.kind !== 'create' && activePanel.id === item.id;
              const isEntering = enteringIds.includes(item.id);
              const isRemoving = removingIds.includes(item.id);
              const flashKind = flashIds[item.id];
              const effectiveRowMode = isRowOpen
                ? {
                    kind: activePanel.kind,
                    nextActive:
                      activePanel.kind === 'toggle_totp' ? activePanel.nextActive : undefined,
                  }
                : rowModeMap[item.id] ?? { kind: 'edit' as const };
              const totpState = toggleTotpByRow[item.id] ?? { code: '', error: '' };
              const isRowToggling = togglingId === item.id;

              const statusBadgeStyle: React.CSSProperties = expired
                ? {
                    display: 'inline-flex',
                    alignItems: 'center',
                    height: 20,
                    padding: '0 7px',
                    borderRadius: 5,
                    fontSize: 11,
                    fontWeight: 500,
                    background: 'transparent',
                    border: isLight
                      ? '1px dashed rgba(24, 24, 27, 0.24)'
                      : '1px dashed rgba(255, 255, 255, 0.24)',
                    color: palette.textMuted,
                  }
                : item.is_active === 1
                  ? {
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      height: 20,
                      padding: '0 7px',
                      borderRadius: 5,
                      fontSize: 11,
                      fontWeight: 500,
                      background: isLight
                        ? 'rgba(24, 24, 27, 0.075)'
                        : 'rgba(255, 255, 255, 0.11)',
                      border: isLight
                        ? '1px solid rgba(24, 24, 27, 0.14)'
                        : '1px solid rgba(255, 255, 255, 0.16)',
                      color: palette.textPrimary,
                    }
                  : {
                      display: 'inline-flex',
                      alignItems: 'center',
                      height: 20,
                      padding: '0 7px',
                      borderRadius: 5,
                      fontSize: 11,
                      fontWeight: 500,
                      background: isLight
                        ? 'rgba(24, 24, 27, 0.03)'
                        : 'rgba(255, 255, 255, 0.04)',
                      border: isLight
                        ? '1px solid rgba(24, 24, 27, 0.08)'
                        : '1px solid rgba(255, 255, 255, 0.08)',
                      color: palette.textMuted,
                    };

              return (
                <div
                  key={item.id}
                  className={`usm-adv-row-shell${isEntering ? ' is-entering' : ''}${isRemoving ? ' is-removing' : ''}`}
                >
                  <div
                    className="usm-adv-row-inner"
                    style={{
                      borderTop: idx === 0 ? 'none' : `1px solid ${palette.rowDivider}`,
                    }}
                  >
                    <div
                      className={`usm-adv-row-header${isRowOpen ? ' is-editing' : ''}${flashKind ? ' is-flash' : ''}`}
                      style={{
                        padding: '12px 16px',
                        display: 'flex',
                        alignItems: isMobile ? 'flex-start' : 'center',
                        flexDirection: isMobile ? 'column' : 'row',
                        justifyContent: 'space-between',
                        gap: 12,
                      }}
                    >
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div
                          style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}
                        >
                          <span style={{ fontSize: 13, fontWeight: 500, color: palette.textPrimary }}>
                            {item.name}
                          </span>
                          <span className="usm-adv-status-badge" style={statusBadgeStyle}>
                            {!expired && item.is_active === 1 ? (
                              <span
                                style={{
                                  width: 5,
                                  height: 5,
                                  borderRadius: '50%',
                                  background: palette.textPrimary,
                                  flexShrink: 0,
                                }}
                              />
                            ) : null}
                            {expired
                              ? t('common.expired', '已过期')
                              : item.is_active === 1
                                ? t('common.enabled', '已启用')
                                : t('common.disabled', '已停用')}
                          </span>
                          {flashKind === 'saved' ? (
                            <span
                              className="usm-adv-pop"
                              style={{
                                gap: 3,
                                fontSize: 11.5,
                                fontWeight: 500,
                                color: successText,
                              }}
                            >
                              <CheckOutlined style={{ fontSize: 11 }} />
                              <span>{t('common.saved', '已更新')}</span>
                            </span>
                          ) : null}
                        </div>
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 10,
                            flexWrap: 'wrap',
                            marginTop: 5,
                            fontSize: 12,
                            color: palette.textMuted,
                          }}
                        >
                          <code
                            style={{
                              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                              fontSize: 11.5,
                              color: palette.textSecondary,
                              background: codeBg,
                              border: `1px solid ${codeBorder}`,
                              padding: '1px 7px',
                              borderRadius: 5,
                            }}
                          >
                            {item.key_masked}
                          </code>
                          <span>
                            {item.expires_at
                              ? `${t('advanced_api.expires_at_label', '有效期至')}: ${formatSiteOperationTime(item.expires_at)}`
                              : t('advanced_api.permanent', '长期有效')}
                          </span>
                          {item.allowed_ips ? <span>IP: {item.allowed_ips}</span> : null}
                          {item.last_used_at ? (
                            <span>
                              {t('advanced_api.last_used', '最近调用')}:{' '}
                              {formatSiteOperationTime(item.last_used_at)}
                            </span>
                          ) : null}
                        </div>
                      </div>

                      {!isRowOpen ? (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                          <ActionPillButton
                            disabled={isRemoving}
                            icon={<EditOutlined style={{ fontSize: 12.5 }} />}
                            label={t('common.edit', '编辑')}
                            onClick={() => toggleEditPanel(item)}
                          />
                        </div>
                      ) : null}
                    </div>

                    {/* 当前密钥行下方内联展开面板（编辑 / 2FA 验证，零弹窗） */}
                    <SmoothCollapse
                      open={isRowOpen}
                      autoScroll
                      onAfterClose={() => cleanupSlotAfterClose(rowSlotKey)}
                    >
                      <div
                        style={{
                          borderTop: `1px solid ${palette.rowDivider}`,
                          background: inlinePanelBg,
                          padding: isMobile ? '14px' : '15px 18px 16px',
                        }}
                      >
                        <div key={effectiveRowMode.kind} className="usm-adv-fade-in">
                          {effectiveRowMode.kind === 'edit' &&
                            renderKeyFormFields(rowSlotKey, isRowOpen, item)}

                          {effectiveRowMode.kind === 'toggle_totp' && (
                            <div
                              onKeyDown={(e) => handlePanelKeyDown(e, rowSlotKey)}
                              style={{ display: 'flex', flexDirection: 'column' }}
                            >
                              <div
                                style={{
                                  fontSize: 12.5,
                                  color: palette.textSecondary,
                                  marginBottom: 10,
                                }}
                              >
                                {t(
                                  'auth.totp_action_prompt',
                                  '请输入 6 位两步验证动态口令或备用恢复代码：',
                                )}
                              </div>
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  gap: 8,
                                  flexWrap: isMobile ? 'wrap' : 'nowrap',
                                }}
                              >
                                <Input
                                  ref={isRowOpen ? totpInputRef : undefined}
                                  value={totpState.code}
                                  disabled={isRowToggling}
                                  status={totpState.error ? 'error' : undefined}
                                  onChange={(e) =>
                                    setToggleTotpByRow((prev) => ({
                                      ...prev,
                                      [item.id]: {
                                        code: e.target.value.replace(/\s+/g, ''),
                                        error: '',
                                      },
                                    }))
                                  }
                                  placeholder="000000"
                                  maxLength={16}
                                  autoComplete="one-time-code"
                                  onPressEnter={() =>
                                    void handleToggleKeyActive(
                                      item,
                                      Boolean(effectiveRowMode.nextActive),
                                      totpState.code,
                                    )
                                  }
                                />
                                <Button onClick={closeInlinePanel} disabled={isRowToggling}>
                                  {t('common.cancel', '取消')}
                                </Button>
                                <Button
                                  type="primary"
                                  loading={isRowToggling}
                                  onClick={() =>
                                    void handleToggleKeyActive(
                                      item,
                                      Boolean(effectiveRowMode.nextActive),
                                      totpState.code,
                                    )
                                  }
                                >
                                  {t('common.confirm', '确认')}
                                </Button>
                              </div>
                              {renderInlineErrorBanner(totpState.error)}
                            </div>
                          )}
                        </div>
                      </div>
                    </SmoothCollapse>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* 接口文档入口指引（纯黑白灰胶囊链接） */}
      <div
        className="usm-adv-fade-in"
        style={{
          marginTop: 18,
          background: palette.cardBg,
          border: `1px solid ${palette.cardBorder}`,
          borderRadius: USM_CONTROL_RADIUS,
          padding: '12px 16px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
          flexWrap: 'wrap',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0, flex: 1 }}>
          <KeyOutlined style={{ color: palette.textSecondary, flexShrink: 0 }} />
          <span style={{ fontSize: 12.5, color: palette.textSecondary, lineHeight: 1.5 }}>
            {t(
              'advanced_api.docs_redirect_hint',
              '开放 API 完整端点说明与调用示例已收录至「API接口文档 → 系统高级接口」。',
            )}
          </span>
        </div>
        <a
          href="/docs/system-advanced-api/advanced-api-tokens"
          target="_blank"
          rel="noopener noreferrer"
          className="usm-action-pill-btn"
          style={{ flexShrink: 0 }}
        >
          <span>{t('advanced_api.open_api_docs_link', '文档说明')}</span>
          <ArrowUpRight size={13} />
        </a>
      </div>
    </div>
  );
};

export default AdvancedApiSection;
