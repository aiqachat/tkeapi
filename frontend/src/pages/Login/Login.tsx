/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import { useNavigate, Link, useSearchParams } from 'react-router-dom';
import { message } from 'antd';
import { 
  User, 
  Mail, 
  Phone, 
  Eye, 
  EyeOff, 
  Loader2,
  Lock,
  ShieldCheck,
  ShieldAlert
} from 'lucide-react';
import { WechatOutlined } from '@ant-design/icons';
import request from '../../utils/request';
import { apiErrMsg } from '../../utils/apiErr';
import { buildRegisterPath, resolveInviteParams, resolveMerchantCode } from '../../utils/inviteTracking';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { isCardPoolMode, isSiteMaintenanceMode } from '../../utils/siteMode';
import AuthLayout from '../../layouts/AuthLayout';
import SignedInEntryGate from './SignedInEntryGate';
import type { AuthMethodOption } from '../../layouts/AuthLayout';
import WechatQR from '../../components/WechatQR';
import GoogleIcon from '../../components/GoogleIcon';
import {
  appendRedirectParam,
  clearPendingAuthRedirect,
  resolvePostAuthRedirect,
  sanitizeRedirectPath,
  savePendingAuthRedirect,
  stripAuthParamsFromUrl,
} from '../../utils/safeRedirect';
import { playground2026LoginLanding } from '../../utils/siteDefaultLanding';
import { browserTimezone } from '../../utils/timedisplay';
import AccountPickModal from './AccountPickModal';
import TeamInviteAuthBanner from './TeamInviteAuthBanner';

const LOGIN_LOCKOUT_STORAGE_KEY = 'tokensbyte_user_login_lockout';
const LOGIN_LOCKOUT_MAX_LEVEL = 7;

interface LoginLockoutState {
  untilMs: number;
  lockLevel: number;
  failedAttempts: number;
  nextLockSecs: number | null;
  scope: 'account' | 'ip';
  identifier: string;
}

