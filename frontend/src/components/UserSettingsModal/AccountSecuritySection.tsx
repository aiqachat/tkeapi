/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useRef, useState } from 'react';
import { Alert, Button, ConfigProvider, Form, Input, QRCode, Space, Typography, message } from 'antd';
import {
  CheckCircleFilled,
  CloseOutlined,
  CopyOutlined,
  DisconnectOutlined,
  DownloadOutlined,
  EditOutlined,
  KeyOutlined,
  LinkOutlined,
  MailOutlined,
  MobileOutlined,
  PauseCircleOutlined,
  ReloadOutlined,
  SafetyCertificateOutlined,
  SafetyOutlined,
  SwapOutlined,
} from '@ant-design/icons';
import dayjs from 'dayjs';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import { useThemeStore } from '../../store/theme';
import useUserSettingsModalStore, { type SecurityAutoAction } from '../../store/userSettingsModal';
import WechatQR from '../WechatQR';
import { copyToClipboard } from '../../utils/clipboard';
import request from '../../utils/request';
import type { User } from '../../types';
import {
  ActionPillButton,
  InlineCollapsePanel,
} from './inlineSection';
import {
  USM_CONTROL_RADIUS,
  buildPageInlineCss,
  getDefaultInlinePalette,
  getPageInlineButtonTheme,
  type InlineSectionPalette,
} from './inlineSectionUtils';

const { Text } = Typography;

type InlinePanelKind =
  | 'password'
  | 'totp_setup'
  | 'totp_backup_codes'
  | 'totp_pause'
  | 'totp_disable'
  | 'totp_regenerate'
  | 'bind_mobile'
  | 'bind_email'
  | 'bind_wechat'
  | 'unbind_wechat'
  | 'google_verified'
  | 'unbind_google'
  | null;

type RowKey = 'password' | 'totp' | 'mobile' | 'email' | 'wechat' | 'google';
type TotpSubMode =
  | 'totp_setup'
  | 'totp_backup_codes'
  | 'totp_pause'
  | 'totp_disable'
  | 'totp_regenerate';
type WechatSubMode = 'bind_wechat' | 'unbind_wechat';
type GoogleSubMode = 'google_verified' | 'unbind_google';
type RebindStep = 'verify_old' | 'bind_new';

function normalizeMainlandOrIntlMobile(raw: string): string {
  const cleaned = raw.trim().replace(/[\s()-]/g, '');
  if (/^\+?861[3-9]\d{9}$/.test(cleaned)) {
    return cleaned.replace(/^\+?86/, '');
  }
  return cleaned;
}

function isValidMobileInput(raw: string, allowInternational: boolean): boolean {
  const cleaned = raw.trim().replace(/[\s()-]/g, '');
  if (/^(\+?86)?1[3-9]\d{9}$/.test(cleaned)) {
    return true;
  }
  if (allowInternational && /^\+?[1-9]\d{6,14}$/.test(cleaned)) {
    return true;
  }
  return false;
}

function isValidEmailInput(raw: string): boolean {
  const email = raw.trim().toLowerCase();
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) && !email.endsWith('@tokensbyte.local');
}

function shouldResetRebindTicket(err: unknown): boolean {
  const msg = String(
    (err as { response?: { data?: { error?: { message?: string }; message?: string } } })?.response
      ?.data?.error?.message ||
      (err as { response?: { data?: { message?: string } } })?.response?.data?.message ||
      (err as { message?: string })?.message ||
      '',
  );
  return msg.includes('重新验证');
}

const EMPTY_MOUNTED_ROWS: Record<RowKey, boolean> = {
  password: false,
  totp: false,
  mobile: false,
  email: false,
  wechat: false,
  google: false,
};

const INITIAL_ROW_SEQ: Record<RowKey, number> = {
  password: 0,
  totp: 0,
  mobile: 0,
  email: 0,
  wechat: 0,
  google: 0,
};

function panelToRow(kind: InlinePanelKind): RowKey | null {
  switch (kind) {
    case 'password':
      return 'password';
    case 'totp_setup':
    case 'totp_backup_codes':
    case 'totp_pause':
    case 'totp_disable':
    case 'totp_regenerate':
      return 'totp';
    case 'bind_mobile':
      return 'mobile';
    case 'bind_email':
      return 'email';
    case 'bind_wechat':
    case 'unbind_wechat':
      return 'wechat';
    case 'google_verified':
    case 'unbind_google':
      return 'google';
    default:
      return null;
  }
}

interface AccountSecuritySectionProps {
  palette?: InlineSectionPalette;
  isMobile?: boolean;
  mode?: 'modal' | 'page';
  onCloseSettings?: () => void;
  onProfileUpdated?: (user: User) => void;
}

