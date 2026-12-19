/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useRef } from 'react';
import { useNavigate, Link, useSearchParams } from 'react-router-dom';
import { message } from 'antd';
import { 
  User, 
  Mail, 
  Phone, 
  Eye, 
  EyeOff, 
  Loader2, 
  ShieldAlert
} from 'lucide-react';
import request from '../../utils/request';
import { apiErrMsg } from '../../utils/apiErr';
import { resolveInviteParams, resolveMerchantCode, trackMarketingLinkClick } from '../../utils/inviteTracking';
import { browserTimezone } from '../../utils/timedisplay';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import AuthLayout from '../../layouts/AuthLayout';
import SignedInEntryGate from './SignedInEntryGate';
import type { AuthMethodOption } from '../../layouts/AuthLayout';
import { WechatOutlined } from '@ant-design/icons';
import WechatQR from '../../components/WechatQR';
import GoogleIcon from '../../components/GoogleIcon';
import {
  appendRedirectParam,
  clearPendingAuthRedirect,
  resolvePostAuthRedirect,
  savePendingAuthRedirect,
  stripAuthParamsFromUrl,
} from '../../utils/safeRedirect';
import TeamInviteAuthBanner from './TeamInviteAuthBanner';

/** 发送成功后的倒计时（秒） */
const CODE_COOLDOWN_SUCCESS = 60;
/** 发送失败后的短冷却，防止连点刷错误弹窗（秒） */
const CODE_COOLDOWN_ERROR = 3;

