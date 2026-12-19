/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useState } from 'react';
import {
  Alert, App, Avatar, Button, Form, Input, InputNumber, Modal, QRCode, Space, Tag, Typography,
} from 'antd';
import {
  CheckOutlined, ClockCircleOutlined, CopyOutlined, DownloadOutlined,
  KeyOutlined, LockOutlined, SafetyCertificateOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import dayjs from 'dayjs';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import useAdminSecurityModalStore from '../../store/adminSecurityModal';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import { solidAccent } from '../../theme/tokens';
import { copyToClipboard } from '../../utils/clipboard';
import { apiErrMsg, SKIP_ERR } from '../../utils/apiErr';
import request, { adminRequest } from '../../utils/request';
import { buildSensitiveGuardHeaders } from '../../utils/tokenSecret';
import { usePlainTokenAction } from '../usePlainTokenAction';
import type { User } from '../../types';

const { Text } = Typography;
type TotpPanelMode = 'setup' | 'backup_codes' | 'pause' | 'disable' | 'regenerate' | null;
type CopiedKey = 'secret' | 'backup' | 'sudo' | null;
const SUDO_PRESETS = [0, 5, 15, 30, 60, 180] as const;
const INLINE_ERR_STYLE: React.CSSProperties = { marginTop: 8, color: '#ff4d4f', fontSize: 12.5, lineHeight: 1.5 };

/**
 * 管理端专属「账号与 2FA 安全」弹窗：
 * 与用户端 UserSettingsModal 彻底物理隔离，仅承载管理员登录密码、个人 2FA (TOTP) 与免重复验证时长配置。
 */
const AdminSecurityModal: React.FC = () => {
  const { t } = useTranslation();
  const { message } = App.useApp();
  const { user, setUser, logout } = useAuthStore();
  const { settings, updateStoreSettings } = useSettingsStore();
  const isLight = useThemeStore((s) => s.themeMode) === 'light';

  const { open, pendingAction, closeAdminSecurityModal, consumeAction } = useAdminSecurityModalStore();
  const { runWithTotpRetry, totpModal } = usePlainTokenAction({
    onBeforeNavigateSetup: () => closeAdminSecurityModal(),
  });

  const [passwordForm] = Form.useForm();
  const [passwordOpen, setPasswordOpen] = useState(false);
  const [passwordSaving, setPasswordSaving] = useState(false);
  const [passwordError, setPasswordError] = useState<string | null>(null);

  const [totpMode, setTotpMode] = useState<TotpPanelMode>(null);
  const [totpSetupData, setTotpSetupData] = useState<{ secret: string; otpauth_url: string } | null>(null);
  const [totpCodeInput, setTotpCodeInput] = useState('');
  const [totpBackupCodes, setTotpBackupCodes] = useState<string[]>([]);
  const [totpLoading, setTotpLoading] = useState(false);
  const [totpError, setTotpError] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<CopiedKey>(null);

  const [sudoMinutesDraft, setSudoMinutesDraft] = useState<number | null>(null);
  const [savingSudo, setSavingSudo] = useState(false);

  const isAdmin = user?.role === 'admin';
  const adminPath = (settings?.site?.admin_path || '').trim();
  const canEditBasicSettings = isAdmin && canEditAdminMenu(user, 'settings.basic');
  const currentSudoMinutes = settings?.login?.totp_sudo_minutes ?? 15;
  const effectiveSudoDraft = sudoMinutesDraft ?? currentSudoMinutes;
  const totpState = user?.totp_enabled ?? 0;

  const markStatus = (key: CopiedKey) => {
    setCopiedKey(key);
    window.setTimeout(() => setCopiedKey((prev) => (prev === key ? null : prev)), 2000);
  };

  const refreshProfile = useCallback(async () => {
    try {
      const latest = (await request.get('/user/profile')) as unknown as User | null;
      if (latest?.id) setUser(latest, Boolean(sessionStorage.getItem('token')));
    } catch { /* ignore */ }
  }, [setUser]);

  const runTotpTask = useCallback(async (task: () => Promise<void>, fallbackMsg: string) => {
    setTotpError(null);
    setTotpLoading(true);
    try {
      await task();
    } catch (err) {
      setTotpError(apiErrMsg(err, fallbackMsg));
    } finally {
      setTotpLoading(false);
    }
  }, []);

  const startTotpSetup = useCallback(
    () => runTotpTask(async () => {
      const res = (await request.post('/user/totp/setup', {}, SKIP_ERR as Record<string, unknown>)) as unknown as {
        secret: string; otpauth_url: string;
      };
      setTotpSetupData(res);
      setTotpCodeInput('');
      setTotpMode('setup');
    }, t('common.failed', '加载验证器信息失败')),
    [runTotpTask, t],
  );

  useEffect(() => {
    if (!open || !isAdmin) return;
    setSudoMinutesDraft(null);
    if (pendingAction === 'password') {
      setPasswordOpen(true);
      consumeAction();
    } else if (pendingAction === 'setup_totp') {
      if ((user?.totp_enabled ?? 0) === 0) void startTotpSetup();
      consumeAction();
    }
  }, [open, isAdmin, pendingAction, user?.totp_enabled, consumeAction, startTotpSetup]);

  const resetPasswordSection = () => {
    setPasswordOpen(false);
    setPasswordError(null);
    passwordForm.resetFields();
  };

  const toggleTotpPanel = (mode: TotpPanelMode) => {
    setTotpCodeInput('');
    setTotpError(null);
    setTotpMode((prev) => (prev === mode ? null : mode));
  };

  const handleClose = () => {
    resetPasswordSection();
    setTotpMode(null);
    setTotpError(null);
    setTotpCodeInput('');
    setTotpBackupCodes([]);
    setCopiedKey(null);
    setSudoMinutesDraft(null);
    closeAdminSecurityModal();
  };

  if (!isAdmin) return null;

  const handlePasswordSubmit = async (values: { old_password?: string; password?: string; totp_code?: string }) => {
    setPasswordError(null);
    setPasswordSaving(true);
    try {
      await request.put(
        '/user/profile',
        {
          old_password: values.old_password,
          password: values.password,
          ...(values.totp_code?.trim() ? { totp_code: values.totp_code.trim() } : {}),
        },
        SKIP_ERR as Record<string, unknown>,
      );
      message.success(t('auth.reset_password_success', '密码修改成功，请重新登录'));
      const currentAdminEntry = adminPath;
      handleClose();
      logout();
      window.location.replace(currentAdminEntry ? `/${currentAdminEntry}` : '/');
    } catch (err) {
      setPasswordError(apiErrMsg(err, t('common.failed', '修改失败')));
    } finally {
      setPasswordSaving(false);
    }
  };

  const handleEnableTotp = async () => {
    const code = totpCodeInput.trim();
    if (!code) {
      setTotpError(t('profile.totp_code_required', '请输入身份验证器生成的 6 位验证码'));
      return;
    }
    await runTotpTask(async () => {
      const res = (await request.post('/user/totp/enable', { code }, SKIP_ERR as Record<string, unknown>)) as unknown as {
        backup_codes: string[];
      };
      setTotpBackupCodes(res.backup_codes || []);
      setTotpCodeInput('');
      setTotpMode('backup_codes');
      await refreshProfile();
    }, t('common.failed', '验证失败，请核对动态码'));
  };

  const handleTotpAction = async (mode: 'pause' | 'disable' | 'regenerate') => {
    const code = totpCodeInput.trim();
    if (!code) {
      setTotpError(t('profile.totp_verify_input_required', '请输入 6 位动态验证码或未使用的恢复代码'));
      return;
    }
    await runTotpTask(async () => {
      const cfg = SKIP_ERR as Record<string, unknown>;
      if (mode === 'regenerate') {
        const res = (await request.post('/user/totp/backup-codes/regenerate', { code }, cfg)) as unknown as {
          backup_codes: string[];
        };
        setTotpBackupCodes(res.backup_codes || []);
        setTotpMode('backup_codes');
      } else {
        const url = mode === 'pause' ? '/user/totp/status' : '/user/totp/disable';
        const body = mode === 'pause' ? { enabled: false, code } : { code };
        await request.post(url, body, cfg);
        setTotpMode(null);
        await refreshProfile();
      }
      setTotpCodeInput('');
    }, t('common.failed', '操作失败'));
  };

  const copyWithMark = (text: string, key: 'secret' | 'backup') => {
    void copyToClipboard(text).then((ok) => {
      if (ok) markStatus(key);
      else message.error(t('common.copy_failed', '复制失败'));
    });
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
    const url = URL.createObjectURL(new Blob([content], { type: 'text/plain;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `2fa-recovery-codes-admin-${user?.uid || 'uid'}.txt`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  const handleSaveSudoMinutes = async () => {
    const nextMins = Math.min(1440, Math.max(0, Math.round(Number(effectiveSudoDraft ?? 15))));
    setSavingSudo(true);
    try {
      await runWithTotpRetry(async (_code, cred) => {
        const updated = await (adminRequest.post(
          '/settings',
          { login: { totp_sudo_minutes: nextMins } },
          { headers: buildSensitiveGuardHeaders(cred), skipErrorHandler: true } as Record<string, unknown>,
        ) as Promise<any>);
        updateStoreSettings(updated);
        setSudoMinutesDraft(null);
        markStatus('sudo');
      });
    } finally {
      setSavingSudo(false);
    }
  };

  const cardStyle: React.CSSProperties = {
    borderRadius: 10,
    padding: '14px 16px',
    border: isLight ? '1px solid #e5e7eb' : '1px solid rgba(255,255,255,0.1)',
    background: isLight ? '#fafafa' : 'rgba(255,255,255,0.03)',
  };
  const subPanelStyle: React.CSSProperties = {
    marginTop: 12,
    paddingTop: 12,
    borderTop: isLight ? '1px solid #e5e7eb' : '1px solid rgba(255,255,255,0.08)',
  };
  const avatarAccent = solidAccent(isLight ? 'light' : 'dark');
  const totpInputProps = {
    value: totpCodeInput,
    status: totpError ? ('error' as const) : undefined,
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => {
      setTotpCodeInput(e.target.value);
      if (totpError) setTotpError(null);
    },
  };

  return (
    <>
      <Modal
        open={open}
        onCancel={handleClose}
        footer={null}
        width={620}
        centered
        destroyOnHidden
        title={
          <Space size={8}>
            <SafetyCertificateOutlined style={{ color: '#1677ff' }} />
            <span>{t('admin_security.modal_title', '管理员账号与 2FA 安全')}</span>
          </Space>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14, marginTop: 8 }}>
          {/* 顶部管理员身份摘要 */}
          <div style={{ ...cardStyle, display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
            <Space size={12}>
              <Avatar size={40} style={{ backgroundColor: avatarAccent.background, color: avatarAccent.color, fontWeight: 700 }}>
                {(user?.username || 'A').charAt(0).toUpperCase()}
              </Avatar>
              <div>
                <div style={{ fontWeight: 600, fontSize: 15, lineHeight: 1.3 }}>{user?.username || 'admin'}</div>
                <Text type="secondary" style={{ fontSize: 12 }}>UID: {user?.uid || '-'}</Text>
              </div>
            </Space>
            <Tag color={totpState === 1 ? 'success' : totpState === 2 ? 'default' : 'warning'} style={{ margin: 0 }}>
              {totpState === 1
                ? t('profile.totp_status_enabled', '2FA 已启用')
                : totpState === 2 ? t('profile.totp_status_paused', '2FA 已停用') : t('profile.totp_unbound_short', '未绑 2FA')}
            </Tag>
          </div>

          {/* 1. 登录密码 */}
          <div style={cardStyle}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
              <div>
                <div style={{ fontWeight: 500, fontSize: 14, display: 'flex', alignItems: 'center', gap: 6 }}>
                  <LockOutlined />
                  <span>{t('profile.login_password', '登录密码')}</span>
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('admin_security.password_desc', '修改当前管理员登录密码后需使用新密码重新登录管理后台')}
                </Text>
              </div>
              <Button size="small" onClick={() => (passwordOpen ? resetPasswordSection() : (setPasswordError(null), setPasswordOpen(true)))}>
                {passwordOpen ? t('common.cancel', '取消') : t('profile.change_password', '修改密码')}
              </Button>
            </div>
            {passwordOpen && (
              <div style={subPanelStyle}>
                <Form form={passwordForm} layout="vertical" onValuesChange={() => passwordError && setPasswordError(null)} onFinish={(v) => void handlePasswordSubmit(v)}>
                  <Form.Item name="old_password" label={t('profile.old_password', '原密码')} rules={[{ required: true, message: t('profile.old_password_required', '请输入原密码') }]} style={{ marginBottom: 12 }}>
                    <Input.Password autoComplete="current-password" placeholder={t('profile.old_password', '原密码')} />
                  </Form.Item>
                  <Form.Item
                    name="password"
                    label={t('profile.new_password', '新密码')}
                    rules={[{ required: true, message: t('profile.new_password_required', '请输入新密码') }, { min: 6, message: t('profile.password_min_length', '密码长度至少为 6 位') }]}
                    style={{ marginBottom: 12 }}
                  >
                    <Input.Password autoComplete="new-password" placeholder={t('profile.password_min_6', '至少 6 位字符')} />
                  </Form.Item>
                  <Form.Item
                    name="confirm_password"
                    label={t('profile.confirm_password', '确认新密码')}
                    dependencies={['password']}
                    rules={[
                      { required: true, message: t('profile.confirm_password_required', '请再次输入新密码') },
                      ({ getFieldValue }) => ({
                        validator: (_, val) => (!val || getFieldValue('password') === val ? Promise.resolve() : Promise.reject(new Error(t('profile.password_mismatch', '两次输入的新密码不一致')))),
                      }),
                    ]}
                    style={{ marginBottom: totpState === 1 ? 12 : 14 }}
                  >
                    <Input.Password autoComplete="new-password" placeholder={t('profile.confirm_password', '确认新密码')} />
                  </Form.Item>
                  {totpState === 1 && (
                    <Form.Item name="totp_code" label={t('profile.totp_code_optional_sudo', '两步验证动态码（免验期内可留空）')} style={{ marginBottom: 14 }}>
                      <Input maxLength={16} placeholder={t('profile.totp_sudo_or_code_ph', '免验期内直接留空，超时请填 6 位动态码或备用恢复代码')} />
                    </Form.Item>
                  )}
                  {passwordError && <div style={{ ...INLINE_ERR_STYLE, marginTop: 0, marginBottom: 12 }}>{passwordError}</div>}
                  <Space>
                    <Button type="primary" htmlType="submit" loading={passwordSaving}>{t('profile.confirm_change_password', '确认修改密码')}</Button>
                    <Button onClick={resetPasswordSection}>{t('common.cancel', '取消')}</Button>
                  </Space>
                </Form>
              </div>
            )}
          </div>

          {/* 2. 两步验证 (2FA / TOTP) */}
          <div style={cardStyle}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
              <div>
                <div style={{ fontWeight: 500, fontSize: 14, display: 'flex', alignItems: 'center', gap: 6 }}>
                  <KeyOutlined />
                  <span>{t('profile.totp_title', '两步验证 (2FA / TOTP)')}</span>
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {totpState === 1
                    ? t('admin_security.totp_enabled_desc', '登录管理后台与超时查看/操作敏感密钥时校验动态口令')
                    : totpState === 2
                      ? t('profile.totp_paused_desc', '已保留验证器密钥，启用后立即恢复登录验证')
                      : t('admin_security.totp_unbound_desc', '绑定 Google Authenticator、Ente Auth、1Password 等验证器提升后台安全')}
                </Text>
              </div>
              <Space size={6} wrap>
                {totpState === 0 && (
                  <Button
                    size="small"
                    type="primary"
                    loading={totpLoading && totpMode === null}
                    onClick={() => (totpMode === 'setup' ? toggleTotpPanel(null) : void startTotpSetup())}
                  >
                    {totpMode === 'setup' ? t('common.cancel', '取消') : t('profile.totp_bind_btn', '绑定 2FA')}
                  </Button>
                )}
                {totpState === 1 && (
                  <>
                    <Button size="small" onClick={() => toggleTotpPanel('regenerate')}>{t('profile.totp_regen_codes', '重置恢复码')}</Button>
                    <Button size="small" onClick={() => toggleTotpPanel('pause')}>{t('profile.totp_pause_btn', '停用')}</Button>
                  </>
                )}
                {totpState === 2 && (
                  <Button
                    size="small"
                    type="primary"
                    loading={totpLoading}
                    onClick={() => void runTotpTask(async () => {
                      await request.post('/user/totp/status', { enabled: true }, SKIP_ERR as Record<string, unknown>);
                      setTotpMode(null);
                      await refreshProfile();
                    }, t('common.failed', '恢复失败'))}
                  >
                    {t('profile.totp_resume_btn', '恢复启用')}
                  </Button>
                )}
                {(totpState === 1 || totpState === 2) && (
                  <Button size="small" danger onClick={() => toggleTotpPanel('disable')}>{t('profile.totp_unbind_btn', '解绑')}</Button>
                )}
              </Space>
            </div>

            {totpMode === 'setup' && totpSetupData && (
              <div style={subPanelStyle}>
                <div style={{ display: 'flex', gap: 16, flexWrap: 'wrap', alignItems: 'flex-start' }}>
                  <div style={{ background: '#fff', padding: 8, borderRadius: 8, border: '1px solid #e4e4e7', lineHeight: 0 }}>
                    <QRCode type="canvas" value={totpSetupData.otpauth_url} size={144} color="#000000" bgColor="#ffffff" bordered={false} />
                  </div>
                  <div style={{ flex: 1, minWidth: 220, display: 'flex', flexDirection: 'column', gap: 10 }}>
                    <Text type="secondary" style={{ fontSize: 12 }}>{t('profile.totp_scan_tip', '使用身份验证器 App 扫描左侧二维码，或手动复制密钥添加：')}</Text>
                    <Space.Compact style={{ width: '100%' }}>
                      <Input readOnly value={totpSetupData.secret} style={{ fontFamily: 'monospace', fontSize: 12 }} />
                      <Button
                        icon={copiedKey === 'secret' ? <CheckOutlined style={{ color: '#10b981' }} /> : <CopyOutlined />}
                        onClick={() => copyWithMark(totpSetupData.secret, 'secret')}
                      />
                    </Space.Compact>
                    <Space>
                      <Input
                        {...totpInputProps}
                        placeholder={t('profile.totp_enter_6_digits', '输入 6 位动态验证码')}
                        maxLength={12}
                        onPressEnter={() => void handleEnableTotp()}
                        style={{ width: 180 }}
                      />
                      <Button type="primary" loading={totpLoading} onClick={() => void handleEnableTotp()}>
                        {t('profile.totp_verify_enable', '验证并开启')}
                      </Button>
                    </Space>
                  </div>
                </div>
              </div>
            )}

            {totpMode === 'backup_codes' && totpBackupCodes.length > 0 && (
              <div style={subPanelStyle}>
                <Alert type="warning" showIcon title={t('profile.totp_save_backup_codes', '请立即保存一次性备用恢复代码（仅展示一次）')} style={{ marginBottom: 10 }} />
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 8, marginBottom: 10 }}>
                  {totpBackupCodes.map((code) => (
                    <Text key={code} code style={{ textAlign: 'center', padding: '4px 8px', fontSize: 13 }}>{code}</Text>
                  ))}
                </div>
                <Space wrap>
                  <Button
                    size="small"
                    icon={copiedKey === 'backup' ? <CheckOutlined style={{ color: '#10b981' }} /> : <CopyOutlined />}
                    onClick={() => copyWithMark(totpBackupCodes.join('\n'), 'backup')}
                  >
                    {copiedKey === 'backup' ? t('common.copied', '已复制') : t('profile.totp_copy_all', '复制全部')}
                  </Button>
                  <Button size="small" icon={<DownloadOutlined />} onClick={handleDownloadBackupCodes}>{t('profile.totp_download_txt', '下载 .txt')}</Button>
                  <Button size="small" type="primary" onClick={() => setTotpMode(null)}>{t('common.done', '我已保存')}</Button>
                </Space>
              </div>
            )}

            {(totpMode === 'pause' || totpMode === 'disable' || totpMode === 'regenerate') && (
              <div style={subPanelStyle}>
                <div style={{ marginBottom: 8, fontSize: 12.5 }}>
                  {totpMode === 'pause'
                    ? t('profile.totp_pause_verify_tip', '输入当前 6 位动态码或备用恢复代码以停用两步验证（保留密钥）：')
                    : totpMode === 'disable'
                      ? t('profile.totp_disable_verify_tip', '解绑将清除验证器密钥与恢复码，请输入 6 位动态码确认：')
                      : t('profile.totp_regen_verify_tip', '重新生成将作废旧恢复码，请输入 6 位动态码确认：')}
                </div>
                <Space wrap>
                  <Input
                    {...totpInputProps}
                    placeholder={t('tokens.enter_totp_code', '6 位动态验证码或备用恢复代码')}
                    maxLength={16}
                    onPressEnter={() => void handleTotpAction(totpMode)}
                    style={{ width: 230 }}
                  />
                  <Button type="primary" danger={totpMode === 'disable'} loading={totpLoading} onClick={() => void handleTotpAction(totpMode)}>
                    {t('common.confirm', '确认')}
                  </Button>
                  <Button onClick={() => toggleTotpPanel(null)}>{t('common.cancel', '取消')}</Button>
                </Space>
              </div>
            )}
            {totpError && <div style={INLINE_ERR_STYLE}>{totpError}</div>}
          </div>

          {/* 3. 验证后免重复验证时长 */}
          <div style={cardStyle}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
              <div>
                <div style={{ fontWeight: 500, fontSize: 14, display: 'flex', alignItems: 'center', gap: 6 }}>
                  <ClockCircleOutlined />
                  <span>{t('profile.totp_sudo_minutes_title', '验证后免重复验证时长')}</span>
                  <Tag style={{ margin: 0 }}>{currentSudoMinutes > 0 ? `${currentSudoMinutes} 分钟` : '每次必验'}</Tag>
                </div>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {canEditBasicSettings
                    ? t('profile.totp_sudo_minutes_desc', '管理员通过 2FA 或登录密码校验后，该时长内查看密钥、充值及关键设置免重复验证（0 表示每次必验，默认 15 分钟）。')
                    : t('profile.totp_sudo_minutes_readonly', '当前高危操作与取密免重复验证窗口时长（由具备基础设置权限的管理员配置）。')}
                </Text>
              </div>
              {canEditBasicSettings && (
                <Space size={6} wrap>
                  <InputNumber
                    size="small"
                    min={0}
                    max={1440}
                    precision={0}
                    value={effectiveSudoDraft}
                    onChange={(v) => setSudoMinutesDraft(v === null ? 0 : Number(v))}
                    style={{ width: 82 }}
                  />
                  <Text type="secondary" style={{ fontSize: 12 }}>{t('common.minutes', '分钟')}</Text>
                  <Button
                    size="small"
                    type={copiedKey === 'sudo' ? 'default' : 'primary'}
                    loading={savingSudo}
                    disabled={effectiveSudoDraft === currentSudoMinutes && copiedKey !== 'sudo'}
                    onClick={() => void handleSaveSudoMinutes()}
                  >
                    {copiedKey === 'sudo' ? <><CheckOutlined style={{ color: '#10b981' }} /> {t('common.saved', '已保存')}</> : t('common.save', '保存')}
                  </Button>
                </Space>
              )}
            </div>
            {canEditBasicSettings && (
              <Space size={6} wrap style={{ marginTop: 10 }}>
                {SUDO_PRESETS.map((m) => (
                  <Button key={m} size="small" type={effectiveSudoDraft === m ? 'primary' : 'default'} onClick={() => setSudoMinutesDraft(m)}>
                    {m === 0 ? '0 (每次)' : m === 15 ? '15m (默认)' : `${m}m`}
                  </Button>
                ))}
              </Space>
            )}
          </div>
        </div>
      </Modal>
      {totpModal}
    </>
  );
};

export default AdminSecurityModal;
