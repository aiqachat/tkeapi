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
  Mail,
  Phone,
  Eye,
  EyeOff,
  Loader2,
  ShieldCheck,
} from 'lucide-react';
import request from '../../utils/request';
import { apiErrMsg } from '../../utils/apiErr';
import { useTranslation } from 'react-i18next';
import useSettingsStore from '../../store/settings';
import { isSiteMaintenanceMode } from '../../utils/siteMode';
import AuthLayout from '../../layouts/AuthLayout';
import type { AuthMethodOption } from '../../layouts/AuthLayout';
import AccountPickModal from './AccountPickModal';
import { appendRedirectParam, resolvePostAuthRedirect } from '../../utils/safeRedirect';

/** 发送成功后的倒计时（秒） */
const CODE_COOLDOWN_SUCCESS = 60;
/** 发送失败后的短冷却，防止连点刷错误弹窗（秒） */
const CODE_COOLDOWN_ERROR = 3;

const ForgotPassword: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const { settings, fetchSettings } = useSettingsStore();
  const loginReturnPath = appendRedirectParam('/login', resolvePostAuthRedirect(searchParams));

  useEffect(() => {
    void fetchSettings(true);
  }, []);

  const [loading, setLoading] = useState(false);
  const [sendingCode, setSendingCode] = useState(false);
  const [countdown, setCountdown] = useState(0);
  /** 同步锁：React state 更新前就能挡住连点 */
  const sendingCodeRef = useRef(false);
  /** 冷却截止时间戳：避免 finally 解锁与 countdown state 提交之间的竞态 */
  const cooldownUntilRef = useRef(0);

  // 表单状态值
  const [targetVal, setTargetVal] = useState('');
  const [codeVal, setCodeVal] = useState('');
  const [passwordVal, setPasswordVal] = useState('');
  const [confirmVal, setConfirmVal] = useState('');
  const [activeTab, setActiveTab] = useState('');

  // 密码眼睛状态
  const [showPassword, setShowPassword] = useState(false);
  const [showConfirmPassword, setShowConfirmPassword] = useState(false);

  // 错误提示
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [formError, setFormError] = useState('');
  const [shakeKey, setShakeKey] = useState(0);
  const [selectOpen, setSelectOpen] = useState(false);
  const [candidates, setCandidates] = useState<{ uid: string; username: string; nickname?: string | null }[]>([]);
  const [selectedUid, setSelectedUid] = useState<string>('');

  const login = settings?.login;
  const maintenanceMode = isSiteMaintenanceMode(settings);

  const recoveryTabs: {
    key: 'mobile' | 'email' | 'totp';
    label: string;
    shortLabel: string;
    icon: React.ReactNode;
    placeholder: string;
  }[] = [];
  if (login?.enable_mobile_password_recovery) {
    recoveryTabs.push({
      key: 'mobile',
      label: t('auth.mobile_recovery'),
      shortLabel: t('profile.mobile', '手机号'),
      icon: <Phone className="w-3.5 h-3.5" />,
      placeholder: t('auth.mobile_placeholder'),
    });
  }
  if (login?.enable_email_password_recovery) {
    recoveryTabs.push({
      key: 'email',
      label: t('auth.email_recovery'),
      shortLabel: t('profile.email', '邮箱'),
      icon: <Mail className="w-3.5 h-3.5" />,
      placeholder: t('auth.email_placeholder'),
    });
  }
  if (login?.enable_totp && login?.enable_totp_password_recovery) {
    recoveryTabs.push({
      key: 'totp',
      label: t('auth.totp_recovery', '2FA 验证器找回'),
      shortLabel: t('auth.totp_recovery_short', '2FA 验证'),
      icon: <ShieldCheck className="w-3.5 h-3.5" />,
      placeholder: t('auth.totp_account_placeholder', '输入验证器中显示的用户名或 UID'),
    });
  }

  const recoveryKeysSignature = recoveryTabs.map((tab) => tab.key).join(',');

  useEffect(() => {
    if (!settings || maintenanceMode) return;
    if (recoveryTabs.length === 0) {
      message.warning(t('auth.password_recovery_disabled', '站点暂未开启找回密码功能'));
      navigate(loginReturnPath, { replace: true });
      return;
    }
    if (!activeTab || !recoveryTabs.some((tab) => tab.key === activeTab)) {
      setActiveTab(recoveryTabs[0].key);
    }
  }, [settings, maintenanceMode, recoveryKeysSignature, activeTab, navigate, t, loginReturnPath]);

  useEffect(() => {
    setTargetVal('');
    setCodeVal('');
    setPasswordVal('');
    setConfirmVal('');
    setSelectedUid('');
    setSelectOpen(false);
    setCandidates([]);
    // 不重置 countdown：切换找回方式不能绕过冷却
    setErrors({});
    setFormError('');
  }, [activeTab]);

  useEffect(() => {
    if (countdown <= 0) return;
    const timer = setTimeout(() => setCountdown(c => c - 1), 1000);
    return () => clearTimeout(timer);
  }, [countdown]);

  const startCooldown = (seconds: number) => {
    cooldownUntilRef.current = Date.now() + seconds * 1000;
    setCountdown(seconds);
  };

  const isBlocked = () =>
    sendingCodeRef.current || Date.now() < cooldownUntilRef.current || countdown > 0;

  const currentTab = recoveryTabs.find(tab => tab.key === activeTab) || recoveryTabs[0];
  const isTotpMode = currentTab?.key === 'totp';

  // 发送验证码逻辑（同步锁 + 成功/失败冷却，防连点刷弹窗）
  const onSendCode = async () => {
    if (!currentTab || isTotpMode || isBlocked()) return;
    if (!targetVal.trim()) {
      setErrors(prev => ({ ...prev, target: currentTab.key === 'email' ? t('auth.email_required') : t('auth.mobile_required') }));
      setShakeKey(k => k + 1);
      return;
    }
    if (currentTab.key === 'email' && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(targetVal.trim())) {
      setErrors(prev => ({ ...prev, target: t('auth.email_invalid') }));
      setShakeKey(k => k + 1);
      return;
    }

    sendingCodeRef.current = true;
    setSendingCode(true);
    setErrors(prev => ({ ...prev, target: '' }));
    setFormError('');
    try {
      if (currentTab.key === 'email') {
        await request.post('/auth/send-code', { email: targetVal.trim(), purpose: 'reset_password' }, { skipErrorHandler: true } as any);
        message.success(t('auth.code_sent'));
      } else {
        await request.post('/auth/send-sms-code', { mobile: targetVal.trim(), purpose: 'reset_password' }, { skipErrorHandler: true } as any);
        message.success(t('auth.sms_code_sent'));
      }
      startCooldown(CODE_COOLDOWN_SUCCESS);
    } catch (error: any) {
      setFormError(apiErrMsg(error, t('common.error')));
      setShakeKey(k => k + 1);
      startCooldown(CODE_COOLDOWN_ERROR);
    } finally {
      sendingCodeRef.current = false;
      setSendingCode(false);
    }
  };

  const handleTabChange = (key: string) => {
    setActiveTab(key);
  };

  // 重置密码提交逻辑
  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (loading || !currentTab) return;

    // 行内校验
    const tempErrors: Record<string, string> = {};
    if (!targetVal.trim()) {
      tempErrors.target =
        currentTab.key === 'email'
          ? t('auth.email_required')
          : currentTab.key === 'mobile'
            ? t('auth.mobile_required')
            : t('auth.totp_account_required', '请输入用户名、UID、邮箱或手机号');
    } else if (currentTab.key === 'email' && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(targetVal.trim())) {
      tempErrors.target = t('auth.email_invalid');
    }
    if (!codeVal.trim()) {
      tempErrors.code = isTotpMode
        ? t('login.totp_code_required', '请输入 6 位动态验证码或恢复代码')
        : t('auth.code_required');
    }
    if (!passwordVal) {
      tempErrors.password = t('auth.new_password_required');
    } else if (passwordVal.length < 6) {
      tempErrors.password = t('auth.password_min_length', '密码长度至少为 6 位');
    } else if (passwordVal.length > 128) {
      tempErrors.password = t('auth.password_max_length', '密码长度不能超过 128 位');
    }
    if (!confirmVal) {
      tempErrors.confirm = t('auth.confirm_password_required');
    } else if (passwordVal !== confirmVal) {
      tempErrors.confirm = t('auth.passwords_not_match');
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
    await postReset(selectedUid);
  };

  const postReset = async (uid?: string) => {
    if (!currentTab) return;
    try {
      const payload: Record<string, string> = {
        method: currentTab.key,
        code: codeVal.trim(),
        new_password: passwordVal,
      };
      if (currentTab.key === 'email') {
        payload.email = targetVal.trim();
      } else if (currentTab.key === 'mobile') {
        payload.mobile = targetVal.trim();
      } else {
        payload.account = targetVal.trim();
      }
      if (uid && !isTotpMode) payload.uid = uid;
      await request.post('/auth/reset-password', payload, { skipErrorHandler: true } as any);
      try {
        sessionStorage.removeItem('tokensbyte_user_login_lockout');
      } catch {
        // 忽略无痕模式等存储受限场景
      }
      setSelectOpen(false);
      message.success(t('auth.reset_password_success'));
      navigate(loginReturnPath);
    } catch (error: any) {
      const err = error.response?.data?.error;
      if (!isTotpMode && err?.error_code === 'ACCOUNT_SELECT_REQUIRED' && Array.isArray(err.candidates)) {
        setCandidates(err.candidates);
        setSelectOpen(true);
        setLoading(false);
        return;
      }
      setFormError(apiErrMsg(error, t('common.error')));
      setShakeKey(k => k + 1);
    } finally {
      setLoading(false);
    }
  };

  const handleSelectAccount = async (uid: string) => {
    setSelectedUid(uid);
    setLoading(true);
    await postReset(uid);
  };

  const layoutMethods: AuthMethodOption[] = recoveryTabs.map(tab => ({ key: tab.key, label: tab.label, icon: tab.icon }));

  const bottomLinks = (
    <Link to={loginReturnPath} className="!text-zinc-900 dark:!text-zinc-100 hover:underline transition-colors font-medium text-xs">
      {t('auth.back_to_login')}
    </Link>
  );

  if (maintenanceMode) {
    return (
      <AuthLayout
        title={t('auth.reset_password_title')}
        subtitle={t('auth.reset_password_subtitle')}
        titleHref={settings?.site?.login_title_url || ''}
        logo={settings?.site?.logo}
        loading={false}
        bottomLinks={bottomLinks}
      >
        <div className="rounded-xl border border-amber-300/70 dark:border-amber-700/60 bg-amber-50/80 dark:bg-amber-950/30 p-5 text-center space-y-3">
          <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-full bg-amber-500/15 text-amber-600 dark:text-amber-400">
            <ShieldCheck className="h-5 w-5" />
          </div>
          <div className="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
            {t('auth.site_maintenance_recovery_title', '站点维护中，暂停找回密码')}
          </div>
          <p className="text-xs leading-relaxed text-zinc-600 dark:text-zinc-400 m-0">
            {t(
              'auth.site_maintenance_recovery_desc',
              '站点当前处于关站维护模式，暂不支持找回密码操作。请待维护结束后再试，或返回登录页。',
            )}
          </p>
          <div className="pt-1">
            <Link
              to={loginReturnPath}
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
    <AuthLayout
      title={t('auth.reset_password_title')}
      subtitle={
        isTotpMode
          ? t('auth.reset_password_totp_subtitle', '通过已绑定的两步验证 (2FA) 重置您的账号密码')
          : t('auth.reset_password_subtitle')
      }
      titleHref={settings?.site?.login_title_url || ''}
      logo={settings?.site?.logo}
      loading={!settings}
      methodsLabel={t('auth.recovery_method')}
      methods={recoveryTabs.length > 1 ? layoutMethods : undefined}
      activeMethod={activeTab}
      onMethodChange={handleTabChange}
      bottomLinks={bottomLinks}
    >
      {selectOpen ? (
        <AccountPickModal
          title={t('auth.select_account_title')}
          hint={t('auth.select_reset_hint')}
          loading={loading}
          error={formError}
          backLabel={t('common.back')}
          candidates={candidates}
          onSelect={handleSelectAccount}
          onBack={() => {
            setSelectOpen(false);
            setFormError('');
          }}
        />
      ) : currentTab && (
        <form onSubmit={handleSubmit} noValidate className="space-y-4">
          
          {/* 选项切换（在有多个找回方式时，支持 2~3 项自适应滑块） */}
          {recoveryTabs.length > 1 && (
            <div
              style={{ gridTemplateColumns: `repeat(${recoveryTabs.length}, minmax(0, 1fr))` }}
              className="relative grid w-full p-1 bg-zinc-100 dark:bg-zinc-900 border border-zinc-200/50 dark:border-zinc-800/40 rounded-lg text-xs font-medium text-zinc-500 select-none"
            >
              {recoveryTabs.findIndex(tab => tab.key === currentTab.key) >= 0 && (
                <span
                  aria-hidden="true"
                  style={{
                    width: `calc((100% - 0.5rem) / ${recoveryTabs.length})`,
                    transform: `translateX(${recoveryTabs.findIndex(tab => tab.key === currentTab.key) * 100}%)`,
                  }}
                  className="pointer-events-none absolute top-1 bottom-1 left-1 rounded-md bg-background shadow-xs border border-zinc-200/50 dark:border-zinc-800/60 transition-transform duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]"
                />
              )}
              {recoveryTabs.map(tab => {
                const isSelected = currentTab.key === tab.key;
                return (
                  <button
                    key={tab.key}
                    type="button"
                    onClick={() => handleTabChange(tab.key)}
                    className={`relative z-10 flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-md whitespace-nowrap transition-all duration-200 active:scale-[0.97] cursor-pointer
                      ${isSelected 
                        ? 'text-zinc-900 dark:text-zinc-100 font-semibold' 
                        : 'hover:text-zinc-800 dark:hover:text-zinc-200'
                      }`}
                  >
                    <span className={`shrink-0 flex items-center transition-transform duration-200 ${isSelected ? 'scale-105' : ''}`}>{tab.icon}</span>
                    <span className="whitespace-nowrap leading-none">
                      {tab.shortLabel}
                    </span>
                  </button>
                );
              })}
            </div>
          )}

          {/* 账号（邮箱/手机/2FA账号）输入字段 */}
          <div className="space-y-1.5 text-left">
            <label key={`label-${currentTab.key}`} className="block text-[13px] font-medium text-zinc-900 dark:text-zinc-100 animate-auth-tab-switch">
              {isTotpMode ? t('auth.totp_account_label', '账号（用户名 / UID / 邮箱 / 手机号）') : currentTab.label}
            </label>
            <input
              type={currentTab.key === 'email' ? 'email' : currentTab.key === 'mobile' ? 'tel' : 'text'}
              placeholder={currentTab.placeholder}
              value={targetVal}
              onChange={(e) => {
                setTargetVal(e.target.value);
                if (errors.target) setErrors(prev => ({ ...prev, target: '' }));
                if (formError) setFormError('');
              }}
              className={`flex h-9 w-full rounded-md border bg-transparent px-3 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                ${errors.target ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
            />
            {errors.target && (
              <p key={`fp-t-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.target}</p>
            )}
          </div>

          {/* 验证码 / 2FA 动态码输入字段 */}
          <div className="space-y-1.5 text-left">
            <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {isTotpMode ? t('login.totp_code_label', '动态验证码 / 恢复代码') : t('auth.code_placeholder')}
            </label>
            {isTotpMode ? (
              <>
                <input
                  type="text"
                  maxLength={16}
                  placeholder={t('login.totp_code_placeholder', '请输入 6 位动态口令或 8 位恢复代码')}
                  value={codeVal}
                  onChange={(e) => {
                    setCodeVal(e.target.value);
                    if (errors.code) setErrors(prev => ({ ...prev, code: '' }));
                    if (formError) setFormError('');
                  }}
                  className={`flex h-9 w-full rounded-md border bg-transparent px-3 py-1 text-sm font-mono tracking-wider shadow-xs transition-all duration-200 placeholder:font-sans placeholder:tracking-normal placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                    ${errors.code ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
                />
                <p className="text-[11px] text-zinc-500 dark:text-zinc-400 leading-relaxed">
                  {t('auth.totp_recovery_hint', '请打开身份验证器 App 查看 6 位动态口令，或输入一次性备用恢复代码；同一邮箱/手机号绑定多个账号时请直接填写用户名或 UID。')}
                </p>
              </>
            ) : (
              <div className="relative">
                <input
                  type="text"
                  placeholder={t('auth.code_placeholder')}
                  value={codeVal}
                  onChange={(e) => {
                    setCodeVal(e.target.value);
                    if (errors.code) setErrors(prev => ({ ...prev, code: '' }));
                    if (formError) setFormError('');
                  }}
                  className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-24 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                    ${errors.code ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
                />
                <button
                  type="button"
                  disabled={countdown > 0 || sendingCode || !targetVal.trim()}
                  onClick={onSendCode}
                  className={`absolute right-1.5 top-1 h-7 px-2.5 rounded text-[11px] font-semibold border transition-all duration-200 flex items-center justify-center disabled:cursor-not-allowed disabled:opacity-50 disabled:pointer-events-none
                    ${targetVal.trim() && countdown === 0 && !sendingCode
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
            )}
            {errors.code && (
              <p key={`fp-c-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.code}</p>
            )}
          </div>

          {/* 新密码输入字段 */}
          <div className="space-y-1.5 text-left">
            <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {t('auth.new_password_placeholder')}
            </label>
            <div className="relative">
              <input
                type={showPassword ? 'text' : 'password'}
                placeholder={t('auth.new_password_placeholder')}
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
              <p key={`fp-p-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.password}</p>
            )}
          </div>

          {/* 确认新密码输入字段 */}
          <div className="space-y-1.5 text-left">
            <label className="text-[13px] font-medium text-zinc-900 dark:text-zinc-100">
              {t('auth.confirm_password_placeholder')}
            </label>
            <div className="relative">
              <input
                type={showConfirmPassword ? 'text' : 'password'}
                placeholder={t('auth.confirm_password_placeholder')}
                value={confirmVal}
                onChange={(e) => {
                  setConfirmVal(e.target.value);
                  if (errors.confirm) setErrors(prev => ({ ...prev, confirm: '' }));
                  if (formError) setFormError('');
                }}
                className={`flex h-9 w-full rounded-md border bg-transparent pl-3 pr-10 py-1 text-sm shadow-xs transition-all duration-200 placeholder:text-zinc-400/70 dark:placeholder:text-zinc-600/70 focus-visible:outline-none focus-visible:ring-1 disabled:cursor-not-allowed disabled:opacity-50
                  ${errors.confirm ? 'border-destructive focus-visible:ring-destructive focus-visible:border-destructive' : 'border-zinc-200 dark:border-zinc-800 focus-visible:border-zinc-950 dark:focus-visible:border-zinc-300 focus-visible:ring-zinc-950/10 dark:focus-visible:ring-zinc-300/10'}`}
              />
              <button
                type="button"
                onClick={() => setShowConfirmPassword(!showConfirmPassword)}
                className="absolute right-1.5 top-1.5 w-6.5 h-6.5 rounded flex items-center justify-center text-zinc-400 hover:text-zinc-900 dark:hover:text-zinc-100 hover:bg-zinc-100 dark:hover:bg-zinc-900 transition-all cursor-pointer"
              >
                {showConfirmPassword ? <EyeOff className="w-4 h-4" /> : <Eye className="w-4 h-4" />}
              </button>
            </div>
            {errors.confirm && (
              <p key={`fp-cp-${shakeKey}`} className="text-[11px] font-medium text-destructive animate-shake">{errors.confirm}</p>
            )}
          </div>

          {formError && (
            <p key={`form-${shakeKey}`} className="text-[12px] font-medium text-destructive text-center animate-shake">{formError}</p>
          )}

          {/* 极致黑白灰反转重置密码按钮 */}
          <button
            type="submit"
            disabled={loading}
            className="inline-flex items-center justify-center rounded-md text-sm font-semibold transition-all duration-200 focus-visible:outline-none focus-visible:ring-1 disabled:pointer-events-none disabled:opacity-50 bg-zinc-900 text-zinc-50 hover:bg-zinc-900/90 dark:bg-zinc-50 dark:text-zinc-900 dark:hover:bg-zinc-50/90 shadow-sm h-9 px-4 py-2 w-full cursor-pointer"
          >
            {loading && (
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
            )}
            {t('auth.reset_password_btn')}
          </button>

        </form>
      )}
    </AuthLayout>
  );
};

export default ForgotPassword;
