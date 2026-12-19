/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useRef, useState } from 'react';
import { App, Button, Input, Modal } from 'antd';
import { LockOutlined, SafetyCertificateOutlined } from '@ant-design/icons';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../store/auth';
import useSettingsStore from '../store/settings';
import useAdminSecurityModalStore from '../store/adminSecurityModal';
import {
  fetchSettingPlainSecret,
  fetchTokenPlainKey,
  parseTotpGuardError,
  sendTokenSecretCode,
  type SensitiveGuardCredential,
} from '../utils/tokenSecret';

type PendingGuardAction = (totpCode?: string, cred?: SensitiveGuardCredential) => Promise<void>;

/**
 * 统一的按需取密 + 高危操作安全守卫 Hook：
 * - 免验窗口期内（可在后台设置，默认 15 分钟）直接执行原动作；
 * - 已绑定 2FA 时自动弹出 6 位动态验证码核验框；
 * - 管理员未绑定 2FA 且未强制要求时，自动弹出管理员登录密码确认框并引导升级 2FA；
 * - 强制管控且未绑定 2FA 时，引导原地完成 2FA 绑定（管理端直接在后台弹窗打开，不跳离后台）。
 */
export function usePlainTokenAction(options?: { onBeforeNavigateSetup?: () => void }) {
  const { t } = useTranslation();
  const { message, modal } = App.useApp();
  const navigate = useNavigate();
  const user = useAuthStore((s) => s.user);
  const settings = useSettingsStore((s) => s.settings);
  const openAdminSecurityModal = useAdminSecurityModalStore((s) => s.openAdminSecurityModal);

  const [guardOpen, setGuardOpen] = useState(false);
  const [guardMode, setGuardMode] = useState<'totp' | 'password' | 'contact'>('totp');
  const [contactTarget, setContactTarget] = useState('');
  const [contactChannel, setContactChannel] = useState<'sms' | 'email'>('sms');
  const [sendingCode, setSendingCode] = useState(false);
  const plainAdminRef = useRef(false);
  const [secretInput, setSecretInput] = useState('');
  const [guardError, setGuardError] = useState<string | null>(null);
  const [guardLoading, setGuardLoading] = useState(false);
  const [fetchingPlain, setFetchingPlain] = useState(false);
  const [pendingAction, setPendingAction] = useState<PendingGuardAction | null>(null);

  const sudoMinutes = settings?.login?.totp_sudo_minutes ?? 15;
  const isAdmin = user?.role === 'admin';
  const isAdminImpersonated = user?.admin_impersonated === true;

  const openTotpSetup = useCallback(() => {
    options?.onBeforeNavigateSetup?.();
    if (isAdmin) openAdminSecurityModal({ action: 'setup_totp' });
    else navigate('/profile?action=setup_totp');
  }, [isAdmin, navigate, openAdminSecurityModal, options]);

  const openSetupGuide = useCallback((serverMsg: string) => {
    if (isAdminImpersonated) {
      modal.warning({
        title: t('tokens.totp_setup_required_title', '需要绑定两步验证 (2FA)'),
        icon: <SafetyCertificateOutlined style={{ color: '#faad14' }} />,
        content:
          serverMsg ||
          t(
            'tokens.impersonate_admin_totp_setup_desc',
            '当前系统安全策略要求管理员必须先绑定两步验证 (2FA)。请返回管理后台「账号与 2FA 安全」为当前管理员账号完成绑定后重试。',
          ),
        okText: t('common.confirm', '确认'),
        zIndex: 1300,
      });
      return;
    }
    modal.confirm({
      title: t('tokens.totp_setup_required_title', '需要绑定两步验证 (2FA)'),
      icon: <SafetyCertificateOutlined style={{ color: '#faad14' }} />,
      content: serverMsg || t('tokens.totp_setup_required_desc', '系统安全策略已启用强制管控，查看密钥或执行高危操作前必须先完成两步验证绑定。'),
      okText: t('tokens.go_to_setup_totp', '立即前往绑定'),
      cancelText: t('common.cancel', '取消'),
      zIndex: 1300,
      onOk: openTotpSetup,
    });
  }, [isAdminImpersonated, modal, openTotpSetup, t]);

  const openBindGuide = useCallback((serverMsg: string) => {
    modal.confirm({
      title: t('tokens.secret_bind_required_title', '需要先绑定安全验证方式'),
      icon: <SafetyCertificateOutlined style={{ color: '#faad14' }} />,
      content: serverMsg || t('tokens.secret_bind_required_desc', '复制或查看 API 密钥前，请先绑定手机号、邮箱或两步验证。'),
      okText: t('tokens.go_bind', '去绑定'),
      cancelText: t('common.cancel', '取消'),
      zIndex: 1300,
      onOk: () => navigate('/profile'),
    });
  }, [modal, navigate, t]);

  const deliverContactCode = useCallback(async () => {
    setSendingCode(true);
    setGuardError(null);
    try {
      const res = await sendTokenSecretCode(plainAdminRef.current);
      if (res?.target_masked) setContactTarget(res.target_masked);
      if (res?.channel === 'sms' || res?.channel === 'email') setContactChannel(res.channel);
    } catch (err) {
      setGuardError(parseTotpGuardError(err).message || t('common.failed', '发送验证码失败'));
    } finally {
      setSendingCode(false);
    }
  }, [t]);

  const runWithTotpRetry = useCallback(async (action: PendingGuardAction): Promise<boolean> => {
    setFetchingPlain(true);
    try {
      await action();
      return true;
    } catch (err) {
      const parsed = parseTotpGuardError(err);
      if (parsed.kind === 'require_setup') {
        openSetupGuide(parsed.message);
        return false;
      }
      if (parsed.kind === 'require_bind') {
        openBindGuide(parsed.message);
        return false;
      }
      if (parsed.kind === 'require_contact') {
        setGuardMode('contact');
        setContactChannel(parsed.channel === 'email' ? 'email' : 'sms');
        setContactTarget(parsed.target || '');
        setPendingAction(() => action);
        setSecretInput('');
        setGuardError(null);
        setGuardOpen(true);
        void deliverContactCode();
        return false;
      }
      if (parsed.kind === 'require_totp' || parsed.kind === 'require_admin_password') {
        setGuardMode(parsed.kind === 'require_admin_password' ? 'password' : 'totp');
        setPendingAction(() => action);
        setSecretInput('');
        setGuardError(null);
        setGuardOpen(true);
        return false;
      }
      message.error(parsed.message || t('common.failed', '操作失败'));
      return false;
    } finally {
      setFetchingPlain(false);
    }
  }, [deliverContactCode, message, openBindGuide, openSetupGuide, t]);

  const runWithPlainKey = useCallback(
    async (tokenId: number, onPlain: (plainKey: string) => unknown, adminEndpoint = false): Promise<boolean> => {
      plainAdminRef.current = adminEndpoint;
      return runWithTotpRetry(async (code, cred) => {
        const merged = cred ?? (code ? { totpCode: code } : undefined);
        await onPlain(await fetchTokenPlainKey(tokenId, merged, adminEndpoint));
      });
    },
    [runWithTotpRetry],
  );

  const requestSettingSecret = useCallback(
    (section: string, field: string, subKey?: string) => (onPlain: (plain: string) => unknown) => {
      void runWithTotpRetry(async (_code, cred) => {
        await onPlain(await fetchSettingPlainSecret({ section, field, ...(subKey ? { sub_key: subKey } : {}) }, cred));
      });
    },
    [runWithTotpRetry],
  );

  const closeGuard = () => {
    setGuardOpen(false);
    setPendingAction(null);
    setSecretInput('');
    setGuardError(null);
  };

  const handleGuardSubmit = useCallback(async () => {
    if (!secretInput.trim()) {
      setGuardError(
        guardMode === 'password'
          ? t('tokens.enter_admin_password', '请输入当前管理员登录密码')
          : guardMode === 'contact'
            ? t('tokens.contact_code_placeholder', '请输入 6 位验证码')
            : t('tokens.enter_totp_code', '请输入 6 位动态验证码或备用代码'),
      );
      return;
    }
    if (!pendingAction) {
      closeGuard();
      return;
    }
    setGuardError(null);
    setGuardLoading(true);
    try {
      const cred: SensitiveGuardCredential =
        guardMode === 'password' ? { adminPassword: secretInput } : { totpCode: secretInput.trim() };
      await pendingAction(cred.totpCode, cred);
      closeGuard();
    } catch (err) {
      const parsed = parseTotpGuardError(err);
      if (parsed.kind === 'require_setup') {
        closeGuard();
        openSetupGuide(parsed.message);
      } else if (parsed.kind === 'require_totp' || parsed.kind === 'require_admin_password') {
        setGuardMode(parsed.kind === 'require_admin_password' ? 'password' : 'totp');
        setSecretInput('');
        setGuardError(parsed.message);
      } else if (parsed.isServerError) {
        closeGuard();
        message.error(t('common.server_error_retry', '服务端异常，请稍后重试'));
      } else {
        setGuardError(parsed.message || t('common.failed', '验证失败'));
      }
    } finally {
      setGuardLoading(false);
    }
  }, [guardMode, message, openSetupGuide, pendingAction, secretInput, t]);

  const sharedInputProps = {
    value: secretInput,
    status: guardError ? ('error' as const) : undefined,
    autoFocus: true,
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      setSecretInput(e.target.value);
      if (guardError) setGuardError(null);
    },
    onPressEnter: () => void handleGuardSubmit(),
  };

  const sudoWindowHint = sudoMinutes > 0
    ? t('tokens.sudo_window_hint', '验证通过后 {{minutes}} 分钟内查看密钥或执行高危操作免重复输入（可在安全设置中调整时长）。', { minutes: sudoMinutes })
    : t('tokens.sudo_window_zero_hint', '当前已设为每次查看密钥或执行高危操作均需实时验证。');

  const totpModal: React.ReactNode = (
    <Modal
      title={
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 15, fontWeight: 600 }}>
          {guardMode === 'password' ? <LockOutlined style={{ color: '#faad14' }} /> : <SafetyCertificateOutlined style={{ color: '#1677ff' }} />}
          <span>
            {guardMode === 'password'
              ? t('tokens.admin_pwd_verify_title', '管理员密码安全确认')
              : guardMode === 'contact'
                ? t('tokens.secret_contact_verify_title', '验证身份后查看密钥')
                : t('tokens.totp_verify_title', '两步验证 (2FA) 安全确认')}
          </span>
        </div>
      }
      open={guardOpen}
      zIndex={1250}
      centered
      destroyOnHidden
      onCancel={closeGuard}
      onOk={() => void handleGuardSubmit()}
      confirmLoading={guardLoading}
      okText={t('common.confirm', '确认')}
      cancelText={t('common.cancel', '取消')}
    >
      <div style={{ marginBottom: 14, opacity: 0.82, fontSize: 13, lineHeight: 1.6 }}>
        {guardMode === 'password'
          ? t('tokens.admin_pwd_verify_desc', '当前账号尚未开启两步验证 (2FA)，请输入管理员登录密码完成安全确认。')
          : guardMode === 'contact'
            ? t('tokens.secret_contact_verify_desc', '验证码已发送至 {{target}}。验证通过后，复制和展示密钥在免验时长内无需再次验证。', {
                target: contactTarget || (contactChannel === 'sms' ? t('tokens.bound_mobile', '已绑定手机号') : t('tokens.bound_email', '已绑定邮箱')),
              })
            : t('tokens.totp_verify_desc', '当前操作受两步验证保护，请输入身份验证器 App 上的 6 位动态验证码或备用恢复代码。')}
      </div>
      {guardMode === 'password' ? (
        <Input.Password
          {...sharedInputProps}
          placeholder={t('tokens.admin_pwd_placeholder', '请输入当前管理员登录密码')}
          autoComplete="current-password"
          style={{ height: 40, fontSize: 14 }}
        />
      ) : (
        <Input
          {...sharedInputProps}
          placeholder={guardMode === 'contact'
            ? t('tokens.contact_code_placeholder', '请输入 6 位验证码')
            : t('tokens.totp_code_placeholder', '请输入 6 位动态验证码')}
          maxLength={16}
          style={{ height: 42, fontSize: 18, letterSpacing: 4, textAlign: 'center', fontWeight: 600 }}
        />
      )}
      {guardMode === 'contact' && (
        <div style={{ marginTop: 8 }}>
          <Button type="link" size="small" style={{ padding: 0, height: 'auto' }} loading={sendingCode} onClick={() => void deliverContactCode()}>
            {t('tokens.resend_secret_code', '重新发送验证码')}
          </Button>
        </div>
      )}
      {guardError && <div style={{ marginTop: 8, color: '#ff4d4f', fontSize: 12.5, lineHeight: 1.5 }}>{guardError}</div>}
      <div style={{ marginTop: 10, fontSize: 12, opacity: 0.68, lineHeight: 1.5 }}>{sudoWindowHint}</div>
      {guardMode === 'password' && isAdmin && (
        <div style={{ marginTop: 8, fontSize: 12 }}>
          <span style={{ opacity: 0.72 }}>{t('tokens.recommend_bind_totp_prefix', '绑定 2FA 动态口令后体验更便捷、安全系数更高：')}</span>
          <Button type="link" size="small" style={{ padding: '0 4px', height: 'auto', fontSize: 12 }} onClick={() => { closeGuard(); openTotpSetup(); }}>
            {t('tokens.bind_2fa_now', '立即绑定 2FA')}
          </Button>
        </div>
      )}
    </Modal>
  );

  return { runWithPlainKey, runWithTotpRetry, requestSettingSecret, fetchingPlain, totpModal };
}