function readStoredLockout(): LoginLockoutState | null {
  try {
    const raw = sessionStorage.getItem(LOGIN_LOCKOUT_STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LoginLockoutState>;
    if (
      typeof parsed?.untilMs !== 'number' ||
      !Number.isFinite(parsed.untilMs) ||
      parsed.untilMs <= Date.now()
    ) {
      sessionStorage.removeItem(LOGIN_LOCKOUT_STORAGE_KEY);
      return null;
    }
    return {
      untilMs: parsed.untilMs,
      lockLevel: Math.max(1, Math.min(LOGIN_LOCKOUT_MAX_LEVEL, Number(parsed.lockLevel || 1))),
      failedAttempts: Math.max(0, Number(parsed.failedAttempts || 0)),
      nextLockSecs:
        typeof parsed.nextLockSecs === 'number' && parsed.nextLockSecs > 0
          ? parsed.nextLockSecs
          : null,
      scope: parsed.scope === 'ip' ? 'ip' : 'account',
      identifier: typeof parsed.identifier === 'string' ? parsed.identifier : '',
    };
  } catch {
    return null;
  }
}

function persistLockout(state: LoginLockoutState | null) {
  try {
    if (!state) {
      sessionStorage.removeItem(LOGIN_LOCKOUT_STORAGE_KEY);
    } else {
      sessionStorage.setItem(LOGIN_LOCKOUT_STORAGE_KEY, JSON.stringify(state));
    }
  } catch {
    // 忽略无痕模式等存储不可用场景，服务端仍为最终事实源
  }
}

function formatLockoutClock(totalSecs: number): string {
  const secs = Math.max(0, Math.ceil(totalSecs));
  const hours = Math.floor(secs / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  const rem = secs % 60;
  const pad = (n: number) => String(n).padStart(2, '0');
  return hours > 0 ? `${pad(hours)}:${pad(mins)}:${pad(rem)}` : `${pad(mins)}:${pad(rem)}`;
}

function parseLockoutFromError(
  error: unknown,
  identifier: string,
): { now: number; state: LoginLockoutState } | null {
  const errObj = (
    error as {
      response?: {
        data?: {
          error?: {
            error_code?: string;
            retry_after_secs?: number;
            lock_level?: number;
            failed_attempts?: number;
            next_lock_secs?: number;
            scope?: string;
          };
        };
      };
    }
  )?.response?.data?.error;
  const retrySecs = Number(errObj?.retry_after_secs || 0);
  if (errObj?.error_code !== 'LOGIN_LOCKED' || retrySecs <= 0) {
    return null;
  }
  const now = Date.now();
  return {
    now,
    state: {
      untilMs: now + retrySecs * 1000,
      lockLevel: Math.max(1, Math.min(LOGIN_LOCKOUT_MAX_LEVEL, Number(errObj.lock_level || 1))),
      failedAttempts: Math.max(0, Number(errObj.failed_attempts || 0)),
      nextLockSecs:
        typeof errObj.next_lock_secs === 'number' && errObj.next_lock_secs > 0
          ? errObj.next_lock_secs
          : null,
      scope: errObj.scope === 'ip' ? 'ip' : 'account',
      identifier: identifier.trim().toLowerCase(),
    },
  };
}

const Login: React.FC = () => {
  const { t, i18n } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [activeTab, setActiveTab] = useState('username');
  
  // 表单状态值
  const [usernameVal, setUsernameVal] = useState('');
  const [passwordVal, setPasswordVal] = useState('');
  const [showPassword, setShowPassword] = useState(false);
  const [wechatState, setWechatState] = useState('');
  const [wechatStateError, setWechatStateError] = useState('');
  const [wechatNonce, setWechatNonce] = useState(0);
  
  // 校验错误状态
  const [errors, setErrors] = useState<{ username?: string; password?: string }>({});
  const [formError, setFormError] = useState('');
  // 苹果式渐进安全锁定倒计时状态（刷新不丢失，后端为唯一事实源）
  const [lockout, setLockout] = useState<LoginLockoutState | null>(() => readStoredLockout());
  const [lockNowMs, setLockNowMs] = useState(() => Date.now());
  // 用于触发再次抖动的 key 状态
  const [shakeKey, setShakeKey] = useState(0);
  const [selectOpen, setSelectOpen] = useState(false);
  const [candidates, setCandidates] = useState<{ uid: string; username: string; nickname?: string | null }[]>([]);
  const [pendingOAuthCode, setPendingOAuthCode] = useState('');
  const [totpChallenge, setTotpChallenge] = useState<{ ticket: string; uid: string; username: string } | null>(null);
  const [totpCode, setTotpCode] = useState('');

  const navigate = useNavigate();
  const { token, user, setToken, setUser } = useAuthStore();
  const { settings, fetchSettings } = useSettingsStore();
  const [searchParams] = useSearchParams();

  useEffect(() => {
    const prefill = searchParams.get('identifier') || searchParams.get('email') || searchParams.get('mobile') || '';
    const type = searchParams.get('type') || '';
    if (prefill) setUsernameVal(prefill);
    if (type === 'email' || type === 'mobile' || type === 'username' || type === 'wechat') {
      setActiveTab(type);
    }
  }, [searchParams]);

  useEffect(() => {
    void fetchSettings(true);
  }, []);

  useEffect(() => {
    if (!lockout) return;
    const sync = () => {
      const now = Date.now();
      if (now >= lockout.untilMs) {
        setLockout(null);
        persistLockout(null);
      } else {
        setLockNowMs(now);
      }
    };
    sync();
    const timer = window.setInterval(sync, 1000);
    return () => window.clearInterval(timer);
  }, [lockout]);

  const getAgreementUrl = (type: 'tos' | 'privacy') => {
    const agreement = settings?.agreement;
    if (!agreement) return '#';
    const isZh = i18n.language.startsWith('zh');
    if (type === 'tos') {
      const mode = isZh ? agreement.tos_mode : agreement.tos_mode_en;
      if (mode === 'link') {
        const rawLink = isZh ? agreement.tos_link : (agreement.tos_link_en || agreement.tos_link);
        const link = String(rawLink || '').trim();
        return link ? (/^https?:\/\//i.test(link) || link.startsWith('/') ? link : `https://${link}`) : '#';
      }
      return isZh ? '/legal/terms' : '/legal/terms?lang=en';
    } else {
      const mode = isZh ? agreement.privacy_mode : agreement.privacy_mode_en;
      if (mode === 'link') {
        const rawLink = isZh ? agreement.privacy_link : (agreement.privacy_link_en || agreement.privacy_link);
        const link = String(rawLink || '').trim();
        return link ? (/^https?:\/\//i.test(link) || link.startsWith('/') ? link : `https://${link}`) : '#';
      }
      return isZh ? '/legal/privacy' : '/legal/privacy?lang=en';
    }
  };

  // OAuth 回调或管理员代入一键登录
  useEffect(() => {
    const code = searchParams.get('code');
    const rawHandoffKey = searchParams.get('handoff');
    // 仅允许管理员代入/团队视角约定的 imp_handoff_ 前缀，防止借 ?handoff=token 任意删除 localStorage 键
    const handoffKey = rawHandoffKey && rawHandoffKey.startsWith('imp_handoff_') ? rawHandoffKey : null;
    const oauthError = searchParams.get('oauth_error');
    const isImpersonate = searchParams.get('impersonate') === '1';
    const explicitRedirect = isImpersonate
      ? searchParams.get('redirect')
      : resolvePostAuthRedirect(searchParams);

    if (oauthError) {
      if (searchParams.get('type') === 'wechat') {
        setWechatNonce(n => n + 1);
      }
      stripAuthParamsFromUrl();
      setFormError(oauthError);
      setShakeKey(k => k + 1);
      return;
    }

    const goAfterAuth = async (profile?: { role?: string; user_group?: string; level_id?: string | number | null }) => {
      if (isImpersonate) {
        const redirectTo = sanitizeRedirectPath(explicitRedirect || '/dashboard');
        window.location.replace(redirectTo.startsWith('/') ? redirectTo : '/dashboard');
        return;
      }
      clearPendingAuthRedirect();
      if (explicitRedirect) {
        navigate(sanitizeRedirectPath(explicitRedirect), { replace: true });
        return;
      }
      if (profile?.role !== 'admin') {
        const landing = await playground2026LoginLanding(profile);
        if (landing) {
          navigate(landing, { replace: true });
          return;
        }
      }
      navigate('/dashboard', { replace: true });
    };

    const finishWithToken = (tok: string) => {
      setToken(tok, isImpersonate);
      stripAuthParamsFromUrl();
      request.get('/user/profile')
        .then((res: any) => {
          const inCardPool = isCardPoolMode(useSettingsStore.getState().settings);
          if (inCardPool && (!isImpersonate || !res?.admin_impersonated)) {
            useAuthStore.getState().logout();
            window.location.replace('/');
            return;
          }
          if (!isImpersonate && res?.role === 'admin') {
            useAuthStore.getState().logout();
            setFormError(t('auth.admin_cannot_login_here', '不支持登录用户'));
            setShakeKey(k => k + 1);
            return;
          }
          setLockout(null);
          persistLockout(null);
          setUser(res, isImpersonate);
          void goAfterAuth(res);
        })
        .catch((e) => {
          console.error('Auto login failed:', e);
          if (isCardPoolMode(useSettingsStore.getState().settings)) {
            useAuthStore.getState().logout();
            window.location.replace('/');
            return;
          }
          void goAfterAuth();
        });
    };

    if (handoffKey) {
      const tok = localStorage.getItem(handoffKey);
      localStorage.removeItem(handoffKey);
      if (tok) {
        finishWithToken(tok);
        return;
      }
      if (isCardPoolMode(useSettingsStore.getState().settings)) {
        window.location.replace('/');
        return;
      }
    }

    if (code) {
      request
        .post('/auth/exchange-login-code', { code }, { skipErrorHandler: true } as any)
        .then((res: any) => {
          if (res?.need_select && Array.isArray(res.candidates) && res.candidates.length > 1) {
            stripAuthParamsFromUrl();
            setPendingOAuthCode(code);
            setCandidates(res.candidates);
            setSelectOpen(true);
            return;
          }
          if (res?.require_totp && res?.totp_ticket) {
            stripAuthParamsFromUrl();
            setLockout(null);
            persistLockout(null);
            setTotpChallenge({
              ticket: res.totp_ticket,
              uid: res.uid || '',
              username: res.username || '',
            });
            setTotpCode('');
            return;
          }
          const tok = res?.token || res?.data?.token;
          if (tok) finishWithToken(tok);
          else stripAuthParamsFromUrl();
        })
        .catch((e) => {
          console.error('Exchange login code failed:', e);
          stripAuthParamsFromUrl();
          setFormError(toFormError(e));
        });
      return;
    }
  }, [searchParams, setToken, setUser, navigate]);

  const baseTitle = settings?.site?.login_title || settings?.site?.name || 'Tkeapi';
  const loginTitle = `${baseTitle} ${t('login.title')}`;
  const loginTitleUrl = settings?.site?.login_title_url || '';
  const loginSubtitle = settings?.site?.login_subtitle || 'Next-gen LLM API Gateway';
  const login = settings?.login;
  const reg = settings?.registration;
  const maintenanceMode = isSiteMaintenanceMode(settings);
  const cardPoolMode = isCardPoolMode(settings);
  const hasPasswordRecovery = !maintenanceMode && Boolean(
    login?.enable_mobile_password_recovery ||
    login?.enable_email_password_recovery ||
    (login?.enable_totp && login?.enable_totp_password_recovery),
  );

  // 渲染可用登录 tabs
  const loginTabs: { key: string; label: string; icon: React.ReactNode; placeholder: string }[] = [];
  if (!login || reg?.enable_username_registration || login.enable_username_login) {
    loginTabs.push({ 
      key: 'username', 
      label: t('login.username_login'), 
      icon: <User className="w-3.5 h-3.5" />, 
      placeholder: login?.enable_email_login ? t('auth.username_or_email_placeholder') : t('login.username') 
    });
  }
  if (login?.enable_mobile_login) {
    loginTabs.push({ 
      key: 'mobile', 
      label: t('login.mobile_login'), 
      icon: <Phone className="w-3.5 h-3.5" />, 
      placeholder: t('auth.mobile_placeholder') 
    });
  }
  if (login?.enable_email_login) {
    loginTabs.push({ 
      key: 'email', 
      label: t('login.email_login'), 
      icon: <Mail className="w-3.5 h-3.5" />, 
      placeholder: t('auth.email_placeholder') 
    });
  }

  const loginTabsSignature = loginTabs.map(tab => tab.key).join(',');
  const noLogin = Boolean(settings) && loginTabs.length === 0 && !login?.enable_wechat_login && !login?.enable_google_login;
  const googleOnlyLogin = Boolean(settings) && loginTabs.length === 0 && !login?.enable_wechat_login && Boolean(login?.enable_google_login);

  // 默认 Tab 设置（随后台配置刷新同步收敛到可用登录方式）
  useEffect(() => {
    if (!settings) return;
    const requestedType = searchParams.get('type') || '';
    if (requestedType === 'wechat' && login?.enable_wechat_login) {
      setActiveTab('wechat');
      return;
    }
    if (requestedType && loginTabs.some(tab => tab.key === requestedType)) {
      setActiveTab(requestedType);
      return;
    }
    if (activeTab === 'wechat' && login?.enable_wechat_login) return;
    if (loginTabs.length > 0 && !loginTabs.some(tab => tab.key === activeTab)) {
      setActiveTab(loginTabs[0].key);
    } else if (loginTabs.length === 0 && login?.enable_wechat_login) {
      setActiveTab('wechat');
    } else if (loginTabs.length === 0 && !login?.enable_wechat_login && activeTab) {
      setActiveTab('');
    }
  }, [settings, loginTabsSignature, login?.enable_wechat_login, activeTab, searchParams]);

  const currentTab = loginTabs.find(tab => tab.key === activeTab) || loginTabs[0];

  const handleTabChange = (key: string) => {
    setActiveTab(key);
    setErrors({});
    setFormError('');
    setSelectOpen(false);
    setCandidates([]);
    setPendingOAuthCode('');
    setTotpChallenge(null);
    setTotpCode('');
  };

  const toFormError = (error: unknown) => {
    const msg = apiErrMsg(error, t('common.error'));
    return msg === 'Account disabled' ? t('login.account_disabled') : msg;
  };

  const formatLockoutStepDuration = (secs: number) => {
    if (secs >= 3600) {
      return t('login.lockout_hours', '{{count}} 小时', { count: Math.round(secs / 3600) });
    }
    if (secs >= 60) {
      return t('login.lockout_minutes', '{{count}} 分钟', { count: Math.round(secs / 60) });
    }
    return t('login.lockout_seconds', '{{count}} 秒', { count: Math.max(1, Math.round(secs)) });
  };

  const normalizedInputId = usernameVal.trim().toLowerCase();
  const rawLockRemainingSecs = lockout ? Math.max(0, Math.ceil((lockout.untilMs - lockNowMs) / 1000)) : 0;
  const activeLockout =
    lockout &&
    rawLockRemainingSecs > 0 &&
    (lockout.scope === 'ip' || !normalizedInputId || normalizedInputId === lockout.identifier)
      ? lockout
      : null;
  const isLoginLocked = Boolean(activeLockout);

  const applyLoginError = (error: unknown, submittedIdentifier?: string) => {
    const parsed = parseLockoutFromError(error, submittedIdentifier || usernameVal);
    if (parsed) {
      setLockNowMs(parsed.now);
      setLockout(parsed.state);
      persistLockout(parsed.state);
      setSelectOpen(false);
      setFormError('');
      setShakeKey(k => k + 1);
      return;
    }
    setFormError(toFormError(error));
    setShakeKey(k => k + 1);
  };

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    if (loading || isLoginLocked) return;

    // 前端基础校验
    const trimmedIdentifier = usernameVal.trim();
    const emailRegex = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
    const tempErrors: { username?: string; password?: string } = {};
    if (!trimmedIdentifier) {
      tempErrors.username = currentTab?.placeholder || t('login.username');
    } else if (
      (activeTab === 'email' || (activeTab === 'username' && trimmedIdentifier.includes('@'))) &&
      !emailRegex.test(trimmedIdentifier)
    ) {
      tempErrors.username = t('auth.email_invalid');
    }
    if (!passwordVal) {
      tempErrors.password = t('login.password');
    }
    if (Object.keys(tempErrors).length > 0) {
      setErrors(tempErrors);
      setFormError('');
      setShakeKey(k => k + 1); // 触发抖动
      return;
    }
    setErrors({});
    setFormError('');
    setLoading(true);
    message.destroy();

    try {
      const res = await (request.post('/auth/login', { 
        username: trimmedIdentifier, 
        password: passwordVal, 
        login_type: activeTab 
      }, { skipErrorHandler: true } as any) as any);
      if (res?.need_select && Array.isArray(res.candidates) && res.candidates.length > 1) {
        setCandidates(res.candidates);
        setSelectOpen(true);
        setLoading(false);
        return;
      }
      finishLogin(res);
    } catch (error) {
      applyLoginError(error, trimmedIdentifier);
    } finally {
      setTimeout(() => setLoading(false), 800);
    }
  };

  const finishLogin = async (res: any) => {
    setSelectOpen(false);
    setLockout(null);
    persistLockout(null);
    if (res?.require_totp && res?.totp_ticket) {
      setTotpChallenge({
        ticket: res.totp_ticket,
        uid: res.uid || '',
        username: res.username || '',
      });
      setTotpCode('');
      setFormError('');
      return;
    }
    setTotpChallenge(null);
    if (res.user?.role === 'admin') {
      setFormError(t('auth.admin_cannot_login_here', '不支持登录用户'));
      setShakeKey(k => k + 1);
      return;
    }
    setToken(res.token); 
    setUser(res.user);
    const explicit = resolvePostAuthRedirect(searchParams);
    clearPendingAuthRedirect();
    if (explicit) {
      navigate(sanitizeRedirectPath(explicit), { replace: true });
      return;
    }
    const landing = await playground2026LoginLanding(res.user);
    navigate(landing || '/dashboard', { replace: true });
  };

  const handleVerifyTotp = async (e: React.FormEvent) => {
    e.preventDefault();
    if (loading || !totpChallenge) return;
    const trimmed = totpCode.trim();
    if (!trimmed) {
      setFormError(t('login.totp_code_required', '请输入 6 位动态验证码或恢复代码'));
      setShakeKey(k => k + 1);
      return;
    }
    setFormError('');
    setLoading(true);
    try {
      const res = await (request.post('/auth/login/totp', {
        totp_ticket: totpChallenge.ticket,
        code: trimmed,
      }, { skipErrorHandler: true } as any) as any);
      await finishLogin(res);
    } catch (error) {
      setFormError(toFormError(error));
      setShakeKey(k => k + 1);
    } finally {
      setTimeout(() => setLoading(false), 500);
    }
  };

  const handleSelectAccount = async (uid: string) => {
    if (loading) return;
    setLoading(true);
    try {
      const res = pendingOAuthCode
        ? await (request.post('/auth/exchange-login-code', {
            code: pendingOAuthCode,
            uid,
          }, { skipErrorHandler: true } as any) as any)
        : await (request.post('/auth/login', {
            username: usernameVal.trim(),
            password: passwordVal,
            login_type: activeTab,
            uid,
          }, { skipErrorHandler: true } as any) as any);
      setPendingOAuthCode('');
      finishLogin(res);
    } catch (error) {
      applyLoginError(error, usernameVal);
    } finally {
      setTimeout(() => setLoading(false), 800);
    }
  };

  const handleGoogleOAuthLogin = () => {
    const pendingRedirect = resolvePostAuthRedirect(searchParams);
    if (pendingRedirect) savePendingAuthRedirect(pendingRedirect);
    const { aff, team } = resolveInviteParams();
    const params = new URLSearchParams();
    if (aff) params.set('aff', aff);
    if (team) params.set('team', team);
    const merchantCode = resolveMerchantCode();
    if (merchantCode) params.set('mc', merchantCode);
    const tz = browserTimezone();
    if (tz) params.set('timezone', tz);
    params.set('origin', window.location.origin);
    const qs = params.toString();
    window.location.href = `/api/v1/auth/oauth/google${qs ? `?${qs}` : ''}`;
  };

  // 生成传递给 AuthLayout 的底部快捷渠道
  const layoutMethods: AuthMethodOption[] = [];
  if (login?.enable_wechat_login) {
    layoutMethods.push({ 
      key: 'wechat', 
      label: t('login.wechat_login'), 
      icon: <WechatOutlined style={{ fontSize: '18px', color: '#07C160' }} /> 
    });
  }
  if (login?.enable_google_login && !googleOnlyLogin) {
    layoutMethods.push({ 
      key: 'google', 
      label: t('login.google_login'), 
      icon: <GoogleIcon className="w-4 h-4" />,
      onClick: handleGoogleOAuthLogin,
    });
  }
  // 将所有的表单通道以图标形式追加入 layoutMethods
  loginTabs.forEach(tab => {
    const isActive = tab.key === activeTab;
    layoutMethods.push({
      key: tab.key,
      label: tab.label,
      icon: React.cloneElement(tab.icon as React.ReactElement<any>, { 
        className: `w-4.5 h-4.5 transition-colors ${
          isActive 
            ? 'text-zinc-900 dark:text-zinc-50 font-semibold' 
            : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
        }` 
      }),
      onClick: () => handleTabChange(tab.key)
    });
  });

  const wechatAppId = settings?.wechat_oauth_app_id || '';
  const wechatBaseOrigin = settings?.wechat_oauth_callback_domain || window.location.origin;
  const wechatRedirectUri = `${wechatBaseOrigin}/api/v1/auth/oauth/wechat/callback`;

  // 从后端获取 HMAC 签名的 OAuth state（嵌入 3 天内邀请参数与当前 origin，禁止前端自造）
  useEffect(() => {
    if (!settings?.login?.enable_wechat_login || !wechatAppId) {
      setWechatState('');
      setWechatStateError('');
      return;
    }
    let cancelled = false;
    setWechatState('');
    setWechatStateError('');
    const { aff, team } = resolveInviteParams();
    const params: Record<string, string> = { 
      provider: 'wechat',
      origin: window.location.origin,
    };
    if (aff) params.aff = aff;
    if (team) params.team = team;
    const merchantCode = resolveMerchantCode();
    if (merchantCode) params.mc = merchantCode;
    const tz = browserTimezone();
    if (tz) params.timezone = tz;
    request
      .get('/auth/oauth/state', { params, skipErrorHandler: true } as any)
      .then((res: any) => {
        if (!cancelled && res?.state) {
          setWechatState(res.state);
        } else if (!cancelled) {
          setWechatStateError(t('auth.wechat_qr_load_failed', '微信二维码初始化失败，请重试'));
        }
      })
      .catch((e: unknown) => {
        if (!cancelled) {
          setWechatStateError(apiErrMsg(e, t('auth.wechat_qr_load_failed', '微信二维码初始化失败，请重试')));
        }
      });
    return () => { cancelled = true; };
  }, [settings?.login?.enable_wechat_login, wechatAppId, settings?.wechat_oauth_callback_domain, wechatNonce, t]);

  const effectiveRedirect = resolvePostAuthRedirect(searchParams);

  useEffect(() => {
    if (activeTab === 'wechat' && effectiveRedirect) {
      savePendingAuthRedirect(effectiveRedirect);
    }
  }, [activeTab, effectiveRedirect]);

  // 邀请码处理：登录页「去注册」带回 3 天内未清缓存的 aff/team 及当前 redirect；未开启任何注册方式且无邀请码时隐藏入口
  const getStoredInviteParam = () => appendRedirectParam(buildRegisterPath(), effectiveRedirect);
  const forgotPasswordPath = appendRedirectParam('/forgot-password', effectiveRedirect);
  const hasAnyRegistration = Boolean(
    reg?.enable_username_registration ||
    reg?.enable_email_registration ||
    reg?.enable_mobile_registration ||
    (login?.enable_wechat_login && reg?.enable_wechat_registration) ||
    (login?.enable_google_login && reg?.enable_google_registration),
  );
  const showRegisterEntry = !maintenanceMode && (!settings || hasAnyRegistration || Boolean(searchParams.get('aff')?.trim()));

  const bottomLinks = showRegisterEntry ? (
    <div className="flex items-center justify-center gap-1.5 text-xs text-zinc-500 dark:text-zinc-400">
      <span>{t('auth.no_account', '没有账号？')}</span>
      <Link to={getStoredInviteParam()} className="!text-zinc-900 dark:!text-zinc-100 hover:underline font-semibold transition-colors">
        {t('auth.register_link')}
      </Link>
    </div>
  ) : undefined;

  const rawHandoff = searchParams.get('handoff');
  const completingExternalAuth = Boolean(
    searchParams.get('code') || (rawHandoff && rawHandoff.startsWith('imp_handoff_')),
  );

  if (cardPoolMode) {
    // 卡池模式严禁渲染登录页：仅在管理员代入交接期间静默等待跳转，否则保持纯白等待路由收口
    return <div style={{ minHeight: '100vh', background: '#ffffff' }} />;
  }

  return (
    <SignedInEntryGate enabled={!completingExternalAuth}>
    <AuthLayout
      title={loginTitle}
      subtitle={loginSubtitle}
      titleHref={loginTitleUrl}
      logo={settings?.site?.logo}
      loading={!settings}
      methodsLabel={t('login.title')}
      methods={layoutMethods.length > 0 ? layoutMethods : undefined}
      activeMethod={activeTab}
      onMethodChange={handleTabChange}
      bottomLinks={bottomLinks}
    >
      {maintenanceMode && !totpChallenge && !selectOpen && (
        <div className="mb-4 rounded-lg border border-amber-300/70 dark:border-amber-700/60 bg-amber-50/80 dark:bg-amber-950/30 px-3.5 py-2.5 text-left text-xs leading-relaxed text-amber-800 dark:text-amber-200">
          {t(
            'auth.site_maintenance_login_notice',
            '站点当前处于关站维护模式：老用户可正常登录查看与管理已有令牌启停/删除，暂停新用户注册、找回密码、修改密码、充值与新建/编辑令牌。',
          )}
        </div>
      )}
      {!totpChallenge && !selectOpen && (
        <TeamInviteAuthBanner redirect={effectiveRedirect} mode="login" />
      )}
      {totpChallenge ? (
        <form onSubmit={handleVerifyTotp} noValidate className="space-y-4 animate-auth-tab-switch">
          <div className="flex items-center gap-3 p-3 rounded-lg border border-zinc-200 dark:border-zinc-800 bg-zinc-50/60 dark:bg-zinc-900/50 text-left">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-emerald-500/10 text-emerald-600 dark:text-emerald-400">
              <ShieldCheck className="h-5 w-5" />
            </div>
            <div className="min-w-0 flex-1">
              <div className="text-xs font-semibold text-zinc-900 dark:text-zinc-100 truncate">
                {t('login.totp_verify_title', '两步验证 (2FA)')}
              </div>
              <div className="text-[11px] text-zinc-500 dark:text-zinc-400 truncate">
                {totpChallenge.username} (UID: {totpChallenge.uid})
              </div>
            </div>
          </div>

          <div className="space-y-1.5 text-left">
            <label className="block text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {t('login.totp_code_label', '动态验证码 / 恢复代码')}
            </label>
            <input
              type="text"
              autoFocus
              maxLength={16}
              placeholder={t('login.totp_code_placeholder', '请输入 6 位动态口令或 8 位恢复代码')}
              value={totpCode}
              onChange={(e) => {
                setTotpCode(e.target.value);
                if (formError) setFormError('');
              }}
              className="flex h-9 w-full rounded-md border border-zinc-200 dark:border-zinc-800 bg-transparent px-3 py-1 text-sm font-mono tracking-wider shadow-xs transition-all duration-200 placeholder:font-sans placeholder:tracking-normal placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10"
            />
            <p className="text-[11px] text-zinc-500 dark:text-zinc-400">
              {t('login.totp_code_hint', '请打开身份验证器 App 查看 6 位动态口令；若手机不在身边，可输入一次性恢复代码（如 abcd-ef12）。')}
            </p>
          </div>

          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}

          <button
            type="submit"
            disabled={loading}
            className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
          >
            {loading && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
            {t('login.totp_verify_btn', '验证并登录')}
          </button>

          <button
            type="button"
            onClick={() => {
              setTotpChallenge(null);
              setTotpCode('');
              setFormError('');
            }}
            className="w-full text-center text-xs text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-200 transition-colors cursor-pointer"
          >
            {t('auth.back_to_login', '返回重新登录')}
          </button>
        </form>
      ) : selectOpen ? (
        <AccountPickModal
          title={t('auth.select_account_title')}
          hint={t('auth.select_account_hint')}
          loading={loading}
          error={formError}
          backLabel={t('common.back')}
          candidates={candidates}
          onSelect={handleSelectAccount}
          onBack={() => {
            setSelectOpen(false);
            setPendingOAuthCode('');
            setFormError('');
          }}
        />
      ) : activeTab === 'wechat' ? (
        <div key="wechat" className="flex flex-col items-center justify-center p-2 bg-background border border-zinc-200 dark:border-zinc-800 rounded-lg shadow-xs animate-auth-tab-switch">
          {!wechatAppId ? (
            <div className="py-10 px-4 text-zinc-500 text-xs text-center">
              {t('profile.wechat_not_configured', '未配置微信登录')}
            </div>
          ) : wechatStateError ? (
            <div className="py-8 px-4 flex flex-col items-center gap-2 text-center">
              <p className="text-xs text-destructive">{wechatStateError}</p>
              <button
                type="button"
                onClick={() => setWechatNonce(n => n + 1)}
                className="text-xs font-medium text-zinc-900 dark:text-zinc-100 hover:underline cursor-pointer"
              >
                {t('common.retry', '重试')}
              </button>
            </div>
          ) : wechatState ? (
            <WechatQR appId={wechatAppId} redirectUri={wechatRedirectUri} state={wechatState} />
          ) : (
            <div className="py-10 text-zinc-500 text-sm">{t('common.loading', '加载中...')}</div>
          )}
          {formError && (
            <p key={`form-${shakeKey}`} className="mt-2 px-2 text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
          {loginTabs.length > 0 && (
            <button 
              type="button" 
              onClick={() => handleTabChange(loginTabs[0]?.key || 'username')}
              className="text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 mt-2 transition-colors cursor-pointer"
            >
              {t('auth.back_to_login')}
            </button>
          )}
        </div>
      ) : noLogin ? (
        <div className="flex flex-col items-center justify-center py-6 text-center space-y-2 text-zinc-500">
          <ShieldAlert className="w-10 h-10 text-zinc-400 dark:text-zinc-600" />
          <p className="text-sm font-medium">{t('login.login_disabled', '当前站点暂未开放用户登录')}</p>
          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
        </div>
      ) : googleOnlyLogin ? (
        <div className="py-3 space-y-3">
          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
          <button
            type="button"
            onClick={handleGoogleOAuthLogin}
            className="inline-flex items-center justify-center gap-2 rounded-md text-sm font-semibold transition-all duration-200 border border-zinc-200 dark:border-zinc-800 text-zinc-900 dark:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 h-9 px-4 py-2 w-full cursor-pointer"
          >
            <GoogleIcon className="w-4 h-4" />
            <span>{t('login.google_login')}</span>
          </button>
          {(Boolean(settings?.agreement?.tos_enabled) || Boolean(settings?.agreement?.privacy_enabled)) && (
            <p className="text-[11px] text-zinc-400 dark:text-zinc-500 text-center leading-relaxed select-none">
              {t('auth.signin_agree_prefix', '登录即代表您已同意我们的')}{' '}
              {settings?.agreement?.tos_enabled === true && (
                <a href={getAgreementUrl('tos')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-500 dark:!text-zinc-400 hover:!text-zinc-900 dark:hover:!text-zinc-100 hover:underline font-medium transition-colors">
                  {t('auth.terms_of_service', '《服务条款》')}
                </a>
              )}
              {settings?.agreement?.tos_enabled === true && settings?.agreement?.privacy_enabled === true && (
                <span> {t('auth.and', '和')} </span>
              )}
              {settings?.agreement?.privacy_enabled === true && (
                <a href={getAgreementUrl('privacy')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-500 dark:!text-zinc-400 hover:!text-zinc-900 dark:hover:!text-zinc-100 hover:underline font-medium transition-colors">
                  {t('auth.privacy_policy', '《隐私协议》')}
                </a>
              )}
            </p>
          )}
        </div>
      ) : (
        <form onSubmit={handleLogin} noValidate className="space-y-4">

          {/* 账号输入框 */}
          <div className="space-y-1.5 text-left">
            <label key={`label-${activeTab}`} className="block text-[13px] font-medium text-zinc-900 dark:text-zinc-100 animate-auth-tab-switch">
              {currentTab?.label || t('login.username')}
            </label>
            <input
              type={activeTab === 'email' ? 'email' : activeTab === 'mobile' ? 'tel' : 'text'}
              placeholder={currentTab?.placeholder || t('login.username')}
              value={usernameVal}
              disabled={isLoginLocked && activeLockout?.scope === 'ip'}
              onChange={(e) => {
                setUsernameVal(e.target.value);
                if (errors.username) setErrors(prev => ({ ...prev, username: undefined }));
                if (formError) setFormError('');
              }}
              className={`flex h-9 w-full rounded-md border bg-transparent px-3 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                ${errors.username 
                  ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' 
                  : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'
                }`}
            />
            {errors.username && (
              <p key={`u-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.username}</p>
            )}
          </div>

          {/* 密码输入框 */}
          <div className="space-y-1.5 text-left">
            <div className="flex items-center justify-between">
              <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
                {t('login.password')}
              </label>
              {hasPasswordRecovery && (
                <Link to={forgotPasswordPath} className="!text-zinc-500 dark:!text-zinc-400 hover:!text-zinc-900 dark:hover:!text-zinc-100 hover:underline text-[12px] font-medium transition-colors">
                  {t('auth.forgot_password_link')}
                </Link>
              )}
            </div>
            <div className="relative">
              <input
                type={showPassword ? 'text' : 'password'}
                placeholder={t('login.password')}
                value={passwordVal}
                disabled={isLoginLocked}
                onChange={(e) => {
                  setPasswordVal(e.target.value);
                  if (errors.password) setErrors(prev => ({ ...prev, password: undefined }));
                  if (formError) setFormError('');
                }}
                className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-10 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                  ${errors.password 
                    ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' 
                    : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'
                  }`}
              />
              <button
                type="button"
                disabled={isLoginLocked}
                onClick={() => setShowPassword(!showPassword)}
                className="absolute right-1.5 top-1.5 w-6.5 h-6.5 rounded flex items-center justify-center text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-all cursor-pointer disabled:pointer-events-none disabled:opacity-40"
              >
                {showPassword ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
              </button>
            </div>
            {errors.password && (
              <p key={`p-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.password}</p>
            )}
          </div>

          {activeLockout ? (
            <div
              key={`lock-${shakeKey}`}
              className="rounded-lg border border-zinc-200 dark:border-zinc-800 bg-zinc-50 dark:bg-zinc-900/60 p-3.5 text-left space-y-2.5 animate-shake"
            >
              <div className="flex items-start gap-2.5">
                <div className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-zinc-200/80 dark:bg-zinc-800 text-zinc-700 dark:text-zinc-300">
                  <Lock className="h-3.5 w-3.5" />
                </div>
                <div className="min-w-0 flex-1 space-y-1">
                  <div className="text-[13px] font-semibold text-zinc-900 dark:text-zinc-100">
                    {t('login.security_lockout_title', '安全锁定')}
                  </div>
                  <p className="text-xs text-zinc-600 dark:text-zinc-400">
                    {(() => {
                      const retryTemplate =
                        activeLockout.scope === 'ip'
                          ? t(
                              'login.lockout_ip_retry',
                              '失败次数过多，请 {{time}} 后再试',
                              { time: '{{time}}' },
                            )
                          : t(
                              'login.lockout_account_retry',
                              '密码连续错误，请 {{time}} 后再试',
                              { time: '{{time}}' },
                            );
                      const [beforeTime, afterTime = ''] = retryTemplate.split('{{time}}');
                      return (
                        <>
                          {beforeTime}
                          <span className="font-mono font-semibold text-zinc-900 dark:text-zinc-100 tabular-nums">
                            {formatLockoutClock(rawLockRemainingSecs)}
                          </span>
                          {afterTime}
                        </>
                      );
                    })()}
                  </p>
                </div>
              </div>

              <div className="grid grid-cols-7 gap-1" aria-hidden="true">
                {Array.from({ length: LOGIN_LOCKOUT_MAX_LEVEL }, (_, idx) => (
                  <span
                    key={idx}
                    className={`h-1 rounded-full transition-colors ${
                      idx < activeLockout.lockLevel
                        ? 'bg-zinc-900 dark:bg-zinc-100'
                        : 'bg-zinc-200 dark:bg-zinc-800'
                    }`}
                  />
                ))}
              </div>

              <p className="text-[11px] leading-relaxed text-zinc-500 dark:text-zinc-400">
                {activeLockout.nextLockSecs
                  ? t(
                      'login.lockout_escalation_hint',
                      '再次输错将延长至 {{duration}}',
                      { duration: formatLockoutStepDuration(activeLockout.nextLockSecs) },
                    )
                  : t(
                      'login.lockout_max_hint',
                      '已达最长锁定时间（24 小时）',
                    )}
              </p>

              {hasPasswordRecovery && (
                <Link
                  to={forgotPasswordPath}
                  className="inline-flex items-center text-[12px] font-medium !text-zinc-900 dark:!text-zinc-100 hover:underline transition-colors"
                >
                  {t('login.lockout_forgot_password', '找回密码并解除限制')}
                </Link>
              )}
            </div>
          ) : formError ? (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          ) : null}

          {/* 极致黑白灰反转登录按钮 */}
          <button
            type="submit"
            disabled={loading || isLoginLocked}
            className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
          >
            {loading ? (
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            ) : isLoginLocked ? (
              <Lock className="mr-2 h-3.5 w-3.5" />
            ) : null}
            {isLoginLocked ? (
              <span className="font-mono tabular-nums">
                {t('login.lockout_btn_countdown', '请 {{time}} 后再试', {
                  time: formatLockoutClock(rawLockRemainingSecs),
                })}
              </span>
            ) : (
              t('login.sign_in')
            )}
          </button>

          {/* 登录同意站点协议说明 */}
          {(Boolean(settings?.agreement?.tos_enabled) || Boolean(settings?.agreement?.privacy_enabled)) && (
            <p className="text-[11px] text-zinc-400 dark:text-zinc-500 text-center leading-relaxed mt-2 select-none">
              {t('auth.signin_agree_prefix', '登录即代表您已同意我们的')}{' '}
              {settings?.agreement?.tos_enabled === true && (
                <a href={getAgreementUrl('tos')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-500 dark:!text-zinc-400 hover:!text-zinc-900 dark:hover:!text-zinc-100 hover:underline font-medium transition-colors">
                  {t('auth.terms_of_service', '《服务条款》')}
                </a>
              )}
              {settings?.agreement?.tos_enabled === true && settings?.agreement?.privacy_enabled === true && (
                <span> {t('auth.and', '和')} </span>
              )}
              {settings?.agreement?.privacy_enabled === true && (
                <a href={getAgreementUrl('privacy')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-500 dark:!text-zinc-400 hover:!text-zinc-900 dark:hover:!text-zinc-100 hover:underline font-medium transition-colors">
                  {t('auth.privacy_policy', '《隐私协议》')}
                </a>
              )}
            </p>
          )}

        </form>
      )}
    </AuthLayout>
    </SignedInEntryGate>
  );
};

export default Login;