const Register: React.FC = () => {
  const { t, i18n } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [countdown, setCountdown] = useState(0);
  const [sendingCode, setSendingCode] = useState(false);
  const sendingCodeRef = useRef(false);
  const cooldownUntilRef = useRef(0);
  const [activeTab, setActiveTab] = useState('');
  
  // 密码显示状态
  const [showPassword, setShowPassword] = useState(false);
  const [showConfirmPassword, setShowConfirmPassword] = useState(false);

  // 表单状态值
  const [usernameVal, setUsernameVal] = useState('');
  const [passwordVal, setPasswordVal] = useState('');
  const [confirmPasswordVal, setConfirmPasswordVal] = useState('');
  const [emailVal, setEmailVal] = useState('');
  const [mobileVal, setMobileVal] = useState('');
  const [codeVal, setCodeVal] = useState('');

  // 校验错误状态
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState('');
  const [shakeKey, setShakeKey] = useState(0);
  const [contactConflict, setContactConflict] = useState<{
    code: 'CONTACT_IN_USE' | 'CONTACT_AT_LIMIT';
    boundCount?: number;
    limit?: number;
  } | null>(null);
  const [agreed, setAgreed] = useState(false);
  const [wechatState, setWechatState] = useState('');
  const [wechatStateError, setWechatStateError] = useState('');
  const [wechatNonce, setWechatNonce] = useState(0);
  const [wechatTicket, setWechatTicket] = useState('');

  const navigate = useNavigate();
  const { setToken, setUser } = useAuthStore();
  const { settings, fetchSettings } = useSettingsStore();
  const [searchParams] = useSearchParams();
  const effectiveRedirect = resolvePostAuthRedirect(searchParams);
  const registrationTarget = effectiveRedirect ?? '/dashboard';

  // 当前 URL 是否直接携带 aff 参数（仅通过邀请链接跳转到注册页面时才生效邀请专属注册方式）
  const urlAff = searchParams.get('aff')?.trim() || '';
  // 确认上下级关系：保持原有规则（1 天锁定 + 3 天内 localStorage / cookie 归因）
  const { aff, team } = resolveInviteParams(searchParams.toString() ? `?${searchParams.toString()}` : '');
  const merchantCode = resolveMerchantCode(searchParams.toString() ? `?${searchParams.toString()}` : '');
  const [inviteRegConfig, setInviteRegConfig] = useState<{
    allow_username_reg: boolean;
    allow_email_reg: boolean;
  }>({ allow_username_reg: false, allow_email_reg: false });
  const [inviteConfigLoading, setInviteConfigLoading] = useState(() => Boolean(urlAff));

  useEffect(() => { 
    void fetchSettings(true); 
  }, []);

  useEffect(() => {
    if (!urlAff) {
      setInviteRegConfig({ allow_username_reg: false, allow_email_reg: false });
      setInviteConfigLoading(false);
      return;
    }
    let cancelled = false;
    setInviteConfigLoading(true);
    request
      .get('/auth/invite-config', { params: { aff: urlAff }, skipErrorHandler: true } as any)
      .then((res: any) => {
        if (!cancelled) {
          setInviteRegConfig({
            allow_username_reg: Boolean(res?.allow_username_reg),
            allow_email_reg: Boolean(res?.allow_email_reg),
          });
        }
      })
      .catch(() => {
        if (!cancelled) {
          setInviteRegConfig({ allow_username_reg: false, allow_email_reg: false });
        }
      })
      .finally(() => {
        if (!cancelled) setInviteConfigLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [urlAff]);

  // 统计邀请链接点击：仅当 URL 带 aff（真实点开邀请链接）；主题页回退 from=promo 不计邀请
  useEffect(() => {
    if (!urlAff) return;
    if (searchParams.get('from') === 'promo') return;
    const urlTeam = searchParams.get('team')?.trim() || '';
    if (urlTeam) {
      void trackMarketingLinkClick({ linkType: 'team_invite', aff: urlAff, linkKey: urlTeam });
    } else {
      void trackMarketingLinkClick({ linkType: 'invite', aff: urlAff });
    }
  }, [searchParams, urlAff]);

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

  useEffect(() => {
    if (countdown > 0) { 
      const timer = setTimeout(() => setCountdown(c => c - 1), 1000); 
      return () => clearTimeout(timer); 
    }
  }, [countdown]);

  const startCooldown = (seconds: number) => {
    cooldownUntilRef.current = Date.now() + seconds * 1000;
    setCountdown(seconds);
  };

  const isBlocked = () =>
    sendingCodeRef.current || Date.now() < cooldownUntilRef.current || countdown > 0;

  // 已登录用户点击团队邀请链接时自动加入团队
  const { token } = useAuthStore();
  useEffect(() => {
    if (token && team) {
      (async () => {
        try {
          const res = await (request.post('/team-marketing/join', { invite_code: team }) as any);
          if (res.status === 'joined') {
            message.success(t('teams.join_success', '成功加入团队！'));
          } else if (res.status === 'already_member') {
            message.info(t('teams.already_member', '您已是该团队成员'));
          }
          navigate('/dashboard');
        } catch (e: any) {
          message.error(e?.response?.data?.error?.message || t('teams.join_failed', '加入团队失败'));
          navigate('/dashboard');
        }
      })();
    }
  }, [token, team]);

  const reg = settings?.registration;
  const siteLogo = settings?.site?.logo;
  const allowUsernameReg = Boolean(reg?.enable_username_registration || (urlAff && inviteRegConfig.allow_username_reg));
  const allowEmailReg = Boolean(reg?.enable_email_registration || (urlAff && inviteRegConfig.allow_email_reg));
  const showWechat = Boolean(settings?.login?.enable_wechat_login && reg?.enable_wechat_registration);
  const showGoogle = Boolean(settings?.login?.enable_google_login && reg?.enable_google_registration);

  const regTabs: { key: string; label: string; icon: React.ReactNode }[] = [];
  if (allowUsernameReg) {
    regTabs.push({ key: 'username', label: t('auth.username_reg'), icon: <User className="w-3.5 h-3.5" /> });
  }
  if (reg?.enable_mobile_registration) {
    regTabs.push({ key: 'mobile', label: t('auth.mobile_reg'), icon: <Phone className="w-3.5 h-3.5" /> });
  }
  if (allowEmailReg) {
    regTabs.push({ key: 'email', label: t('auth.email_reg'), icon: <Mail className="w-3.5 h-3.5" /> });
  }

  const regTabsSignature = regTabs.map(tab => tab.key).join(',');

  // 默认 Tab 设置
  useEffect(() => {
    if (inviteConfigLoading) return;
    if (activeTab === 'wechat' && showWechat) return;
    if (regTabs.length > 0 && (!activeTab || !regTabs.some(tab => tab.key === activeTab))) {
      setActiveTab(regTabs[0].key);
    } else if (regTabs.length === 0 && showWechat) {
      setActiveTab('wechat');
    } else if (regTabs.length === 0 && !showWechat && activeTab) {
      setActiveTab('');
    }
  }, [reg, regTabsSignature, inviteConfigLoading, showWechat, activeTab]);

  const noRegistration = !inviteConfigLoading && regTabs.length === 0 && !showWechat && !showGoogle;

  // 发送邮箱验证码
  const sendEmailCode = async () => {
    if (isBlocked()) return;
    if (!emailVal.trim()) {
      setErrors(prev => ({ ...prev, email: t('auth.email_required') }));
      setShakeKey(k => k + 1);
      return;
    }
    const emailRegex = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
    if (!emailRegex.test(emailVal.trim())) {
      setErrors(prev => ({ ...prev, email: t('auth.email_invalid') }));
      setShakeKey(k => k + 1);
      return;
    }

    sendingCodeRef.current = true;
    setSendingCode(true);
    setFormError('');
    try {
      await request.post(
        '/auth/send-code',
        { email: emailVal.trim(), purpose: 'register', ...(urlAff ? { invite_aff: urlAff } : {}) },
        { skipErrorHandler: true } as any,
      );
      message.success(t('auth.code_sent'));
      startCooldown(CODE_COOLDOWN_SUCCESS);
    } catch (e: any) {
      setFormError(apiErrMsg(e, t('common.error')));
      setShakeKey(k => k + 1);
      startCooldown(CODE_COOLDOWN_ERROR);
    } finally {
      sendingCodeRef.current = false;
      setSendingCode(false);
    }
  };

  // 发送手机验证码
  const sendSmsCode = async () => {
    if (isBlocked()) return;
    if (!mobileVal.trim()) {
      setErrors(prev => ({ ...prev, mobile: t('auth.mobile_required') }));
      setShakeKey(k => k + 1);
      return;
    }

    sendingCodeRef.current = true;
    setSendingCode(true);
    setFormError('');
    try {
      await request.post('/auth/send-sms-code', { mobile: mobileVal.trim(), purpose: 'register' }, { skipErrorHandler: true } as any);
      message.success(t('auth.sms_code_sent'));
      startCooldown(CODE_COOLDOWN_SUCCESS);
    } catch (e: any) {
      setFormError(apiErrMsg(e, t('common.error')));
      setShakeKey(k => k + 1);
      startCooldown(CODE_COOLDOWN_ERROR);
    } finally {
      sendingCodeRef.current = false;
      setSendingCode(false);
    }
  };

  const handleTabChange = (key: string) => {
    setActiveTab(key);
    setCodeVal('');
    setErrors({});
    setFormError('');
    setContactConflict(null);
    setWechatTicket('');
    setShowPassword(false);
    setShowConfirmPassword(false);
    setAgreed(false);
  };

  const toFormError = (error: unknown) => {
    const msg = apiErrMsg(error, t('common.error'));
    if (msg === 'User already exists' || msg === '请更换用户名尝试') {
      return t('auth.user_already_exists');
    }
    return msg;
  };

  const goLoginWithCurrentContact = () => {
    if (activeTab === 'wechat' && wechatTicket) {
      navigate(
        appendRedirectParam(
          `/login?code=${encodeURIComponent(wechatTicket)}&type=wechat`,
          effectiveRedirect,
        ),
      );
      return;
    }
    const params = new URLSearchParams();
    if (registrationTarget === '/merchant-center') params.set('redirect', registrationTarget);
    if (activeTab === 'email' && emailVal.trim()) {
      params.set('type', 'email');
      params.set('identifier', emailVal.trim());
    } else if (activeTab === 'mobile' && mobileVal.trim()) {
      params.set('type', 'mobile');
      params.set('identifier', mobileVal.trim());
    }
    const qs = params.toString();
    navigate(appendRedirectParam(qs ? `/login?${qs}` : '/login', effectiveRedirect));
  };

  const finishRegisterNavigation = () => {
    const target = resolvePostAuthRedirect(searchParams);
    clearPendingAuthRedirect();
    navigate(target || '/dashboard', { replace: true });
  };

  const submitRegister = async (confirmNewAccount = false) => {
    let res: any;
    if (activeTab === 'wechat' && wechatTicket) {
      res = await request.post('/auth/exchange-login-code', {
        code: wechatTicket,
        intent: 'register',
        confirm_new_account: confirmNewAccount,
      }, { skipErrorHandler: true } as any);
      setWechatTicket('');
      setToken(res.token);
      setUser(res.user);
      finishRegisterNavigation();
      return;
    }
    const commonPayload = {
      password: passwordVal,
      timezone: browserTimezone(),
      ...(aff ? { aff } : {}),
      ...(merchantCode ? { merchant_code: merchantCode } : {}),
      ...(urlAff ? { invite_aff: urlAff } : {}),
      ...(team ? { team } : {}),
      ...(confirmNewAccount ? { confirm_new_account: true } : {}),
    };
    
    if (activeTab === 'username') {
      res = await request.post('/auth/register', { username: usernameVal.trim(), ...commonPayload }, { skipErrorHandler: true } as any);
    } else if (activeTab === 'email') {
      res = await request.post('/auth/register-email', { email: emailVal.trim(), code: codeVal.trim(), ...commonPayload }, { skipErrorHandler: true } as any);
    } else if (activeTab === 'mobile') {
      res = await request.post('/auth/register-mobile', { mobile: mobileVal.trim(), code: codeVal.trim(), ...commonPayload }, { skipErrorHandler: true } as any);
    }

    setToken(res.token); 
    setUser(res.user);
    finishRegisterNavigation();
  };

  const handleContactConflict = (err: any) => {
    const code = err?.error_code;
    if (code === 'CONTACT_IN_USE' || code === 'CONTACT_AT_LIMIT') {
      setContactConflict({
        code,
        boundCount: err?.bound_count,
        limit: err?.limit,
      });
      setFormError('');
      return true;
    }
    return false;
  };

  const continueNewAccount = async () => {
    if (loading) return;
    setLoading(true);
    setFormError('');
    try {
      await submitRegister(true);
    } catch (e: any) {
      const err = e?.response?.data?.error;
      if (!handleContactConflict(err)) {
        setFormError(toFormError(e));
        setShakeKey(k => k + 1);
      }
    } finally {
      setTimeout(() => setLoading(false), 800);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (loading) return;

    // 前端表单校验（与后端用户名/密码长度规则对齐）
    const tempErrors: Record<string, string> = {};
    const validatePasswordPair = () => {
      if (!passwordVal) tempErrors.password = t('auth.password_required');
      else if (passwordVal.length < 6) tempErrors.password = t('auth.password_min_length', '密码长度至少为 6 位');
      else if (passwordVal.length > 128) tempErrors.password = t('auth.password_max_length', '密码长度不能超过 128 位');
      if (!confirmPasswordVal) tempErrors.confirm_password = t('auth.confirm_password_required');
      else if (passwordVal !== confirmPasswordVal) tempErrors.confirm_password = t('auth.passwords_not_match');
    };
    if (activeTab === 'username') {
      const trimmedUser = usernameVal.trim();
      if (!trimmedUser) tempErrors.username = t('auth.username_required');
      else if (trimmedUser.length < 5) tempErrors.username = t('auth.username_min_length', '用户名长度不能少于 5 个字符');
      else if (trimmedUser.length > 48) tempErrors.username = t('auth.username_max_length');
      validatePasswordPair();
    } else if (activeTab === 'email') {
      if (!emailVal.trim()) tempErrors.email = t('auth.email_required');
      else if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(emailVal.trim())) tempErrors.email = t('auth.email_invalid');
      if (!codeVal.trim()) tempErrors.code = t('auth.code_required');
      validatePasswordPair();
    } else if (activeTab === 'mobile') {
      if (!mobileVal.trim()) tempErrors.mobile = t('auth.mobile_required');
      if (!codeVal.trim()) tempErrors.code = t('auth.code_required');
      validatePasswordPair();
    }

    const needTos = settings?.agreement?.tos_enabled === true;
    const needPrivacy = settings?.agreement?.privacy_enabled === true;
    if ((needTos || needPrivacy) && !agreed) {
      tempErrors.agree = t('auth.agree_required', '您必须阅读并同意协议才能继续');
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

    try {
      await submitRegister(false);
    } catch (e: any) {
      const err = e?.response?.data?.error;
      if (!handleContactConflict(err)) {
        setFormError(toFormError(e));
        setShakeKey(k => k + 1);
      }
    } finally { 
      setTimeout(() => setLoading(false), 800); 
    }
  };

  const wechatAppId = settings?.wechat_oauth_app_id || '';
  const wechatBaseOrigin = settings?.wechat_oauth_callback_domain || window.location.origin;
  const wechatRedirectUri = `${wechatBaseOrigin}/api/v1/auth/oauth/wechat/callback`;

  useEffect(() => {
    const oauthError = searchParams.get('oauth_error');
    if (oauthError) {
      if (searchParams.get('type') === 'wechat') {
        setActiveTab('wechat');
        setWechatNonce(n => n + 1);
      }
      stripAuthParamsFromUrl();
      setFormError(oauthError);
      setShakeKey(k => k + 1);
      return;
    }
    const ticket = searchParams.get('wechat_ticket')?.trim() || '';
    if (!ticket) return;
    stripAuthParamsFromUrl();
    setWechatTicket(ticket);
    setActiveTab('wechat');
    setLoading(true);
    request
      .post('/auth/exchange-login-code', {
        code: ticket,
        intent: 'register',
        confirm_new_account: false,
      }, { skipErrorHandler: true } as any)
      .then((res: any) => {
        if (res?.token) {
          setWechatTicket('');
          setToken(res.token);
          setUser(res.user);
          finishRegisterNavigation();
        }
      })
      .catch((e: any) => {
        const err = e?.response?.data?.error;
        if (!handleContactConflict(err)) {
          setFormError(toFormError(e));
          setShakeKey(k => k + 1);
        }
      })
      .finally(() => {
        setLoading(false);
      });
  }, [searchParams]);

  useEffect(() => {
    if (!showWechat || !wechatAppId) {
      setWechatState('');
      setWechatStateError('');
      return;
    }
    let cancelled = false;
    setWechatState('');
    setWechatStateError('');
    const params: Record<string, string> = { 
      provider: 'wechat',
      origin: window.location.origin,
      intent: registrationTarget === '/merchant-center' ? 'merchant_register' : 'register',
    };
    if (aff) params.aff = aff;
    if (team) params.team = team;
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
  }, [showWechat, wechatAppId, aff, team, merchantCode, registrationTarget, settings?.wechat_oauth_callback_domain, wechatNonce, t]);

  useEffect(() => {
    if (activeTab === 'wechat' && effectiveRedirect) {
      savePendingAuthRedirect(effectiveRedirect);
    }
  }, [activeTab, effectiveRedirect]);

  const handleGoogleLogin = () => {
    if (effectiveRedirect) savePendingAuthRedirect(effectiveRedirect);
    // 发起时带上 aff/team，后端写入 OAuth state；cookie 作兜底
    const params = new URLSearchParams();
    params.set('intent', 'register');
    if (aff) params.set('aff', aff);
    if (team) params.set('team', team);
    if (merchantCode) params.set('mc', merchantCode);
    if (registrationTarget === '/merchant-center') params.set('intent', 'merchant_register');
    const tz = browserTimezone();
    if (tz) params.set('timezone', tz);
    params.set('origin', window.location.origin);
    const qs = params.toString();
    window.location.href = `/api/v1/auth/oauth/google${qs ? `?${qs}` : ''}`;
  };

  const layoutMethods: AuthMethodOption[] = [];
  if (showWechat) {
    layoutMethods.push({ 
      key: 'wechat', 
      label: t('auth.wechat_reg', '微信扫码注册'), 
      icon: <WechatOutlined style={{ fontSize: '18px', color: '#07C160' }} /> 
    });
  }
  if (showGoogle) {
    layoutMethods.push({ 
      key: 'google', 
      label: t('auth.google_reg', 'Google 注册'), 
      icon: <GoogleIcon className="w-4 h-4" />,
      onClick: handleGoogleLogin
    });
  }
  // 将所有的表单通道以图标形式追加入 layoutMethods
  regTabs.forEach(tab => {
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

  const bottomLinks = (
    <div className="flex items-center gap-1.5 text-xs text-zinc-500 dark:text-zinc-400">
      <span>{t('auth.have_account')}</span>
      <Link
        to={appendRedirectParam(urlAff ? `/login?aff=${encodeURIComponent(urlAff)}` : '/login', effectiveRedirect)}
        className="!text-zinc-900 dark:!text-zinc-100 hover:underline font-medium transition-colors"
      >
        {t('auth.login_link')}
      </Link>
    </div>
  );

  const baseTitle = settings?.site?.login_title || settings?.site?.name || 'Tkeapi';
  const registerTitle = t('auth.register_page_title', '{{site}} 注册', { site: baseTitle });
  const registerTitleUrl = settings?.site?.login_title_url || '';
  const registerSubtitle = settings?.site?.login_subtitle || 'Next-gen LLM API Gateway';
  const maintenanceMode = isSiteMaintenanceMode(settings);

  if (maintenanceMode) {
    return (
      <AuthLayout
        title={registerTitle}
        subtitle={registerSubtitle}
        titleHref={registerTitleUrl}
        logo={siteLogo}
        loading={false}
        bottomLinks={bottomLinks}
      >
        <div className="rounded-xl border border-amber-300/70 dark:border-amber-700/60 bg-amber-50/80 dark:bg-amber-950/30 p-5 text-center space-y-3">
          <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full bg-amber-500/15 text-amber-600 dark:text-amber-400">
            <ShieldAlert className="h-5 w-5" />
          </div>
          <div className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
            {t('auth.site_maintenance_register_title', '站点维护中，暂停新用户注册')}
          </div>
          <p className="text-xs leading-relaxed text-zinc-600 dark:text-zinc-400 m-0">
            {t(
              'auth.site_maintenance_register_desc',
              '站点当前处于关站维护模式，暂不支持新用户注册。已有账号可直接返回登录页登录查看。',
            )}
          </p>
          <div className="pt-1">
            <Link
              to={appendRedirectParam('/login', effectiveRedirect)}
              className="inline-flex items-center justify-center rounded-lg bg-zinc-900 dark:bg-zinc-100 px-4 py-2 text-xs font-medium !text-white dark:!text-zinc-900 hover:opacity-90 transition-opacity"
            >
              {t('auth.back_to_login')}
            </Link>
          </div>
        </div>
      </AuthLayout>
    );
  }

  return (
    <SignedInEntryGate enabled={!team} hold={Boolean(token && team)}>
    <AuthLayout
      title={registerTitle}
      subtitle={registerSubtitle}
      titleHref={registerTitleUrl}
      logo={siteLogo}
      loading={!settings || inviteConfigLoading}
      methodsLabel={t('auth.register_method')}
      methods={layoutMethods.length > 0 ? layoutMethods : undefined}
      activeMethod={activeTab}
      onMethodChange={handleTabChange}
      bottomLinks={bottomLinks}
    >
      {!contactConflict && (
        <TeamInviteAuthBanner redirect={effectiveRedirect} mode="register" />
      )}
      {contactConflict ? (
        <div className="space-y-4 mt-2">
          <div className="w-full rounded-md bg-amber-500/10 border border-amber-500/20 dark:bg-amber-500/15 dark:border-amber-500/30 px-3.5 py-2.5 text-xs font-medium text-amber-800 dark:text-amber-300 leading-relaxed text-center shadow-xs">
            {contactConflict.code === 'CONTACT_AT_LIMIT'
              ? t('auth.contact_at_limit_body', { count: contactConflict.boundCount, limit: contactConflict.limit })
              : activeTab === 'wechat'
                ? t('auth.contact_in_use_wechat')
                : activeTab === 'mobile'
                  ? t('auth.contact_in_use_mobile')
                  : t('auth.contact_in_use_email')}
          </div>
          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
          {contactConflict.code === 'CONTACT_IN_USE' ? (
            <>
              <button
                type="button"
                disabled={loading}
                onClick={continueNewAccount}
                className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
              >
                {loading && (
                  <Loader2 className="mr-2 h-4 w-4 animate-spin" />
                )}
                {t('auth.continue_register')}
              </button>
              <button
                type="button"
                disabled={loading}
                onClick={goLoginWithCurrentContact}
                className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 border border-zinc-200 dark:border-zinc-800 text-zinc-900 dark:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 h-9 px-4 py-2 w-full cursor-pointer disabled:opacity-50"
              >
                {t('auth.go_login')}
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                disabled={loading}
                onClick={goLoginWithCurrentContact}
                className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
              >
                {t('auth.go_login')}
              </button>
              <button
                type="button"
                disabled={loading}
                onClick={() => {
                  setContactConflict(null);
                  setWechatTicket('');
                  setFormError('');
                }}
                className="text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 w-full text-center transition-colors cursor-pointer disabled:opacity-50"
              >
                {t('common.back')}
              </button>
            </>
          )}
        </div>
      ) : activeTab === 'wechat' ? (
        <div key="wechat" className="flex flex-col items-center justify-center p-2 bg-background border border-zinc-200 dark:border-zinc-800 rounded-lg shadow-xs mt-2 animate-auth-tab-switch">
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
          {regTabs.length > 0 && (
            <button 
              type="button" 
              onClick={() => handleTabChange(regTabs[0]?.key || 'username')}
              className="text-xs text-zinc-500 hover:text-zinc-800 dark:hover:text-zinc-200 mt-2 transition-colors cursor-pointer"
            >
              {t('auth.back_to_registration', '返回注册方式')}
            </button>
          )}
        </div>
      ) : noRegistration ? (
        <div className="flex flex-col items-center justify-center py-6 text-center space-y-2 text-zinc-500">
          <ShieldAlert className="w-10 h-10 text-zinc-400 dark:text-zinc-600" />
          <p className="text-sm font-medium">{t('auth.registration_disabled')}</p>
          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
        </div>
      ) : regTabs.length === 0 ? (
        <div className="py-4 space-y-3">
          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}
          <button
            type="button"
            onClick={handleGoogleLogin}
            className="inline-flex items-center justify-center gap-2 rounded-md text-sm font-semibold transition-all duration-200 border border-zinc-200 dark:border-zinc-800 text-zinc-900 dark:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 h-9 px-4 py-2 w-full cursor-pointer"
          >
            <GoogleIcon className="w-4 h-4" />
            <span>{t('auth.google_reg', 'Google 注册')}</span>
          </button>
          {(Boolean(settings?.agreement?.tos_enabled) || Boolean(settings?.agreement?.privacy_enabled)) && (
            <p className="text-[11px] text-zinc-400 dark:text-zinc-500 text-center leading-relaxed select-none">
              {t('auth.register_agree_prefix', '注册即代表您已同意我们的')}{' '}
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
        <form onSubmit={handleSubmit} noValidate className="space-y-4">
          {regTabs.length > 1 && (
            <div
              className={`relative grid w-full p-1 bg-zinc-100 dark:bg-zinc-900 border border-zinc-200/50 dark:border-zinc-800/40 rounded-lg text-xs font-medium text-zinc-500 select-none ${
                regTabs.length === 3 ? 'grid-cols-3' : 'grid-cols-2'
              }`}
            >
              {regTabs.findIndex(tab => tab.key === activeTab) >= 0 && (
                <span
                  aria-hidden="true"
                  style={{
                    width: `calc((100% - 0.5rem) / ${regTabs.length})`,
                    transform: `translateX(${regTabs.findIndex(tab => tab.key === activeTab) * 100}%)`,
                  }}
                  className="pointer-events-none absolute top-1 bottom-1 left-1 rounded-md bg-background shadow-xs border border-zinc-200/50 dark:border-zinc-800/60 transition-transform duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]"
                />
              )}
              {regTabs.map(tab => {
                const isSelected = activeTab === tab.key;
                return (
                  <button
                    key={tab.key}
                    type="button"
                    onClick={() => handleTabChange(tab.key)}
                    className={`relative z-10 flex items-center justify-center gap-1 py-1.5 px-1.5 rounded-md whitespace-nowrap transition-all duration-200 active:scale-[0.97] cursor-pointer
                      ${isSelected
                        ? 'text-zinc-900 dark:text-zinc-100 font-semibold'
                        : 'hover:text-zinc-800 dark:hover:text-zinc-200'
                      }`}
                  >
                    <span className={`shrink-0 flex items-center transition-transform duration-200 ${isSelected ? 'scale-105' : ''}`}>{tab.icon}</span>
                    <span className="whitespace-nowrap leading-none">{tab.label}</span>
                  </button>
                );
              })}
            </div>
          )}

          {/* 1. 主账号输入字段（用户名 / 邮箱 / 手机号 保持输入框固定不跳动，仅平滑切换标签与属性） */}
          <div className="space-y-1.5 text-left">
            <label
              key={`label-${activeTab}`}
              className="block text-[13px] font-medium text-zinc-900 dark:text-zinc-100 animate-auth-tab-switch"
            >
              {activeTab === 'email'
                ? t('users.email')
                : activeTab === 'mobile'
                  ? t('profile.mobile', '手机号')
                  : t('login.username')}
            </label>
            <input
              type={activeTab === 'email' ? 'email' : activeTab === 'mobile' ? 'tel' : 'text'}
              placeholder={
                activeTab === 'email'
                  ? t('auth.email_placeholder')
                  : activeTab === 'mobile'
                    ? t('auth.mobile_placeholder')
                    : t('auth.username_placeholder')
              }
              maxLength={activeTab === 'username' ? 48 : undefined}
              value={activeTab === 'email' ? emailVal : activeTab === 'mobile' ? mobileVal : usernameVal}
              onChange={(e) => {
                const val = e.target.value;
                if (formError) setFormError('');
                if (activeTab === 'email') {
                  setEmailVal(val);
                  if (errors.email) setErrors(prev => ({ ...prev, email: '' }));
                } else if (activeTab === 'mobile') {
                  setMobileVal(val);
                  if (errors.mobile) setErrors(prev => ({ ...prev, mobile: '' }));
                } else {
                  setUsernameVal(val);
                  if (errors.username) setErrors(prev => ({ ...prev, username: '' }));
                }
              }}
              className={`flex h-9 w-full rounded-md border bg-transparent px-3 py-1 text-sm shadow-xs transition-colors duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                ${(activeTab === 'email' ? errors.email : activeTab === 'mobile' ? errors.mobile : errors.username)
                  ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive'
                  : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
            />
            {activeTab === 'username' && errors.username && (
              <p key={`reg-u-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.username}</p>
            )}
            {activeTab === 'email' && errors.email && (
              <p key={`reg-e-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.email}</p>
            )}
            {activeTab === 'mobile' && errors.mobile && (
              <p key={`reg-m-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.mobile}</p>
            )}
          </div>

          {/* 2. 验证码输入字段（邮箱/手机号模式平滑展开，用户名模式平滑收起，避免下方密码框突兀跳动） */}
          <div
            aria-hidden={activeTab !== 'email' && activeTab !== 'mobile'}
            className={`grid transition-[grid-template-rows,opacity,margin] duration-250 ease-[cubic-bezier(0.22,1,0.36,1)] ${
              activeTab === 'email' || activeTab === 'mobile'
                ? 'grid-rows-[1fr] opacity-100 mt-4'
                : 'grid-rows-[0fr] opacity-0 !mt-0 pointer-events-none'
            }`}
          >
            <div className="overflow-hidden px-0.5 -mx-0.5">
              <div className="space-y-1.5 text-left pb-0.5">
                <label className="block text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
                  {t('auth.code_placeholder')}
                </label>
                <div className="relative">
                  <input
                    type="text"
                    tabIndex={activeTab === 'email' || activeTab === 'mobile' ? 0 : -1}
                    placeholder={t('auth.code_placeholder')}
                    value={codeVal}
                    onChange={(e) => {
                      setCodeVal(e.target.value);
                      if (errors.code) setErrors(prev => ({ ...prev, code: '' }));
                      if (formError) setFormError('');
                    }}
                    className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-24 py-1 text-sm shadow-xs transition-colors duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                      ${errors.code ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
                  />
                  <button
                    type="button"
                    tabIndex={activeTab === 'email' || activeTab === 'mobile' ? 0 : -1}
                    disabled={
                      countdown > 0 ||
                      sendingCode ||
                      (activeTab === 'email' ? !emailVal.trim() : !mobileVal.trim())
                    }
                    onClick={activeTab === 'email' ? sendEmailCode : sendSmsCode}
                    className={`absolute right-1.5 top-1 h-7 px-2.5 rounded text-[11px] font-semibold border transition-all duration-200 flex items-center justify-center disabled:cursor-not-allowed disabled:opacity-50 disabled:pointer-events-none
                      ${(activeTab === 'email' ? emailVal.trim() : mobileVal.trim()) && countdown === 0 && !sendingCode
                        ? 'bg-zinc-100 dark:bg-zinc-900 border-zinc-200 dark:border-zinc-800 text-zinc-900 dark:text-zinc-50 hover:bg-zinc-200 dark:hover:bg-zinc-800 cursor-pointer'
                        : 'bg-transparent border-transparent text-zinc-400 dark:text-zinc-600'
                      }`}
                  >
                    {sendingCode ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : countdown > 0 ? (
                      `${countdown}s`
                    ) : (
                      t('auth.send_code')
                    )}
                  </button>
                </div>
                {errors.code && (
                  <p key={`reg-c-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.code}</p>
                )}
              </div>
            </div>
          </div>

          {/* 4. 密码输入字段 */}
          <div className="space-y-1.5 text-left">
            <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {t('auth.password_placeholder')}
            </label>
            <div className="relative">
              <input
                type={showPassword ? 'text' : 'password'}
                placeholder={t('auth.password_placeholder')}
                value={passwordVal}
                onChange={(e) => {
                  setPasswordVal(e.target.value);
                  if (errors.password) setErrors(prev => ({ ...prev, password: '' }));
                  if (formError) setFormError('');
                }}
                className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-10 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                  ${errors.password ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
              />
              <button
                type="button"
                onClick={() => setShowPassword(!showPassword)}
                className="absolute right-1.5 top-1.5 w-6.5 h-6.5 rounded flex items-center justify-center text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-all cursor-pointer"
              >
                {showPassword ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
              </button>
            </div>
            {errors.password && (
              <p key={`reg-p-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.password}</p>
            )}
          </div>

          {/* 5. 确认密码输入字段 */}
          <div className="space-y-1.5 text-left">
            <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {t('auth.confirm_password_placeholder')}
            </label>
            <div className="relative">
              <input
                type={showConfirmPassword ? 'text' : 'password'}
                placeholder={t('auth.confirm_password_placeholder')}
                value={confirmPasswordVal}
                onChange={(e) => {
                  setConfirmPasswordVal(e.target.value);
                  if (errors.confirm_password) setErrors(prev => ({ ...prev, confirm_password: '' }));
                  if (formError) setFormError('');
                }}
                className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-10 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                  ${errors.confirm_password ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
              />
              <button
                type="button"
                onClick={() => setShowConfirmPassword(!showConfirmPassword)}
                className="absolute right-1.5 top-1.5 w-6.5 h-6.5 rounded flex items-center justify-center text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-all cursor-pointer"
              >
                {showConfirmPassword ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
              </button>
            </div>
            {errors.confirm_password && (
              <p key={`reg-cp-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.confirm_password}</p>
            )}
          </div>

          {/* 注册同意协议勾选框 */}
          {(Boolean(settings?.agreement?.tos_enabled) || Boolean(settings?.agreement?.privacy_enabled)) && (
            <div className="space-y-1 text-left">
              <label className="flex items-start gap-2 text-[12px] text-zinc-500 dark:text-zinc-400 select-none cursor-pointer">
                <input
                  type="checkbox"
                  checked={agreed}
                  onChange={(e) => {
                    setAgreed(e.target.checked);
                    if (errors.agree) setErrors(prev => ({ ...prev, agree: '' }));
                  }}
                  className="mt-0.5 h-3.5 w-3.5 rounded border-zinc-300 text-zinc-900 focus:ring-zinc-900/10 dark:border-zinc-800 dark:bg-zinc-900 dark:focus:ring-zinc-300/10 cursor-pointer"
                />
                <span className="leading-relaxed">
                  {t('auth.agree_prefix', '我已阅读并同意我们的')}{' '}
                  {settings?.agreement?.tos_enabled === true && (
                    <a href={getAgreementUrl('tos')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-700 dark:!text-zinc-300 hover:!text-zinc-950 dark:hover:!text-zinc-50 hover:underline font-semibold transition-colors">
                      {t('auth.terms_of_service', '《服务条款》')}
                    </a>
                  )}
                  {settings?.agreement?.tos_enabled === true && settings?.agreement?.privacy_enabled === true && (
                    <span> {t('auth.and', '和')} </span>
                  )}
                  {settings?.agreement?.privacy_enabled === true && (
                    <a href={getAgreementUrl('privacy')} target="_blank" rel="noopener noreferrer" className="whitespace-nowrap !text-zinc-700 dark:!text-zinc-300 hover:!text-zinc-950 dark:hover:!text-zinc-50 hover:underline font-semibold transition-colors">
                      {t('auth.privacy_policy', '《隐私协议》')}
                    </a>
                  )}
                </span>
              </label>
              {errors.agree && (
                <p key={`reg-ag-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake pl-5.5">{errors.agree}</p>
              )}
            </div>
          )}

          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}

          {/* 极致黑白灰反转注册按钮 */}
          <button
            type="submit"
            disabled={loading}
            className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
          >
            {loading && (
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            )}
            {t('auth.register_btn')}
          </button>

        </form>
      )}
    </AuthLayout>
    </SignedInEntryGate>
  );
};

export default Register;