const AccountSecuritySection: React.FC<AccountSecuritySectionProps> = ({
  palette: externalPalette,
  isMobile = false,
  mode = 'modal',
  onCloseSettings,
  onProfileUpdated,
}) => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { user, setUser, logout } = useAuthStore();
  const { settings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const {
    pendingSecurityAction,
    consumeSecurityAction,
    pendingPageSecurityAction,
    consumePageSecurityAction,
  } = useUserSettingsModalStore();

  const isPageMode = mode === 'page';
  const formPrefix = isPageMode ? 'page_sec_' : 'modal_sec_';
  const isLight = themeMode === 'light';
  const mainText = isLight ? '#09090b' : '#fafafa';
  const subText = isLight ? '#71717a' : '#a1a1aa';
  const palette: InlineSectionPalette = externalPalette ?? getDefaultInlinePalette(isLight);
  const loginCfg = settings?.login;

  const [expandedPanel, setExpandedPanel] = useState<InlinePanelKind>(null);
  const [mountedRows, setMountedRows] = useState<Record<RowKey, boolean>>(EMPTY_MOUNTED_ROWS);
  const [rowSeq, setRowSeq] = useState<Record<RowKey, number>>(INITIAL_ROW_SEQ);
  const [totpMode, setTotpMode] = useState<TotpSubMode>('totp_setup');
  const [wechatMode, setWechatMode] = useState<WechatSubMode>('bind_wechat');
  const [googleMode, setGoogleMode] = useState<GoogleSubMode>('unbind_google');
  const [submitting, setSubmitting] = useState(false);
  const [sendingCodeKey, setSendingCodeKey] = useState<string | null>(null);
  const [countdowns, setCountdowns] = useState<Record<string, number>>({});
  const [mobileStep, setMobileStep] = useState<RebindStep>('verify_old');
  const [mobileRebindTicket, setMobileRebindTicket] = useState('');
  const [emailStep, setEmailStep] = useState<RebindStep>('verify_old');
  const [emailRebindTicket, setEmailRebindTicket] = useState('');
  const cleanupTimerRef = useRef<number | null>(null);

  // 微信绑定状态：'verify'=验证旧微信, 'bind'=绑定新微信
  const [wechatBindStep, setWechatBindStep] = useState<'verify' | 'bind'>('verify');
  const [wechatQRKey, setWechatQRKey] = useState(() => Date.now());
  const [wechatBindState, setWechatBindState] = useState('');

  // 两步验证 (2FA / TOTP) 内联状态
  const [totpSetupData, setTotpSetupData] = useState<{
    secret: string;
    otpauth_url: string;
    account_label: string;
  } | null>(null);
  const [totpCodeInput, setTotpCodeInput] = useState('');
  const [totpBackupCodes, setTotpBackupCodes] = useState<string[]>([]);
  const [totpSubmitting, setTotpSubmitting] = useState(false);

  const hasRealEmail = Boolean(user?.email && !user.email.endsWith('@tokensbyte.local'));
  const hasRealMobile = Boolean(user?.mobile);

  useEffect(() => {
    return () => {
      if (cleanupTimerRef.current !== null) {
        window.clearTimeout(cleanupTimerRef.current);
      }
    };
  }, []);

  // 切换展开项时立即保留待收起行的 DOM，等待 260ms 折叠动画完成后再卸载
  const activatePanel = useCallback((next: InlinePanelKind) => {
    if (cleanupTimerRef.current !== null) {
      window.clearTimeout(cleanupTimerRef.current);
      cleanupTimerRef.current = null;
    }

    const targetRow = panelToRow(next);

    if (
      next === 'totp_setup' ||
      next === 'totp_backup_codes' ||
      next === 'totp_pause' ||
      next === 'totp_disable' ||
      next === 'totp_regenerate'
    ) {
      setTotpMode(next);
    } else if (next === 'bind_wechat' || next === 'unbind_wechat') {
      setWechatMode(next);
    } else if (next === 'google_verified' || next === 'unbind_google') {
      setGoogleMode(next);
    }

    if (targetRow) {
      setMountedRows((prev) => (prev[targetRow] ? prev : { ...prev, [targetRow]: true }));
    }

    setExpandedPanel(next);

    cleanupTimerRef.current = window.setTimeout(() => {
      cleanupTimerRef.current = null;
      setMountedRows((prev) => {
        let changed = false;
        const updated = { ...EMPTY_MOUNTED_ROWS };
        if (targetRow) {
          updated[targetRow] = true;
        }
        (Object.keys(updated) as RowKey[]).forEach((k) => {
          if (prev[k] !== updated[k]) changed = true;
        });
        return changed ? updated : prev;
      });
      if (next === null) {
        setTotpCodeInput('');
      }
      if (next !== 'bind_mobile') {
        setMobileRebindTicket('');
      }
      if (next !== 'bind_email') {
        setEmailRebindTicket('');
      }
      if (next !== 'totp_backup_codes') {
        setTotpBackupCodes((prev) => (prev.length > 0 ? [] : prev));
      }
    }, 280);
  }, []);

  const refreshProfile = useCallback(async () => {
    try {
      const resp = (await request.get('/user/profile')) as unknown as User | null;
      if (resp?.id) {
        setUser(resp, Boolean(sessionStorage.getItem('token')));
        onProfileUpdated?.(resp);
      }
    } catch {
      // ignore
    }
  }, [setUser, onProfileUpdated]);

  const closePanel = useCallback(() => {
    if (submitting || totpSubmitting) return;
    activatePanel(null);
  }, [activatePanel, submitting, totpSubmitting]);

  const openPanel = useCallback(
    (kind: Exclude<InlinePanelKind, null>, forceWechatStep?: 'verify' | 'bind') => {
      if (submitting || totpSubmitting) return;
      const targetRow = panelToRow(kind);
      if (targetRow) {
        setRowSeq((prev) => ({ ...prev, [targetRow]: prev[targetRow] + 1 }));
      }
      setTotpCodeInput('');
      if (kind === 'bind_mobile') {
        setMobileStep(hasRealMobile ? 'verify_old' : 'bind_new');
        setMobileRebindTicket('');
      } else if (kind === 'bind_email') {
        setEmailStep(hasRealEmail ? 'verify_old' : 'bind_new');
        setEmailRebindTicket('');
      } else if (kind === 'bind_wechat') {
        const nextStep = forceWechatStep ?? (user?.wechat_id ? 'verify' : 'bind');
        setWechatBindStep(nextStep);
        setWechatBindState('');
        setWechatQRKey(Date.now());
      }
      activatePanel(kind);
    },
    [activatePanel, hasRealEmail, hasRealMobile, submitting, totpSubmitting, user?.wechat_id],
  );

  const togglePanel = useCallback(
    (kind: Exclude<InlinePanelKind, null>) => {
      if (submitting || totpSubmitting) return;
      if (expandedPanel === kind) {
        activatePanel(null);
        return;
      }
      openPanel(kind);
    },
    [activatePanel, expandedPanel, openPanel, submitting, totpSubmitting],
  );

  const startTotpSetup = useCallback(async () => {
    try {
      setTotpSubmitting(true);
      const res = (await request.post('/user/totp/setup')) as unknown as {
        secret: string;
        otpauth_url: string;
        account_label: string;
      };
      setTotpSetupData(res);
      setTotpCodeInput('');
      activatePanel('totp_setup');
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  }, [activatePanel]);

  const toggleTotpSetup = useCallback(() => {
    if (totpSubmitting || submitting) return;
    if (expandedPanel === 'totp_setup') {
      activatePanel(null);
      return;
    }
    void startTotpSetup();
  }, [activatePanel, expandedPanel, startTotpSetup, submitting, totpSubmitting]);

  const activeAutoAction = isPageMode ? pendingPageSecurityAction : pendingSecurityAction;
  const consumeAutoAction = isPageMode ? consumePageSecurityAction : consumeSecurityAction;

  // 响应外部快捷唤起指令（如绑定提示弹窗、2FA 横幅、微信/Google OAuth 回调第二阶段）
  useEffect(() => {
    if (!activeAutoAction) return;
    const action: SecurityAutoAction = activeAutoAction;
    consumeAutoAction();
    const timer = window.setTimeout(() => {
      if (isPageMode) {
        document.getElementById('account-security')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
      if (action === 'password') {
        openPanel('password');
      } else if (action === 'bind_mobile') {
        openPanel('bind_mobile');
      } else if (action === 'bind_email') {
        openPanel('bind_email');
      } else if (action === 'wechat_verified') {
        openPanel('bind_wechat', 'bind');
      } else if (action === 'google_verified') {
        openPanel('google_verified');
      } else if (action === 'setup_totp') {
        if ((useAuthStore.getState().user?.totp_enabled ?? 0) === 0) {
          void startTotpSetup();
        }
      }
    }, 0);
    return () => window.clearTimeout(timer);
  }, [activeAutoAction, consumeAutoAction, isPageMode, openPanel, startTotpSetup]);

  // 微信扫码绑定获取服务端 HMAC state
  useEffect(() => {
    if (expandedPanel !== 'bind_wechat') return;
    let cancelled = false;
    try {
      sessionStorage.setItem('tke_oauth_bind_source', mode);
    } catch {
      // ignore storage errors
    }
    request
      .get('/user/bind/oauth-state', {
        params: {
          provider: 'wechat',
          action: wechatBindStep,
          origin: window.location.origin,
        },
        skipErrorHandler: true,
      } as Record<string, unknown>)
      .then((res) => {
        const body = res as { state?: string } | null;
        if (!cancelled && body?.state) {
          setWechatBindState(body.state);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
      }, [expandedPanel, mode, wechatBindStep, wechatQRKey, settings?.wechat_oauth_callback_domain]);

  // 验证码 60 秒倒计时
  useEffect(() => {
    const activeKeys = Object.keys(countdowns).filter((k) => countdowns[k] > 0);
    if (activeKeys.length === 0) return;
    const timer = window.setInterval(() => {
      setCountdowns((prev) => {
        const next = { ...prev };
        let changed = false;
        Object.keys(next).forEach((k) => {
          if (next[k] > 0) {
            next[k] -= 1;
            changed = true;
          }
        });
        return changed ? next : prev;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [countdowns]);

  // 第 1 步：向当前登录账号已绑定的原手机号/原邮箱发送安全验证码（目标由后端从数据库读取）
  const sendCurrentBoundCode = async (channel: 'mobile' | 'email', timerKey: string) => {
    if (countdowns[timerKey] > 0 || sendingCodeKey) return;
    setSendingCodeKey(timerKey);
    try {
      await request.post('/user/bind/send-current-code', { channel });
      message.success(
        channel === 'mobile'
          ? t('auth.sms_code_sent', '短信验证码已发送')
          : t('auth.code_sent', '验证码已发送'),
      );
      setCountdowns((prev) => ({ ...prev, [timerKey]: 60 }));
    } catch {
      // handled by global request interceptor
    } finally {
      setSendingCodeKey(null);
    }
  };

  // 第 2 步（或首次绑定）：校验新号码/新邮箱格式与重复性后发送验证码（换绑时强制携带 rebind_ticket）
  const sendNewTargetCode = async (
    rawTarget: string,
    channel: 'mobile' | 'email',
    timerKey: string,
  ) => {
    if (countdowns[timerKey] > 0 || sendingCodeKey) return;
    const trimmed = rawTarget.trim();

    if (channel === 'mobile') {
      if (!trimmed) {
        message.warning(t('auth.mobile_required', '请输入手机号'));
        return;
      }
      const allowIntl = Boolean(settings?.registration?.allow_international_mobile);
      if (!isValidMobileInput(trimmed, allowIntl)) {
        message.warning(t('profile.invalid_mobile_format', '请输入正确的手机号'));
        return;
      }
      const normInput = normalizeMainlandOrIntlMobile(trimmed);
      const normCurrent = user?.mobile ? normalizeMainlandOrIntlMobile(user.mobile) : '';
      if (normCurrent && normInput === normCurrent) {
        message.warning(t('profile.same_mobile_error', '新手机号不能与当前已绑定手机号相同'));
        return;
      }
      if (hasRealMobile && !mobileRebindTicket) {
        setMobileStep('verify_old');
        message.warning(t('profile.verify_old', '请先验证原手机/邮箱'));
        return;
      }
    } else {
      if (!trimmed) {
        message.warning(t('auth.email_required', '请输入邮箱'));
        return;
      }
      if (!isValidEmailInput(trimmed)) {
        message.warning(t('profile.invalid_email_format', '请输入正确的邮箱地址'));
        return;
      }
      const normEmail = trimmed.toLowerCase();
      const normCurrent = hasRealEmail && user?.email ? user.email.trim().toLowerCase() : '';
      if (normCurrent && normEmail === normCurrent) {
        message.warning(t('profile.same_email_error', '新邮箱不能与当前已绑定邮箱相同'));
        return;
      }
      if (hasRealEmail && !emailRebindTicket) {
        setEmailStep('verify_old');
        message.warning(t('profile.verify_old', '请先验证原手机/邮箱'));
        return;
      }
    }

    setSendingCodeKey(timerKey);
    try {
      if (channel === 'email') {
        await request.post('/auth/send-code', {
          email: trimmed,
          purpose: 'bind_email',
          ...(hasRealEmail ? { rebind_ticket: emailRebindTicket } : {}),
        });
        message.success(t('auth.code_sent', '验证码已发送'));
      } else {
        await request.post('/auth/send-sms-code', {
          mobile: trimmed,
          purpose: 'bind_mobile',
          ...(hasRealMobile ? { rebind_ticket: mobileRebindTicket } : {}),
        });
        message.success(t('auth.sms_code_sent', '短信验证码已发送'));
      }
      setCountdowns((prev) => ({ ...prev, [timerKey]: 60 }));
    } catch (err) {
      if (shouldResetRebindTicket(err)) {
        if (channel === 'mobile') {
          setMobileRebindTicket('');
          setMobileStep('verify_old');
        } else {
          setEmailRebindTicket('');
          setEmailStep('verify_old');
        }
      }
    } finally {
      setSendingCodeKey(null);
    }
  };

  const handlePasswordSubmit = async (values: {
    old_password?: string;
    password?: string;
    totp_code?: string;
  }) => {
    setSubmitting(true);
    try {
      await request.put('/user/profile', {
        old_password: values.old_password,
        password: values.password,
        ...(values.totp_code ? { totp_code: values.totp_code.trim() } : {}),
      });
      message.success(t('auth.reset_password_success', '密码修改成功，请重新登录'));
      activatePanel(null);
      onCloseSettings?.();
      logout();
      navigate('/login');
    } catch {
      // handled by global request interceptor
    } finally {
      setSubmitting(false);
    }
  };

  const handleVerifyCurrentMobile = async (values: { old_code: string }) => {
    setSubmitting(true);
    try {
      const res = (await request.post('/user/bind/verify-current', {
        channel: 'mobile',
        code: values.old_code.trim(),
      })) as unknown as { rebind_ticket?: string };
      if (res?.rebind_ticket) {
        setMobileRebindTicket(res.rebind_ticket);
        setCountdowns((prev) => ({ ...prev, new_mobile: 0 }));
        setMobileStep('bind_new');
      }
    } catch {
      // handled by global request interceptor
    } finally {
      setSubmitting(false);
    }
  };

  const handleVerifyCurrentEmail = async (values: { old_code: string }) => {
    setSubmitting(true);
    try {
      const res = (await request.post('/user/bind/verify-current', {
        channel: 'email',
        code: values.old_code.trim(),
      })) as unknown as { rebind_ticket?: string };
      if (res?.rebind_ticket) {
        setEmailRebindTicket(res.rebind_ticket);
        setCountdowns((prev) => ({ ...prev, new_email: 0 }));
        setEmailStep('bind_new');
      }
    } catch {
      // handled by global request interceptor
    } finally {
      setSubmitting(false);
    }
  };

  const handleBindMobile = async (values: { mobile: string; code: string }) => {
    const mobileTrimmed = values.mobile.trim();
    const allowIntl = Boolean(settings?.registration?.allow_international_mobile);
    if (!isValidMobileInput(mobileTrimmed, allowIntl)) {
      message.warning(t('profile.invalid_mobile_format', '请输入正确的手机号'));
      return;
    }
    const normCurrent = user?.mobile ? normalizeMainlandOrIntlMobile(user.mobile) : '';
    if (normCurrent && normalizeMainlandOrIntlMobile(mobileTrimmed) === normCurrent) {
      message.warning(t('profile.same_mobile_error', '新手机号不能与当前已绑定手机号相同'));
      return;
    }
    const isRebind = hasRealMobile;
    if (isRebind && !mobileRebindTicket) {
      setMobileStep('verify_old');
      message.warning(t('profile.verify_old', '请先验证原手机/邮箱'));
      return;
    }
    setSubmitting(true);
    try {
      await request.post('/user/bind/mobile', {
        mobile: mobileTrimmed,
        code: values.code.trim(),
        ...(isRebind ? { rebind_ticket: mobileRebindTicket } : {}),
      });
      message.success(
        isRebind
          ? t('profile.rebind_mobile_success', '手机号换绑成功')
          : t('profile.bind_mobile_success', '手机号绑定成功'),
      );
      setMobileRebindTicket('');
      activatePanel(null);
      await refreshProfile();
    } catch (err) {
      if (shouldResetRebindTicket(err)) {
        setMobileRebindTicket('');
        setMobileStep('verify_old');
      }
    } finally {
      setSubmitting(false);
    }
  };

  const handleBindEmail = async (values: { email: string; code: string }) => {
    const emailTrimmed = values.email.trim();
    if (!isValidEmailInput(emailTrimmed)) {
      message.warning(t('profile.invalid_email_format', '请输入正确的邮箱地址'));
      return;
    }
    const normCurrent = hasRealEmail && user?.email ? user.email.trim().toLowerCase() : '';
    if (normCurrent && emailTrimmed.toLowerCase() === normCurrent) {
      message.warning(t('profile.same_email_error', '新邮箱不能与当前已绑定邮箱相同'));
      return;
    }
    const isRebind = hasRealEmail;
    if (isRebind && !emailRebindTicket) {
      setEmailStep('verify_old');
      message.warning(t('profile.verify_old', '请先验证原手机/邮箱'));
      return;
    }
    setSubmitting(true);
    try {
      await request.post('/user/bind/email', {
        email: emailTrimmed,
        code: values.code.trim(),
        ...(isRebind ? { rebind_ticket: emailRebindTicket } : {}),
      });
      message.success(
        isRebind
          ? t('profile.rebind_email_success', '邮箱换绑成功')
          : t('profile.bind_email_success', '邮箱绑定成功'),
      );
      setEmailRebindTicket('');
      activatePanel(null);
      await refreshProfile();
    } catch (err) {
      if (shouldResetRebindTicket(err)) {
        setEmailRebindTicket('');
        setEmailStep('verify_old');
      }
    } finally {
      setSubmitting(false);
    }
  };

  const handleUnbindSubmit = async (
    provider: 'wechat' | 'google',
    values: { password?: string },
  ) => {
    setSubmitting(true);
    try {
      await request.post(`/user/unbind/${provider}`, { password: values.password });
      message.success(t('profile.unbind_success', '解绑成功'));
      activatePanel(null);
      await refreshProfile();
    } catch {
      // handled by global request interceptor
    } finally {
      setSubmitting(false);
    }
  };

  const requestGoogleOauth = (action: 'verify' | 'bind') => {
    setSubmitting(true);
    try {
      sessionStorage.setItem('tke_oauth_bind_source', mode);
    } catch {
      // ignore storage errors
    }
    request
      .get('/user/bind/oauth-state', {
        params: {
          provider: 'google',
          action,
          origin: window.location.origin,
        },
      } as Record<string, unknown>)
      .then((res) => {
        const body = res as { url?: string } | null;
        if (body?.url) {
          window.location.href = body.url;
        } else {
          setSubmitting(false);
        }
      })
      .catch(() => {
        setSubmitting(false);
      });
  };

  const handleGoogleBindClick = () => {
    const action = user?.google_id ? 'verify' : 'bind';
    requestGoogleOauth(action);
  };

  const handleEnableTotp = async () => {
    const code = totpCodeInput.trim();
    if (!code) {
      message.warning(t('profile.totp_code_required', '请输入身份验证器生成的 6 位验证码'));
      return;
    }
    try {
      setTotpSubmitting(true);
      const res = (await request.post('/user/totp/enable', { code })) as unknown as {
        totp_enabled: number;
        backup_codes: string[];
      };
      setTotpBackupCodes(res.backup_codes || []);
      activatePanel('totp_backup_codes');
      message.success(t('profile.totp_enable_success', '两步验证已开启，请妥善保存恢复代码'));
      await refreshProfile();
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  };

  const handlePauseTotp = async () => {
    const code = totpCodeInput.trim();
    if (!code) {
      message.warning(t('profile.totp_verify_input_required', '请输入 6 位动态验证码或未使用的恢复代码'));
      return;
    }
    try {
      setTotpSubmitting(true);
      await request.post('/user/totp/status', { enabled: false, code });
      message.success(
        t('profile.totp_pause_success', '已停用两步验证（已保留验证器密钥与恢复码，可随时一键恢复启用）'),
      );
      activatePanel(null);
      await refreshProfile();
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  };

  const handleResumeTotp = async () => {
    try {
      setTotpSubmitting(true);
      await request.post('/user/totp/status', { enabled: true });
      message.success(t('profile.totp_resume_success', '两步验证已恢复启用'));
      activatePanel(null);
      await refreshProfile();
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  };

  const handleDisableTotp = async () => {
    const code = totpCodeInput.trim();
    if (!code) {
      message.warning(t('profile.totp_verify_input_required', '请输入 6 位动态验证码或未使用的恢复代码'));
      return;
    }
    try {
      setTotpSubmitting(true);
      await request.post('/user/totp/disable', { code });
      message.success(t('profile.totp_disable_success', '两步验证已解绑'));
      activatePanel(null);
      await refreshProfile();
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  };

  const handleRegenerateBackupCodes = async () => {
    const code = totpCodeInput.trim();
    if (!code) {
      message.warning(t('profile.totp_verify_input_required', '请输入 6 位动态验证码或未使用的恢复代码'));
      return;
    }
    try {
      setTotpSubmitting(true);
      const res = (await request.post('/user/totp/backup-codes/regenerate', {
        code,
      })) as unknown as {
        backup_codes: string[];
      };
      setTotpBackupCodes(res.backup_codes || []);
      activatePanel('totp_backup_codes');
      message.success(t('profile.totp_regen_success', '恢复代码已重新生成，旧恢复代码已失效'));
    } catch {
      // handled by global request interceptor
    } finally {
      setTotpSubmitting(false);
    }
  };

  const handleCopyBackupCodes = async () => {
    const ok = await copyToClipboard(totpBackupCodes.join('\n'));
    if (ok) {
      message.success(t('profile.totp_backup_codes_copied', '恢复代码已复制到剪贴板'));
    } else {
      message.error(t('common.copy_failed', '复制失败，请手动复制'));
    }
  };

  const handleDownloadBackupCodes = () => {
    const siteTitle = settings?.site?.title || settings?.site?.name || 'TokensByte';
    const content = [
      `${siteTitle} - ${t('profile.totp_recovery_codes_title', '两步验证 (2FA) 恢复代码')}`,
      `${t('profile.account', '账号')}: ${user?.username || ''} (UID: ${user?.uid || ''})`,
      `${t('profile.totp_generated_at', '生成时间')}: ${dayjs().format('YYYY-MM-DD HH:mm:ss')}`,
      '----------------------------------------',
      ...totpBackupCodes,
      '----------------------------------------',
      t('profile.totp_recovery_codes_note', '每个恢复代码仅可使用一次，请妥善保存在安全的地方。'),
    ].join('\n');
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `2fa-recovery-codes-uid-${user?.uid || 'user'}.txt`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  const totpEnabledCfg = loginCfg?.enable_totp === true || (user?.totp_enabled ?? 0) > 0;
  const totpState = user?.totp_enabled ?? 0;
  const totpDesc =
    totpState === 1
      ? t('profile.totp_enabled_desc', '登录时需验证动态口令或恢复代码')
      : totpState === 2
        ? t('profile.totp_paused_desc', '已保留验证器密钥，启用后立即恢复登录验证')
        : t('profile.totp_unbound_desc', '绑定身份验证器以提升账号安全性');
  const totpStatusText =
    totpState === 1
      ? t('profile.totp_status_enabled', '已启用')
      : totpState === 2
        ? t('profile.totp_status_paused', '已停用')
        : t('profile.totp_status_disabled', '未启用');

  const buildRowHeader = (
    label: React.ReactNode,
    control: React.ReactNode,
    description?: React.ReactNode,
    stackOnMobile = false,
  ) => {
    const stacked = isMobile && stackOnMobile;
    return (
      <div
        style={{
          display: 'flex',
          flexDirection: stacked ? 'column' : 'row',
          alignItems: stacked ? 'stretch' : 'center',
          justifyContent: 'space-between',
          gap: stacked ? 10 : isMobile ? 12 : 16,
          padding: isPageMode
            ? isMobile
              ? '14px 16px'
              : '15px 24px'
            : isMobile
              ? '13px 14px'
              : '13px 18px',
          minHeight: 54,
        }}
      >
        <div style={{ minWidth: 0, flex: 1 }}>
          <div style={{ fontSize: 13.5, fontWeight: 400, color: palette.textPrimary, lineHeight: 1.4 }}>
            {label}
          </div>
          {description && (
            <div
              style={{
                fontSize: 12,
                color: palette.textSecondary,
                marginTop: 2,
                lineHeight: 1.4,
                wordBreak: 'break-word',
              }}
            >
              {description}
            </div>
          )}
        </div>
        <div
          style={{
            flexShrink: 0,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'flex-end',
            gap: isMobile ? 6 : 8,
            flexWrap: 'wrap',
          }}
        >
          {control}
        </div>
      </div>
    );
  };

  const renderPanelHeader = (title: React.ReactNode, icon?: React.ReactNode) => (
    <div
      style={{
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        marginBottom: 12,
        fontSize: 13.5,
        fontWeight: 600,
        color: mainText,
      }}
    >
      {icon}
      <span>{title}</span>
    </div>
  );

  const renderFormFooter = (okText: string, danger = false) => (
    <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 4 }}>
      <Button onClick={closePanel} disabled={submitting}>
        {t('common.cancel', '取消')}
      </Button>
      <Button type="primary" htmlType="submit" danger={danger} loading={submitting}>
        {okText}
      </Button>
    </div>
  );

  // ── 各安全项内联展开面板 ──
  const maintenancePasswordLocked = user?.role !== 'admin' && isSiteMaintenanceMode(settings);
  const renderPasswordPanel = () => (
    <div className="usm-inline-form">
      {renderPanelHeader(t('profile.modify_password', '修改密码'))}
      {maintenancePasswordLocked ? (
        <Alert
          type="warning"
          showIcon
          title={t('profile.maintenance_password_disabled', '站点当前处于关站维护模式，暂不支持修改登录密码。')}
        />
      ) : (
      <Form
        name={`${formPrefix}password`}
        key={`password-${rowSeq.password}`}
        layout="vertical"
        onFinish={handlePasswordSubmit}
      >
        <Form.Item
          name="old_password"
          label={t('profile.old_password', '原密码')}
          rules={[
            {
              required: true,
              min: 6,
              message: t('profile.verify_current_password', '请验证目前的登录密码'),
            },
          ]}
        >
          <Input.Password placeholder={t('profile.enter_old_password', '请输入原密码以验证身份')} />
        </Form.Item>
        <Form.Item
          name="password"
          label={t('profile.password', '设定密码')}
          rules={[{ required: true, min: 6 }]}
        >
          <Input.Password placeholder={t('profile.enter_new_password', '请输入新密码')} />
        </Form.Item>
        <Form.Item
          name="confirm"
          label={t('login.confirm_password', '确认新密码')}
          dependencies={['password']}
          rules={[
            { required: true, message: t('auth.confirm_password_required') },
            ({ getFieldValue }) => ({
              validator(_, value) {
                return !value || getFieldValue('password') === value
                  ? Promise.resolve()
                  : Promise.reject(new Error(t('auth.passwords_not_match')));
              },
            }),
          ]}
        >
          <Input.Password placeholder={t('auth.confirm_password_placeholder')} />
        </Form.Item>
        {user?.totp_enabled === 1 && (
          <Form.Item
            name="totp_code"
            label={t('login.totp_code_label', '两步验证动态口令 (2FA)')}
            rules={[
              {
                required: true,
                message: t('login.totp_code_required', '请输入 6 位动态验证码或恢复代码'),
              },
            ]}
            extra={t(
              'login.totp_code_hint',
              '请打开身份验证器 App 查看 6 位动态口令；若手机不在身边，可输入一次性恢复代码。',
            )}
          >
            <Input
              prefix={<SafetyCertificateOutlined style={{ color: '#faad14' }} />}
              placeholder={t('login.totp_code_placeholder', '请输入 6 位动态验证码或恢复代码')}
              maxLength={16}
              autoComplete="one-time-code"
            />
          </Form.Item>
        )}
        {renderFormFooter(t('common.save', '保存'))}
      </Form>
      )}
    </div>
  );

  const renderTotpPanel = (mode: TotpSubMode) => {
    if (mode === 'totp_setup' && totpSetupData) {
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {renderPanelHeader(
            t('profile.totp_setup_modal_title', '启用两步验证 (2FA / TOTP)'),
            <SafetyCertificateOutlined style={{ color: '#10b981' }} />,
          )}
          <Alert
            type="info"
            showIcon
            message={t(
              'profile.totp_setup_guide',
              '请使用 Google Authenticator、Microsoft Authenticator、Ente Auth 或 1Password 等身份验证器扫描下方二维码，或手动输入密钥。',
            )}
          />
          <div
            style={{
              display: 'flex',
              flexDirection: isMobile ? 'column' : 'row',
              alignItems: isMobile ? 'center' : 'stretch',
              gap: 14,
            }}
          >
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 6,
                flexShrink: 0,
              }}
            >
              <div
                style={{
                  background: '#ffffff',
                  padding: 10,
                  borderRadius: 8,
                  border: '1px solid #e4e4e7',
                }}
              >
                <QRCode
                  type="canvas"
                  value={totpSetupData.otpauth_url}
                  size={isMobile ? 156 : 144}
                  bordered={false}
                  color="#000000"
                  bgColor="#ffffff"
                />
              </div>
              <Text
                type="secondary"
                style={{
                  fontSize: 11.5,
                  maxWidth: 168,
                  textAlign: 'center',
                  wordBreak: 'break-all',
                }}
              >
                {t('profile.totp_account_label', '绑定账户')}: {totpSetupData.account_label}
              </Text>
            </div>

            <div
              style={{
                flex: 1,
                minWidth: 0,
                width: isMobile ? '100%' : undefined,
                display: 'flex',
                flexDirection: 'column',
                justifyContent: 'space-between',
                gap: 12,
              }}
            >
              <div
                style={{
                  padding: '10px 12px',
                  borderRadius: 8,
                  background: isLight ? '#f4f4f5' : '#1f1f23',
                  border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                }}
              >
                <div style={{ overflow: 'hidden', minWidth: 0, flex: 1 }}>
                  <div style={{ fontSize: 12, color: subText }}>
                    {t('profile.totp_manual_secret_label', '无法扫码？手动输入密钥 (Setup Key)')}
                  </div>
                  <div
                    style={{
                      fontFamily: 'monospace',
                      fontWeight: 600,
                      fontSize: 13,
                      color: mainText,
                      wordBreak: 'break-all',
                      marginTop: 2,
                    }}
                  >
                    {totpSetupData.secret}
                  </div>
                </div>
                <Button
                  style={{ flexShrink: 0 }}
                  icon={<CopyOutlined />}
                  onClick={async () => {
                    const ok = await copyToClipboard(totpSetupData.secret);
                    if (ok) {
                      message.success(t('common.copied', '已复制'));
                    } else {
                      message.error(t('common.copy_failed', '复制失败'));
                    }
                  }}
                >
                  {t('common.copy', '复制')}
                </Button>
              </div>

              <div>
                <div style={{ marginBottom: 6, fontSize: 12.5, fontWeight: 500, color: subText }}>
                  {t('profile.totp_enter_6digit_label', '输入验证器显示的 6 位数字验证码')}
                </div>
                <Input
                  prefix={<KeyOutlined />}
                  placeholder={t('profile.totp_enter_6digit_placeholder', '请输入 6 位动态验证码')}
                  maxLength={6}
                  value={totpCodeInput}
                  onChange={(e) => setTotpCodeInput(e.target.value.replace(/\s+/g, ''))}
                  onPressEnter={() => void handleEnableTotp()}
                />
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 2 }}>
            <Button onClick={closePanel} disabled={totpSubmitting}>
              {t('common.cancel', '取消')}
            </Button>
            <Button type="primary" loading={totpSubmitting} onClick={() => void handleEnableTotp()}>
              {t('profile.totp_verify_and_enable_btn', '验证并启用')}
            </Button>
          </div>
        </div>
      );
    }

    if (mode === 'totp_backup_codes') {
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {renderPanelHeader(
            t('profile.totp_backup_codes_modal_title', '请妥善保存两步验证恢复代码'),
            <SafetyCertificateOutlined style={{ color: '#10b981' }} />,
          )}
          <Alert
            type="warning"
            showIcon
            message={t('profile.totp_backup_codes_warning_title', '请立即保存这 8 组恢复代码')}
            description={t(
              'profile.totp_backup_codes_warning_desc',
              '当您更换或丢失手机、无法打开验证器 App 时，可以使用任意一组恢复代码完成登录或直接解绑两步验证。每组恢复代码仅可使用一次，关闭本窗口后将不再显示明文。',
            )}
          />
          <div style={{ fontSize: 12, color: subText }}>
            {t('profile.account', '账号')}: {user?.username} (UID: {user?.uid})
          </div>
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
              gap: isMobile ? 8 : 10,
              padding: isMobile ? 10 : 14,
              borderRadius: 8,
              background: isLight ? '#f4f4f5' : '#18181b',
              border: isLight ? '1px solid #e4e4e7' : '1px solid #27272a',
            }}
          >
            {totpBackupCodes.map((code) => (
              <div
                key={code}
                style={{
                  fontFamily: 'monospace',
                  fontSize: isMobile ? 13.5 : 14.5,
                  fontWeight: 600,
                  letterSpacing: '0.05em',
                  textAlign: 'center',
                  padding: isMobile ? '6px 6px' : '6px 10px',
                  borderRadius: 6,
                  background: isLight ? '#ffffff' : '#27272a',
                  color: mainText,
                  border: isLight ? '1px solid #e4e4e7' : '1px solid #3f3f46',
                }}
              >
                {code}
              </div>
            ))}
          </div>
          {isMobile ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8, width: '100%' }}>
              <div style={{ display: 'flex', gap: 8 }}>
                <Button
                  style={{ flex: 1 }}
                  icon={<CopyOutlined />}
                  onClick={() => void handleCopyBackupCodes()}
                >
                  {t('profile.totp_copy_codes_btn', '一键复制')}
                </Button>
                <Button
                  style={{ flex: 1 }}
                  icon={<DownloadOutlined />}
                  onClick={handleDownloadBackupCodes}
                >
                  {t('profile.totp_download_codes_btn', '下载 .txt')}
                </Button>
              </div>
              <Button type="primary" block onClick={closePanel}>
                {t('profile.totp_saved_done_btn', '我已妥善保存')}
              </Button>
            </div>
          ) : (
            <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
              <Space>
                <Button icon={<CopyOutlined />} onClick={() => void handleCopyBackupCodes()}>
                  {t('profile.totp_copy_codes_btn', '一键复制')}
                </Button>
                <Button icon={<DownloadOutlined />} onClick={handleDownloadBackupCodes}>
                  {t('profile.totp_download_codes_btn', '下载 .txt')}
                </Button>
                <Button type="primary" onClick={closePanel}>
                  {t('profile.totp_saved_done_btn', '我已妥善保存')}
                </Button>
              </Space>
            </div>
          )}
        </div>
      );
    }

    if (mode === 'totp_pause' || mode === 'totp_disable' || mode === 'totp_regenerate') {
      const modeTitle =
        mode === 'totp_pause'
          ? t('profile.totp_pause_modal_title', '停用两步验证 (2FA)')
          : mode === 'totp_disable'
            ? t('profile.totp_disable_modal_title', '解绑两步验证 (2FA)')
            : t('profile.totp_regen_modal_title', '重新生成恢复代码');

      const alertDesc =
        mode === 'totp_pause'
          ? t(
              'profile.totp_pause_desc',
              '停用后登录将暂时不再校验两步验证，但系统会保留您已绑定的验证器密钥和剩余恢复代码，后续可随时一键恢复启用（无需重新扫码）。',
            )
          : mode === 'totp_disable'
            ? t(
                'profile.totp_disable_desc',
                '解绑后登录将不再需要两步验证，当前绑定的验证器密钥和剩余恢复代码将被彻底清空。',
              )
            : t(
                'profile.totp_regen_desc',
                '重新生成后，原有的恢复代码将立即全部作废，系统会为您生成全新的 8 组一次性恢复代码。',
              );

      const submitAction = () => {
        if (mode === 'totp_pause') void handlePauseTotp();
        else if (mode === 'totp_disable') void handleDisableTotp();
        else void handleRegenerateBackupCodes();
      };

      const confirmLabel =
        mode === 'totp_pause'
          ? t('profile.totp_confirm_pause_btn', '确认停用')
          : mode === 'totp_disable'
            ? t('profile.totp_confirm_disable_btn', '确认解绑')
            : t('profile.totp_confirm_regen_btn', '验证并重新生成');

      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {renderPanelHeader(
            modeTitle,
            <SafetyCertificateOutlined
              style={{ color: mode === 'totp_disable' ? '#ef4444' : '#10b981' }}
            />,
          )}
          <Alert
            type={mode === 'totp_disable' ? 'warning' : 'info'}
            showIcon
            message={alertDesc}
          />
          <div style={{ fontSize: 12, color: subText }}>
            {t('profile.account', '账号')}: {user?.username} (UID: {user?.uid})
          </div>
          <div>
            <div style={{ marginBottom: 6, fontSize: 12.5, fontWeight: 500, color: subText }}>
              {t('profile.totp_verify_label', '安全验证（输入 6 位动态验证码 或 8 位恢复代码）')}
            </div>
            <Input
              prefix={<KeyOutlined />}
              placeholder={t('profile.totp_verify_placeholder', '例如 123456 或 abcd-ef12')}
              maxLength={16}
              value={totpCodeInput}
              onChange={(e) => setTotpCodeInput(e.target.value)}
              onPressEnter={submitAction}
            />
          </div>
          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8, marginTop: 2 }}>
            <Button onClick={closePanel} disabled={totpSubmitting}>
              {t('common.cancel', '取消')}
            </Button>
            <Button
              type="primary"
              danger={mode === 'totp_disable'}
              loading={totpSubmitting}
              onClick={submitAction}
            >
              {confirmLabel}
            </Button>
          </div>
        </div>
      );
    }

    return null;
  };

  const renderRebindSteps = (currentStep: RebindStep, step1Label: string, step2Label: string) => {
    const isStep1Done = currentStep === 'bind_new';
    const activeBg = isLight ? 'rgba(9, 9, 11, 0.08)' : 'rgba(255, 255, 255, 0.12)';
    const inactiveBg = isLight ? 'rgba(9, 9, 11, 0.03)' : 'rgba(255, 255, 255, 0.04)';
    const doneBg = 'rgba(16, 185, 129, 0.12)';
    return (
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: 8,
          marginBottom: 12,
        }}
      >
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 6,
            padding: '3px 10px',
            borderRadius: 999,
            fontSize: 12,
            fontWeight: 500,
            background: isStep1Done ? doneBg : activeBg,
            color: isStep1Done ? '#10b981' : mainText,
          }}
        >
          {isStep1Done ? <CheckCircleFilled style={{ fontSize: 12 }} /> : <span>1.</span>}
          <span>{step1Label}</span>
        </span>
        <span style={{ fontSize: 12, color: palette.textMuted }}>→</span>
        <span
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 6,
            padding: '3px 10px',
            borderRadius: 999,
            fontSize: 12,
            fontWeight: 500,
            background: isStep1Done ? activeBg : inactiveBg,
            color: isStep1Done ? mainText : palette.textMuted,
          }}
        >
          <span>2.</span>
          <span>{step2Label}</span>
        </span>
      </div>
    );
  };

  const renderBindMobilePanel = () => {
    if (hasRealMobile && user?.mobile && mobileStep === 'verify_old') {
      return (
        <div className="usm-inline-form">
          {renderPanelHeader(t('profile.rebind_mobile_title', '换绑手机号'))}
          {renderRebindSteps(
            'verify_old',
            t('profile.rebind_mobile_step1', '验证原手机号'),
            t('profile.rebind_mobile_step2', '绑定新手机号'),
          )}
          <div
            style={{
              padding: '8px 12px',
              borderRadius: 8,
              marginBottom: 12,
              fontSize: 12.5,
              color: subText,
              background: isLight ? 'rgba(9, 9, 11, 0.03)' : 'rgba(255, 255, 255, 0.04)',
              border: `1px solid ${palette.rowDivider}`,
            }}
          >
            {t('profile.current_mobile', '当前手机号')}:{' '}
            <span style={{ color: mainText, fontWeight: 500 }}>{user.mobile}</span>
          </div>
          <Form
            name={`${formPrefix}verify_old_mobile`}
            key={`verify_old_mobile-${rowSeq.mobile}`}
            layout="vertical"
            onFinish={handleVerifyCurrentMobile}
          >
            <Form.Item
              name="old_code"
              label={t('profile.old_mobile_code', '原手机验证码')}
              rules={[{ required: true, message: t('auth.code_required', '请输入验证码') }]}
            >
              <Input
                prefix={<SafetyOutlined />}
                placeholder={t('profile.enter_old_code', '输入原验证码')}
                maxLength={6}
                autoComplete="one-time-code"
                suffix={
                  <button
                    type="button"
                    className="usm-input-code-btn"
                    disabled={countdowns.old_mobile > 0 || sendingCodeKey === 'old_mobile'}
                    onClick={() => void sendCurrentBoundCode('mobile', 'old_mobile')}
                  >
                    {countdowns.old_mobile > 0 ? `${countdowns.old_mobile}s` : t('auth.send_code')}
                  </button>
                }
              />
            </Form.Item>
            {renderFormFooter(t('profile.verify_and_next', '验证并下一步'))}
          </Form>
        </div>
      );
    }

    const isRebind = hasRealMobile;
    return (
      <div className="usm-inline-form">
        {renderPanelHeader(
          isRebind
            ? t('profile.rebind_mobile_title', '换绑手机号')
            : t('profile.bind_mobile_title', '绑定手机号'),
        )}
        {isRebind && (
          <>
            {renderRebindSteps(
              'bind_new',
              t('profile.rebind_mobile_step1', '验证原手机号'),
              t('profile.rebind_mobile_step2', '绑定新手机号'),
            )}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                padding: '8px 12px',
                borderRadius: 8,
                marginBottom: 12,
                fontSize: 12.5,
                color: '#10b981',
                background: 'rgba(16, 185, 129, 0.08)',
                border: '1px solid rgba(16, 185, 129, 0.22)',
              }}
            >
              <CheckCircleFilled style={{ fontSize: 13, flexShrink: 0 }} />
              <span>
                {t(
                  'profile.rebind_mobile_verified_hint',
                  '原手机号已验证通过，请在 10 分钟内输入新手机号完成换绑',
                )}
              </span>
            </div>
          </>
        )}
        <Form
          name={`${formPrefix}bind_new_mobile`}
          key={`bind_new_mobile-${rowSeq.mobile}`}
          layout="vertical"
          onFinish={handleBindMobile}
        >
          <Form.Item
            name="mobile"
            label={
              isRebind
                ? t('profile.new_mobile_label', '新手机号')
                : t('profile.mobile', '手机号')
            }
            rules={[{ required: true, message: t('auth.mobile_required', '请输入手机号') }]}
          >
            <Input
              prefix={<MobileOutlined />}
              placeholder={
                isRebind
                  ? t('profile.new_mobile_placeholder', '输入新手机号')
                  : t('profile.mobile_placeholder', '请输入手机号')
              }
              autoComplete="tel"
            />
          </Form.Item>
          <Form.Item noStyle shouldUpdate={(prev, cur) => prev.mobile !== cur.mobile}>
            {({ getFieldValue }) => (
              <Form.Item
                name="code"
                label={
                  isRebind
                    ? t('profile.new_mobile_code', '新手机验证码')
                    : t('auth.verification_code', '验证码')
                }
                rules={[{ required: true, message: t('auth.code_required', '请输入验证码') }]}
              >
                <Input
                  prefix={<SafetyOutlined />}
                  placeholder={
                    isRebind
                      ? t('profile.enter_new_code', '输入新验证码')
                      : t('auth.code_placeholder', '请输入验证码')
                  }
                  maxLength={6}
                  autoComplete="one-time-code"
                  suffix={
                    <button
                      type="button"
                      className="usm-input-code-btn"
                      disabled={countdowns.new_mobile > 0 || sendingCodeKey === 'new_mobile'}
                      onClick={() => {
                        const val = String(getFieldValue('mobile') || '');
                        void sendNewTargetCode(val, 'mobile', 'new_mobile');
                      }}
                    >
                      {countdowns.new_mobile > 0
                        ? `${countdowns.new_mobile}s`
                        : t('auth.send_code')}
                    </button>
                  }
                />
              </Form.Item>
            )}
          </Form.Item>
          {renderFormFooter(t('profile.confirm_bind', '确认绑定'))}
        </Form>
      </div>
    );
  };

  const renderBindEmailPanel = () => {
    if (hasRealEmail && user?.email && emailStep === 'verify_old') {
      return (
        <div className="usm-inline-form">
          {renderPanelHeader(t('profile.rebind_email_title', '换绑邮箱'))}
          {renderRebindSteps(
            'verify_old',
            t('profile.rebind_email_step1', '验证原邮箱'),
            t('profile.rebind_email_step2', '绑定新邮箱'),
          )}
          <div
            style={{
              padding: '8px 12px',
              borderRadius: 8,
              marginBottom: 12,
              fontSize: 12.5,
              color: subText,
              background: isLight ? 'rgba(9, 9, 11, 0.03)' : 'rgba(255, 255, 255, 0.04)',
              border: `1px solid ${palette.rowDivider}`,
            }}
          >
            {t('profile.current_email', '当前邮箱')}:{' '}
            <span style={{ color: mainText, fontWeight: 500 }}>{user.email}</span>
          </div>
          <Form
            name={`${formPrefix}verify_old_email`}
            key={`verify_old_email-${rowSeq.email}`}
            layout="vertical"
            onFinish={handleVerifyCurrentEmail}
          >
            <Form.Item
              name="old_code"
              label={t('profile.old_email_code', '原邮箱验证码')}
              rules={[{ required: true, message: t('auth.code_required', '请输入验证码') }]}
            >
              <Input
                prefix={<SafetyOutlined />}
                placeholder={t('profile.enter_old_code', '输入原验证码')}
                maxLength={6}
                autoComplete="one-time-code"
                suffix={
                  <button
                    type="button"
                    className="usm-input-code-btn"
                    disabled={countdowns.old_email > 0 || sendingCodeKey === 'old_email'}
                    onClick={() => void sendCurrentBoundCode('email', 'old_email')}
                  >
                    {countdowns.old_email > 0 ? `${countdowns.old_email}s` : t('auth.send_code')}
                  </button>
                }
              />
            </Form.Item>
            {renderFormFooter(t('profile.verify_and_next', '验证并下一步'))}
          </Form>
        </div>
      );
    }

    const isRebind = hasRealEmail;
    return (
      <div className="usm-inline-form">
        {renderPanelHeader(
          isRebind
            ? t('profile.rebind_email_title', '换绑邮箱')
            : t('profile.bind_email_title', '绑定邮箱'),
        )}
        {isRebind && (
          <>
            {renderRebindSteps(
              'bind_new',
              t('profile.rebind_email_step1', '验证原邮箱'),
              t('profile.rebind_email_step2', '绑定新邮箱'),
            )}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 8,
                padding: '8px 12px',
                borderRadius: 8,
                marginBottom: 12,
                fontSize: 12.5,
                color: '#10b981',
                background: 'rgba(16, 185, 129, 0.08)',
                border: '1px solid rgba(16, 185, 129, 0.22)',
              }}
            >
              <CheckCircleFilled style={{ fontSize: 13, flexShrink: 0 }} />
              <span>
                {t(
                  'profile.rebind_email_verified_hint',
                  '原邮箱已验证通过，请在 10 分钟内输入新邮箱完成换绑',
                )}
              </span>
            </div>
          </>
        )}
        <Form
          name={`${formPrefix}bind_new_email`}
          key={`bind_new_email-${rowSeq.email}`}
          layout="vertical"
          onFinish={handleBindEmail}
        >
          <Form.Item
            name="email"
            label={
              isRebind ? t('profile.new_email_label', '新邮箱') : t('profile.email', '邮箱')
            }
            rules={[
              { required: true, type: 'email', message: t('auth.email_required', '请输入邮箱') },
            ]}
          >
            <Input
              prefix={<MailOutlined />}
              placeholder={
                isRebind
                  ? t('profile.new_email_placeholder', '输入新邮箱')
                  : t('profile.email_placeholder', '请输入邮箱地址')
              }
              autoComplete="email"
            />
          </Form.Item>
          <Form.Item noStyle shouldUpdate={(prev, cur) => prev.email !== cur.email}>
            {({ getFieldValue }) => (
              <Form.Item
                name="code"
                label={
                  isRebind
                    ? t('profile.new_email_code', '新邮箱验证码')
                    : t('auth.verification_code', '验证码')
                }
                rules={[{ required: true, message: t('auth.code_required', '请输入验证码') }]}
              >
                <Input
                  prefix={<SafetyOutlined />}
                  placeholder={
                    isRebind
                      ? t('profile.enter_new_code', '输入新验证码')
                      : t('auth.code_placeholder', '请输入验证码')
                  }
                  maxLength={6}
                  autoComplete="one-time-code"
                  suffix={
                    <button
                      type="button"
                      className="usm-input-code-btn"
                      disabled={countdowns.new_email > 0 || sendingCodeKey === 'new_email'}
                      onClick={() => {
                        const val = String(getFieldValue('email') || '');
                        void sendNewTargetCode(val, 'email', 'new_email');
                      }}
                    >
                      {countdowns.new_email > 0
                        ? `${countdowns.new_email}s`
                        : t('auth.send_code')}
                    </button>
                  }
                />
              </Form.Item>
            )}
          </Form.Item>
          {renderFormFooter(t('profile.confirm_bind', '确认绑定'))}
        </Form>
      </div>
    );
  };

  const renderUnbindPanel = (provider: 'wechat' | 'google', formKey: string) => (
    <div className="usm-inline-form">
      {renderPanelHeader(t('profile.unbind_confirm', '确认解绑该账号吗？'))}
      <Form
        name={`${formPrefix}unbind_${provider}`}
        key={formKey}
        layout="vertical"
        onFinish={(values) => void handleUnbindSubmit(provider, values)}
      >
        <Form.Item
          name="password"
          label={t('profile.unbind_password', '请输入登录密码确认解绑')}
          rules={[{ required: true, message: t('auth.password_required', '请输入密码') }]}
        >
          <Input.Password placeholder={t('profile.unbind_password', '请输入登录密码')} />
        </Form.Item>
        {renderFormFooter(t('profile.unbind_ok', '确认解绑'), true)}
      </Form>
    </div>
  );

  const renderWechatPanel = (mode: WechatSubMode) => {
    if (mode === 'unbind_wechat') {
      return renderUnbindPanel('wechat', `unbind_wechat-${rowSeq.wechat}`);
    }
    return (
      <div>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            marginBottom: 8,
          }}
        >
          <span style={{ fontSize: 13.5, fontWeight: 600, color: mainText }}>
            {wechatBindStep === 'verify'
              ? t('profile.verify_wechat_identity', '验证当前微信身份')
              : t('profile.bind_wechat', '绑定微信')}
          </span>
          <Button onClick={closePanel}>
            {t('common.cancel', '取消')}
          </Button>
        </div>
        <div style={{ textAlign: 'center', padding: '4px 0 6px' }}>
          {wechatBindState ? (
            <div style={{ maxWidth: '100%', overflowX: 'auto' }}>
              <WechatQR
                key={wechatQRKey}
                appId={settings?.wechat_oauth_app_id || ''}
                redirectUri={`${settings?.wechat_oauth_callback_domain || window.location.origin}/api/v1/user/bind/wechat/callback`}
                state={wechatBindState}
              />
            </div>
          ) : (
            <div style={{ padding: '32px 0', color: '#8c8c8c' }}>{t('common.loading')}</div>
          )}
          <div style={{ marginTop: 6, color: mainText, fontSize: 13.5 }}>
            {wechatBindStep === 'verify'
              ? t('profile.scan_current_wechat')
              : t('profile.scan_new_wechat')}
          </div>
          <div style={{ color: '#8c8c8c', fontSize: 12, marginTop: 4 }}>
            "{settings?.site?.name}"
          </div>
        </div>
      </div>
    );
  };

  const renderGooglePanel = (mode: GoogleSubMode) => {
    if (mode === 'unbind_google') {
      return renderUnbindPanel('google', `unbind_google-${rowSeq.google}`);
    }
    return (
      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <Alert
          type="success"
          showIcon
          message={t('auth.identity_verified', '身份验证通过')}
          description={t(
            'auth.google_bind_confirm_text',
            '请点击下方按钮前往 Google 选择新账号完成绑定',
          )}
        />
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
          <Button onClick={closePanel} disabled={submitting}>
            {t('common.cancel', '取消')}
          </Button>
          <Button
            type="primary"
            loading={submitting}
            onClick={() => requestGoogleOauth('bind')}
          >
            {t('auth.go_to_bind', '前往绑定')}
          </Button>
        </div>
      </div>
    );
  };

  const isTotpExpanded =
    expandedPanel === 'totp_setup' ||
    expandedPanel === 'totp_backup_codes' ||
    expandedPanel === 'totp_pause' ||
    expandedPanel === 'totp_disable' ||
    expandedPanel === 'totp_regenerate';

  interface SecurityRowItem {
    key: RowKey;
    header: React.ReactNode;
    isOpen: boolean;
    subKey: string;
    renderPanel: () => React.ReactNode;
  }

  const cancelIcon = <CloseOutlined style={{ fontSize: 12 }} />;
  const cancelLabel = t('common.cancel', '取消');

  const items: Array<SecurityRowItem | null> = [
    {
      key: 'password',
      header: buildRowHeader(
        t('profile.password', '设定密码'),
        <ActionPillButton
          active={expandedPanel === 'password'}
          icon={expandedPanel === 'password' ? cancelIcon : <EditOutlined style={{ fontSize: 12.5 }} />}
          label={
            maintenancePasswordLocked
              ? t('profile.maintenance_paused', '维护暂停')
              : expandedPanel === 'password'
                ? cancelLabel
                : t('profile.edit', '修改')
          }
          disabled={maintenancePasswordLocked}
          onClick={() => {
            if (maintenancePasswordLocked) {
              message.warning(t('profile.maintenance_password_disabled', '站点当前处于关站维护模式，暂不支持修改登录密码'));
              return;
            }
            togglePanel('password');
          }}
        />,
        '********',
      ),
      isOpen: expandedPanel === 'password',
      subKey: 'password',
      renderPanel: renderPasswordPanel,
    },
    totpEnabledCfg
      ? {
          key: 'totp',
          header: buildRowHeader(
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
              <span>{t('profile.totp_2fa', '两步验证 (2FA)')}</span>
              <span
                style={{
                  fontSize: 11.5,
                  padding: '1px 8px',
                  borderRadius: 999,
                  color:
                    totpState === 1 ? '#10b981' : totpState === 2 ? '#f59e0b' : palette.textMuted,
                  background:
                    totpState === 1
                      ? 'rgba(16, 185, 129, 0.12)'
                      : totpState === 2
                        ? 'rgba(245, 158, 11, 0.12)'
                        : isLight
                          ? 'rgba(0, 0, 0, 0.05)'
                          : 'rgba(255, 255, 255, 0.06)',
                }}
              >
                {totpStatusText}
              </span>
            </span>,
            totpState === 1 ? (
              <>
                <ActionPillButton
                  active={expandedPanel === 'totp_pause'}
                  icon={expandedPanel === 'totp_pause' ? cancelIcon : <PauseCircleOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'totp_pause' ? cancelLabel : t('profile.totp_pause_btn', '停用')}
                  onClick={() => togglePanel('totp_pause')}
                />
                <ActionPillButton
                  active={expandedPanel === 'totp_regenerate'}
                  icon={expandedPanel === 'totp_regenerate' ? cancelIcon : <ReloadOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'totp_regenerate' ? cancelLabel : t('profile.totp_regen_codes_btn', '重置恢复码')}
                  onClick={() => togglePanel('totp_regenerate')}
                />
                <ActionPillButton
                  danger
                  active={expandedPanel === 'totp_disable'}
                  icon={expandedPanel === 'totp_disable' ? cancelIcon : <DisconnectOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'totp_disable' ? cancelLabel : t('profile.unbind', '解绑')}
                  onClick={() => togglePanel('totp_disable')}
                />
              </>
            ) : totpState === 2 ? (
              <>
                <ActionPillButton
                  icon={<SafetyCertificateOutlined style={{ fontSize: 12.5 }} />}
                  label={t('profile.totp_enable_btn', '启用')}
                  disabled={totpSubmitting}
                  onClick={() => void handleResumeTotp()}
                />
                <ActionPillButton
                  active={expandedPanel === 'totp_regenerate'}
                  icon={expandedPanel === 'totp_regenerate' ? cancelIcon : <ReloadOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'totp_regenerate' ? cancelLabel : t('profile.totp_regen_codes_btn', '重置恢复码')}
                  onClick={() => togglePanel('totp_regenerate')}
                />
                <ActionPillButton
                  danger
                  active={expandedPanel === 'totp_disable'}
                  icon={expandedPanel === 'totp_disable' ? cancelIcon : <DisconnectOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'totp_disable' ? cancelLabel : t('profile.unbind', '解绑')}
                  onClick={() => togglePanel('totp_disable')}
                />
              </>
            ) : (
              <ActionPillButton
                active={expandedPanel === 'totp_setup'}
                icon={expandedPanel === 'totp_setup' ? cancelIcon : <SafetyCertificateOutlined style={{ fontSize: 12.5 }} />}
                label={expandedPanel === 'totp_setup' ? cancelLabel : t('profile.totp_enable_btn', '启用')}
                disabled={totpSubmitting}
                onClick={toggleTotpSetup}
              />
            ),
            totpDesc,
            totpState === 1 || totpState === 2,
          ),
          isOpen: isTotpExpanded,
          subKey: totpMode,
          renderPanel: () => renderTotpPanel(totpMode),
        }
      : null,
    loginCfg?.enable_mobile_login
      ? {
          key: 'mobile',
          header: buildRowHeader(
            t('profile.mobile', '手机号'),
            <ActionPillButton
              active={expandedPanel === 'bind_mobile'}
              icon={
                expandedPanel === 'bind_mobile'
                  ? cancelIcon
                  : hasRealMobile
                    ? <SwapOutlined style={{ fontSize: 12.5 }} />
                    : <LinkOutlined style={{ fontSize: 12.5 }} />
              }
              label={
                expandedPanel === 'bind_mobile'
                  ? cancelLabel
                  : hasRealMobile
                    ? t('profile.rebind', '换绑')
                    : t('profile.bind', '绑定')
              }
              onClick={() => togglePanel('bind_mobile')}
            />,
            hasRealMobile ? user?.mobile : t('profile.not_bound', '未绑定'),
          ),
          isOpen: expandedPanel === 'bind_mobile',
          subKey: `bind_mobile_${hasRealMobile ? mobileStep : 'first'}`,
          renderPanel: renderBindMobilePanel,
        }
      : null,
    loginCfg?.enable_email_login
      ? {
          key: 'email',
          header: buildRowHeader(
            t('profile.email', '邮箱'),
            <ActionPillButton
              active={expandedPanel === 'bind_email'}
              icon={
                expandedPanel === 'bind_email'
                  ? cancelIcon
                  : hasRealEmail
                    ? <SwapOutlined style={{ fontSize: 12.5 }} />
                    : <LinkOutlined style={{ fontSize: 12.5 }} />
              }
              label={
                expandedPanel === 'bind_email'
                  ? cancelLabel
                  : hasRealEmail
                    ? t('profile.rebind', '换绑')
                    : t('profile.bind', '绑定')
              }
              onClick={() => togglePanel('bind_email')}
            />,
            hasRealEmail ? user?.email : t('profile.not_bound', '未绑定'),
          ),
          isOpen: expandedPanel === 'bind_email',
          subKey: `bind_email_${hasRealEmail ? emailStep : 'first'}`,
          renderPanel: renderBindEmailPanel,
        }
      : null,
    loginCfg?.enable_wechat_login
      ? {
          key: 'wechat',
          header: buildRowHeader(
            t('profile.wechat', '微信账号'),
            <>
              <ActionPillButton
                active={expandedPanel === 'bind_wechat'}
                icon={
                  expandedPanel === 'bind_wechat'
                    ? cancelIcon
                    : user?.wechat_id
                      ? <SwapOutlined style={{ fontSize: 12.5 }} />
                      : <LinkOutlined style={{ fontSize: 12.5 }} />
                }
                label={
                  expandedPanel === 'bind_wechat'
                    ? cancelLabel
                    : user?.wechat_id
                      ? t('profile.rebind', '换绑')
                      : t('profile.bind', '绑定')
                }
                onClick={() => togglePanel('bind_wechat')}
              />
              {user?.wechat_id && (
                <ActionPillButton
                  danger
                  active={expandedPanel === 'unbind_wechat'}
                  icon={expandedPanel === 'unbind_wechat' ? cancelIcon : <DisconnectOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'unbind_wechat' ? cancelLabel : t('profile.unbind', '解绑')}
                  onClick={() => togglePanel('unbind_wechat')}
                />
              )}
            </>,
            user?.wechat_id
              ? `${t('profile.bound', '已绑定')}${user.wechat_name ? ` (${user.wechat_name})` : ''}`
              : t('profile.not_bound', '未绑定'),
          ),
          isOpen: expandedPanel === 'bind_wechat' || expandedPanel === 'unbind_wechat',
          subKey: wechatMode,
          renderPanel: () => renderWechatPanel(wechatMode),
        }
      : null,
    loginCfg?.enable_google_login
      ? {
          key: 'google',
          header: buildRowHeader(
            t('profile.google', 'Google 账号'),
            <>
              <ActionPillButton
                active={expandedPanel === 'google_verified'}
                icon={
                  expandedPanel === 'google_verified'
                    ? cancelIcon
                    : user?.google_id
                      ? <SwapOutlined style={{ fontSize: 12.5 }} />
                      : <LinkOutlined style={{ fontSize: 12.5 }} />
                }
                label={
                  expandedPanel === 'google_verified'
                    ? cancelLabel
                    : user?.google_id
                      ? t('profile.rebind', '换绑')
                      : t('profile.bind', '绑定')
                }
                disabled={submitting}
                onClick={expandedPanel === 'google_verified' ? closePanel : handleGoogleBindClick}
              />
              {user?.google_id && (
                <ActionPillButton
                  danger
                  active={expandedPanel === 'unbind_google'}
                  icon={expandedPanel === 'unbind_google' ? cancelIcon : <DisconnectOutlined style={{ fontSize: 12.5 }} />}
                  label={expandedPanel === 'unbind_google' ? cancelLabel : t('profile.unbind', '解绑')}
                  onClick={() => togglePanel('unbind_google')}
                />
              )}
            </>,
            user?.google_id
              ? `${t('profile.bound', '已绑定')}${user.google_name ? ` (${user.google_name})` : ''}`
              : t('profile.not_bound', '未绑定'),
          ),
          isOpen: expandedPanel === 'google_verified' || expandedPanel === 'unbind_google',
          subKey: googleMode,
          renderPanel: () => renderGooglePanel(googleMode),
        }
      : null,
  ];

  const validItems = items.filter((item): item is SecurityRowItem => Boolean(item));

  const rowsListNode = validItems.map((item, idx) => (
    <div
      key={item.key}
      style={{
        borderTop: idx > 0 ? `1px solid ${palette.rowDivider}` : undefined,
      }}
    >
      {item.header}
      <InlineCollapsePanel
        open={item.isOpen}
        mounted={mountedRows[item.key]}
        isLight={isLight}
        isMobile={isMobile}
        isPageMode={isPageMode}
        dividerColor={palette.rowDivider}
        contentKey={item.subKey}
        maxWidth={isPageMode && item.subKey !== 'bind_wechat' ? 620 : undefined}
      >
        {item.renderPanel()}
      </InlineCollapsePanel>
    </div>
  ));

  if (isPageMode) {
    return (
      <ConfigProvider
        button={{ autoInsertSpace: false }}
        theme={getPageInlineButtonTheme(palette, isLight, isMobile)}
      >
        <div className={`usm-page-security${isMobile ? ' is-mobile' : ''}`}>
          <style>{buildPageInlineCss(palette, isLight)}</style>
          {rowsListNode}
        </div>
      </ConfigProvider>
    );
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <div style={{ fontSize: 13, fontWeight: 500, color: palette.textPrimary }}>
        {t('profile.security_settings', '安全设置')}
      </div>
      <div
        style={{
          borderRadius: USM_CONTROL_RADIUS,
          border: `1px solid ${palette.cardBorder}`,
          background: palette.cardBg,
          overflow: 'hidden',
        }}
      >
        {rowsListNode}
      </div>
    </div>
  );
};

export default AccountSecuritySection;
