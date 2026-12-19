/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import { Form, Input, Button, Typography, Space, message, ConfigProvider, Card } from 'antd';
import { SafetyCertificateOutlined, UnlockOutlined, SecurityScanOutlined, CopyOutlined, CheckOutlined } from '@ant-design/icons';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { AxiosError } from 'axios';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import type { User } from '../../types';
import {
  consumeAdminPathChangedNotice,
  getAdminApiBase,
  setAdminApiBase,
  setCachedAdminPath,
} from '../../utils/adminApiBase';
import { clearAwaitingFreshSetup, fetchAdminInitStatus, isAwaitingFreshSetup } from '../../utils/freshSetup';
import { copyToClipboard } from '../../utils/clipboard';
import { adminRequest } from '../../utils/request';

const { Title, Text } = Typography;

interface LoginResponse {
  token?: string;
  user?: User;
  admin_path?: string;
  require_totp?: boolean;
  totp_ticket?: string;
  uid?: string;
  username?: string;
}

const AdminLogin: React.FC = () => {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [glitch, setGlitch] = useState(false);
  const [isInitialized, setIsInitialized] = useState<boolean | null>(null);
  const [initAdminPath, setInitAdminPath] = useState<string>('');
  const [copiedInitUrl, setCopiedInitUrl] = useState(false);
  const [changedAdminPathNotice] = useState<string>(() => consumeAdminPathChangedNotice());
  const [copiedChangedUrl, setCopiedChangedUrl] = useState(false);
  const [waitingRestart, setWaitingRestart] = useState(isAwaitingFreshSetup());
  const [totpChallenge, setTotpChallenge] = useState<{ ticket: string; uid: string; username: string } | null>(null);

  const navigate = useNavigate();
  const { token, user, setToken, setUser } = useAuthStore();
  const settings = useSettingsStore((s) => s.settings);
  const verifiedAdminPath =
    settings && !settings.merchant_domain ? (settings.site?.admin_path || '').trim() : '';

  // 检查系统是否有管理员；清空库后服务重启期间持续探测，直到返回明确状态
  useEffect(() => {
    let cancelled = false;
    const checkInitStatus = async () => {
      while (!cancelled) {
        try {
          const status = await fetchAdminInitStatus();
          if (cancelled) return;
          clearAwaitingFreshSetup();
          setWaitingRestart(false);
          setIsInitialized(status.initialized);
          if (!status.initialized && status.adminPath) {
            setInitAdminPath(status.adminPath);
          }
          return;
        } catch {
          if (cancelled) return;
          setWaitingRestart(true);
          await new Promise((resolve) => window.setTimeout(resolve, 1000));
        }
      }
    };
    void checkInitStatus();
    return () => {
      cancelled = true;
    };
  }, []);

  // 如果管理员已登录，且系统已初始化、服务端已验活当前安全地址，直接跳转到控制台页面
  useEffect(() => {
    if (isInitialized && token && user?.role === 'admin' && verifiedAdminPath) {
      navigate(`/${verifiedAdminPath}/dashboard`, { replace: true });
    }
  }, [isInitialized, token, user, verifiedAdminPath, navigate]);

  useEffect(() => {
    let resetTimer: number | null = null;
    const interval = window.setInterval(() => {
      setGlitch(true);
      resetTimer = window.setTimeout(() => setGlitch(false), 200);
    }, 3000);
    return () => {
      window.clearInterval(interval);
      if (resetTimer !== null) window.clearTimeout(resetTimer);
    };
  }, []);

  // 正常管理员登录：始终以当前地址栏首段或服务端验活入口为准，绝不回落旧缓存或默认 admin1688
  const resolveAdminEntry = () =>
    window.location.pathname.replace(/^\/+/, '').split('/')[0] || verifiedAdminPath;

  const persistVerifiedAdminSession = (entry: string) => {
    const cleanEntry = entry.trim().replace(/^\/+|\/+$/g, '');
    if (cleanEntry) setCachedAdminPath(cleanEntry, true);
    const activeApiBase = getAdminApiBase();
    if (activeApiBase) setAdminApiBase(activeApiBase, true);
  };

  const onLoginFinish = async (values: unknown) => {
    setLoading(true);
    try {
      const entry = resolveAdminEntry();
      const data = await (adminRequest.post<LoginResponse>('/auth/login', values, {
        headers: { 'X-Admin-Entry': entry },
        skipErrorHandler: true,
      } as Record<string, unknown>) as unknown as Promise<LoginResponse>);
      if (data.require_totp && data.totp_ticket) {
        setTotpChallenge({
          ticket: data.totp_ticket,
          uid: data.uid || '',
          username: data.username || '',
        });
        return;
      }
      const { token, user } = data;
      if (!token || !user || user.role !== 'admin') {
        message.error('ACCESS DENIED: INSUFFICIENT PRIVILEGES');
        return;
      }

      setToken(token);
      setUser(user);
      const adminPath = verifiedAdminPath || entry;
      persistVerifiedAdminSession(adminPath);
      message.success(t('auth.admin_success') || 'AUTHENTICATION SUCCESSFUL. WELCOME, OPERATOR.');
      navigate(`/${adminPath}/dashboard`);
    } catch (error) {
      console.error(error);
      const axiosError = error as AxiosError<{ error: { message: string } }>;
      message.error(
        axiosError?.message === 'Admin API base unavailable' || axiosError?.response?.status === 404
          ? t('auth.admin_entry_unavailable', '后台入口已失效，请核对最新安全地址')
          : axiosError.response?.data?.error?.message || 'CRITICAL FAILURE: AUTH_TIMEOUT',
      );
    } finally {
      setLoading(false);
    }
  };

  // 管理员两步验证 (2FA / TOTP)
  const onTotpFinish = async (values: { code: string }) => {
    if (!totpChallenge) return;
    setLoading(true);
    try {
      const entry = resolveAdminEntry();
      const data = await (adminRequest.post<LoginResponse>(
        '/auth/login/totp',
        {
          totp_ticket: totpChallenge.ticket,
          code: (values.code || '').trim(),
        },
        {
          headers: { 'X-Admin-Entry': entry },
          skipErrorHandler: true,
        } as Record<string, unknown>,
      ) as unknown as Promise<LoginResponse>);
      const { token, user } = data;
      if (!token || !user || user.role !== 'admin') {
        message.error('ACCESS DENIED: INSUFFICIENT PRIVILEGES');
        return;
      }
      setTotpChallenge(null);
      setToken(token);
      setUser(user);
      const adminPath = verifiedAdminPath || entry;
      persistVerifiedAdminSession(adminPath);
      message.success(t('auth.admin_success') || 'AUTHENTICATION SUCCESSFUL. WELCOME, OPERATOR.');
      navigate(`/${adminPath}/dashboard`);
    } catch (error) {
      console.error(error);
      const axiosError = error as AxiosError<{ error: { message: string } }>;
      message.error(
        axiosError?.message === 'Admin API base unavailable' || axiosError?.response?.status === 404
          ? t('auth.admin_entry_unavailable', '后台入口已失效，请核对最新安全地址')
          : axiosError.response?.data?.error?.message || 'CRITICAL FAILURE: 2FA_VERIFICATION_FAILED',
      );
    } finally {
      setLoading(false);
    }
  };

  // 首次初始化创建超级管理员
  const onInitFinish = async (values: {
    username: string;
    password: string;
    confirmPassword: string;
  }) => {
    if (values.password !== values.confirmPassword) {
      message.error(t('admin_login.password_mismatch', '两次输入的密码不一致'));
      return;
    }
    setLoading(true);
    try {
      const data = await (adminRequest.post<LoginResponse>(
        '/auth/init',
        {
          username: values.username,
          password: values.password,
          timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        },
        { skipErrorHandler: true } as Record<string, unknown>,
      ) as unknown as Promise<LoginResponse>);
      const { token, user } = data;
      if (!token || !user) return;
      setToken(token);
      setUser(user);
      setIsInitialized(true);
      const adminPath = data.admin_path || initAdminPath || resolveAdminEntry();
      persistVerifiedAdminSession(adminPath);
      message.success({
        content: t(
          'admin_login.init_success_with_path',
          '超级管理员初始化成功！专属后台入口为 /{{adminPath}}，请妥善收藏保存。',
          { adminPath },
        ),
        duration: 8,
      });
      // 整页跳转，让 AdminSetupGate 重新探测 initialized 状态
      window.location.assign(`/${adminPath}/dashboard`);
    } catch (error) {
      console.error(error);
      const axiosError = error as AxiosError<{ error: { message: string } }>;
      if (axiosError.response?.status === 403) {
        setIsInitialized(true);
      }
      message.error(axiosError.response?.data?.error?.message || t('admin_login.init_failed', '初始化失败，请稍后重试'));
    } finally {
      setLoading(false);
    }
  };

  if (isInitialized === null) {
    return (
      <div
        style={{
          minHeight: '100dvh',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          padding: 'max(24px, env(safe-area-inset-top)) max(16px, env(safe-area-inset-right)) max(24px, env(safe-area-inset-bottom)) max(16px, env(safe-area-inset-left))',
          boxSizing: 'border-box',
          backgroundColor: '#000',
          color: '#00ff41',
          fontFamily: 'monospace',
          textAlign: 'center',
        }}
      >
        <div style={{ wordBreak: 'break-word' }}>CHECKING_SYSTEM_STATUS...</div>
        {waitingRestart && (
          <div style={{ marginTop: 12, fontSize: 12, opacity: 0.7, textAlign: 'center', lineHeight: 1.7 }}>
            <div>{t('admin_login.restarting_setup', '服务正在重启，随后将进入全新安装')}</div>
            <div>Restarting service, then entering fresh setup</div>
          </div>
        )}
      </div>
    );
  }

  return (
    <ConfigProvider
      theme={{
        token: {
          colorPrimary: '#00ff41',
          colorBgContainer: '#0a0a0a',
          colorText: '#00ff41',
          colorTextPlaceholder: 'rgba(0, 255, 65, 0.42)',
          colorBorder: '#00ff41',
          fontFamily: 'monospace',
        },
      }}
    >
      <div className="admin-login-page">
        {/* Background Scanlines */}
        <div
          style={{
            position: 'fixed',
            inset: 0,
            background: 'linear-gradient(rgba(18, 16, 16, 0) 50%, rgba(0, 0, 0, 0.25) 50%), linear-gradient(90deg, rgba(255, 0, 0, 0.06), rgba(0, 255, 0, 0.02), rgba(0, 0, 255, 0.06))',
            backgroundSize: '100% 2px, 3px 100%',
            pointerEvents: 'none',
            zIndex: 1,
          }}
        />

        <div
          style={{
            position: 'fixed',
            inset: 0,
            opacity: 0.05,
            pointerEvents: 'none',
            backgroundColor: '#111',
            backgroundImage:
              'linear-gradient(27deg, #2c2c2c 5px, transparent 5px), linear-gradient(207deg, #2c2c2c 5px, transparent 5px), linear-gradient(27deg, #3a3a3a 5px, transparent 5px), linear-gradient(207deg, #3a3a3a 5px, transparent 5px), linear-gradient(90deg, #1f1f1f 10px, transparent 10px), linear-gradient(#242424 25%, #181818 25%, #181818 50%, transparent 50%, transparent 75%, #2e2e2e 75%, #2e2e2e)',
            backgroundPosition: '0 5px, 10px 0, 0 10px, 10px 5px, 0 0, 0 0',
            backgroundSize: '20px 20px',
            zIndex: 0,
          }}
        />

        <div className="admin-login-container">
          <Title level={1} className="tke-api-title" style={{ color: '#00ff41', fontWeight: 'bold' }}>
            TkeApi
          </Title>
          <Card
            className={`admin-login-card${glitch ? ' is-glitch' : ''}`}
            style={{
              width: '100%',
              borderRadius: 0,
              backgroundColor: 'rgba(10, 10, 10, 0.9)',
              border: '2px solid #00ff41',
              boxShadow: glitch ? '0 0 30px #00ff41, 5px 0 10px rgba(255,0,0,0.5), -5px 0 10px rgba(0,0,255,0.5)' : '0 0 20px #00ff41',
              zIndex: 2,
              transition: 'all 0.1s ease-in-out',
            }}
          >
            <div className="admin-login-header">
              <Space orientation="vertical" align="center" size={6} style={{ width: '100%' }}>
                <div style={{ position: 'relative', display: 'inline-flex', overflow: 'hidden' }}>
                  <SafetyCertificateOutlined className="admin-login-shield" />
                  <div
                    style={{
                      position: 'absolute',
                      top: 0,
                      left: 0,
                      width: '100%',
                      height: '100%',
                      background: 'linear-gradient(transparent, #00ff41, transparent)',
                      animation: 'scanner 2s linear infinite',
                      opacity: 0.3,
                    }}
                  />
                </div>
                <Title
                  level={3}
                  className="admin-login-heading"
                  style={{
                    margin: 0,
                    color: '#00ff41',
                    fontSize: isInitialized ? 'clamp(16px, 4.8vw, 20px)' : 'clamp(14.5px, 4.2vw, 17px)',
                    letterSpacing: isInitialized ? '2px' : '1px',
                    textShadow: '0 0 10px #00ff41',
                    maxWidth: '100%',
                    wordBreak: 'break-word',
                  }}
                >
                  {isInitialized ? 'ADMIN_SYS_ACCESS' : 'INITIALIZE_SUPER_ADMIN'}
                </Title>
                <Text
                  style={{
                    color: '#00ff41',
                    fontSize: '11px',
                    opacity: 0.85,
                    display: 'block',
                    lineHeight: 1.5,
                    wordBreak: 'break-word',
                  }}
                >
                  {isInitialized
                    ? `V.0.7.5.5 // SECURE_ESTABLISHMENT // ${new Date().toISOString().slice(0, 10)}`
                    : t('admin_login.no_admin_detected', '[检测到系统未设置管理员，请创建首个超级管理员]')}
                </Text>
              </Space>
            </div>

            {totpChallenge ? (
              <Form
                key="admin_totp"
                name="admin_totp"
                size="large"
                onFinish={onTotpFinish}
                autoComplete="off"
                layout="vertical"
              >
                <div
                  style={{
                    marginBottom: 16,
                    padding: '8px 12px',
                    border: '1px dashed #00ff41',
                    fontSize: 12,
                    color: '#00ff41',
                    lineHeight: 1.5,
                    wordBreak: 'break-word',
                  }}
                >
                  OPERATOR: {totpChallenge.username} (UID: {totpChallenge.uid}) // 2FA_REQUIRED
                </div>
                <Form.Item
                  name="code"
                  rules={[{ required: true, message: '2FA_CODE_REQUIRED' }]}
                >
                  <Input
                    prefix={<UnlockOutlined style={{ color: '#00ff41' }} />}
                    placeholder="6-DIGIT_TOTP_OR_RECOVERY_CODE"
                    maxLength={16}
                    autoComplete="one-time-code"
                    autoCapitalize="none"
                    autoCorrect="off"
                    spellCheck={false}
                    enterKeyHint="go"
                    style={{ borderRadius: 0, border: '1px solid #00ff41', color: '#00ff41', letterSpacing: 2 }}
                  />
                </Form.Item>
                <Form.Item style={{ marginTop: 20, marginBottom: 12 }}>
                  <Button
                    type="primary"
                    htmlType="submit"
                    block
                    loading={loading}
                    className="admin-login-submit-btn"
                  >
                    VERIFY_2FA_TOKEN
                  </Button>
                </Form.Item>
                <Button
                  type="link"
                  block
                  onClick={() => setTotpChallenge(null)}
                  style={{ color: '#00ff41', opacity: 0.75, fontSize: 12 }}
                >
                  [ ABORT_AND_RETURN ]
                </Button>
              </Form>
            ) : (
              <Form
                key={String(isInitialized)}
                name={isInitialized ? 'admin_auth' : 'admin_init'}
                size="large"
                onFinish={isInitialized ? onLoginFinish : onInitFinish}
                autoComplete="off"
                layout="vertical"
              >
                {isInitialized && changedAdminPathNotice && changedAdminPathNotice === resolveAdminEntry() && (() => {
                  const fullNewUrl = `${window.location.origin}/${changedAdminPathNotice}`;
                  return (
                    <div
                      style={{
                        marginBottom: 16,
                        padding: '10px 12px',
                        border: '1px dashed rgba(0, 255, 65, 0.75)',
                        backgroundColor: 'rgba(0, 255, 65, 0.06)',
                        color: '#00ff41',
                        fontSize: 12,
                        lineHeight: 1.6,
                      }}
                    >
                      <div style={{ fontWeight: 'bold', marginBottom: 4 }}>
                        {t('admin_login.path_changed_title', '管理后台安全地址已更新，请使用新地址重新登录')}
                      </div>
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          padding: '6px 8px',
                          marginBottom: 6,
                          backgroundColor: 'rgba(0, 0, 0, 0.65)',
                          border: '1px solid rgba(0, 255, 65, 0.45)',
                          wordBreak: 'break-all',
                          userSelect: 'all',
                        }}
                      >
                        <span style={{ fontWeight: 600 }}>{fullNewUrl}</span>
                        <Button
                          size="small"
                          type="text"
                          icon={copiedChangedUrl ? <CheckOutlined /> : <CopyOutlined />}
                          onClick={async () => {
                            const ok = await copyToClipboard(fullNewUrl);
                            if (ok) {
                              setCopiedChangedUrl(true);
                              message.success(t('admin_login.copy_admin_url_ok', '后台地址已复制，请妥善收藏保存'));
                              window.setTimeout(() => setCopiedChangedUrl(false), 2000);
                            }
                          }}
                          style={{
                            color: '#00ff41',
                            border: '1px solid rgba(0, 255, 65, 0.5)',
                            borderRadius: 0,
                            flexShrink: 0,
                            fontSize: 11,
                            height: 24,
                            padding: '0 8px',
                          }}
                        >
                          {copiedChangedUrl
                            ? t('common.copied', '已复制')
                            : t('admin_login.copy_admin_url', '复制地址')}
                        </Button>
                      </div>
                      <div style={{ fontSize: 11, opacity: 0.82 }}>
                        {t(
                          'admin_login.path_changed_desc',
                          '原安全地址与全部历史管理员会话均已立即失效，请及时收藏当前新地址并重新验证登录。',
                        )}
                      </div>
                    </div>
                  );
                })()}
                {!isInitialized && (() => {
                  const resolvedInitPath = initAdminPath || resolveAdminEntry();
                  const fullAdminUrl = `${window.location.origin}/${resolvedInitPath}`;
                  return (
                    <div
                      style={{
                        marginBottom: 16,
                        padding: '10px 12px',
                        border: '1px dashed rgba(0, 255, 65, 0.75)',
                        backgroundColor: 'rgba(0, 255, 65, 0.06)',
                        color: '#00ff41',
                        fontSize: 12,
                        lineHeight: 1.6,
                      }}
                    >
                      <div style={{ fontWeight: 'bold', marginBottom: 4 }}>
                        {t('admin_login.save_admin_url_title', '请务必保存好当前初始化后台地址')}
                      </div>
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          padding: '6px 8px',
                          marginBottom: 6,
                          backgroundColor: 'rgba(0, 0, 0, 0.65)',
                          border: '1px solid rgba(0, 255, 65, 0.45)',
                          wordBreak: 'break-all',
                          userSelect: 'all',
                        }}
                      >
                        <span style={{ fontWeight: 600 }}>{fullAdminUrl}</span>
                        <Button
                          size="small"
                          type="text"
                          icon={copiedInitUrl ? <CheckOutlined /> : <CopyOutlined />}
                          onClick={async () => {
                            const ok = await copyToClipboard(fullAdminUrl);
                            if (ok) {
                              setCopiedInitUrl(true);
                              message.success(t('admin_login.copy_admin_url_ok', '后台地址已复制，请妥善收藏保存'));
                              window.setTimeout(() => setCopiedInitUrl(false), 2000);
                            }
                          }}
                          style={{
                            color: '#00ff41',
                            border: '1px solid rgba(0, 255, 65, 0.5)',
                            borderRadius: 0,
                            flexShrink: 0,
                            fontSize: 11,
                            height: 24,
                            padding: '0 8px',
                          }}
                        >
                          {copiedInitUrl
                            ? t('common.copied', '已复制')
                            : t('admin_login.copy_admin_url', '复制地址')}
                        </Button>
                      </div>
                      <div style={{ fontSize: 11, opacity: 0.82 }}>
                        {t(
                          'admin_login.save_admin_url_desc',
                          '系统已为您自动生成 6 位随机专属管理后台路径，初始化完成后将通过该地址登录管理后台，请及时收藏或记录。',
                        )}
                      </div>
                    </div>
                  );
                })()}
                <Form.Item
                  name="username"
                  rules={[{ required: true, message: isInitialized ? 'IDENT_REQUIRED' : t('admin_login.username_required', '请输入管理员用户名') }]}
                >
                  <Input
                    prefix={<SecurityScanOutlined style={{ color: '#00ff41' }} />}
                    placeholder={isInitialized ? 'OPERATOR_ID' : t('admin_login.username_placeholder', '设置管理员用户名 (OPERATOR_ID)')}
                    autoComplete={isInitialized ? 'username' : 'off'}
                    autoCapitalize="none"
                    autoCorrect="off"
                    spellCheck={false}
                    enterKeyHint="next"
                    style={{ borderRadius: 0, border: '1px solid #00ff41', color: '#00ff41' }}
                  />
                </Form.Item>

                <Form.Item
                  name="password"
                  rules={
                    isInitialized
                      ? [{ required: true, message: 'CRED_REQUIRED' }]
                      : [
                          { required: true, message: t('admin_login.password_required', '请输入管理员密码') },
                          { min: 6, message: t('admin_login.password_min_length', '密码长度至少为 6 位') },
                        ]
                  }
                >
                  <Input.Password
                    prefix={<UnlockOutlined style={{ color: '#00ff41' }} />}
                    placeholder={isInitialized ? 'SECURITY_CODE' : t('admin_login.password_placeholder', '设置管理员密码 (SECURITY_CODE)')}
                    autoComplete={isInitialized ? 'current-password' : 'new-password'}
                    enterKeyHint={isInitialized ? 'go' : 'next'}
                    style={{ borderRadius: 0, border: '1px solid #00ff41', color: '#00ff41' }}
                  />
                </Form.Item>

                {!isInitialized && (
                  <Form.Item
                    name="confirmPassword"
                    dependencies={['password']}
                    rules={[
                      { required: true, message: t('admin_login.confirm_password_required', '请确认管理员密码') },
                      ({ getFieldValue }) => ({
                        validator(_, value) {
                          if (!value || getFieldValue('password') === value) {
                            return Promise.resolve();
                          }
                          return Promise.reject(new Error(t('admin_login.password_mismatch', '两次输入的密码不一致')));
                        },
                      }),
                    ]}
                  >
                    <Input.Password
                      prefix={<UnlockOutlined style={{ color: '#00ff41' }} />}
                      placeholder={t('admin_login.confirm_password_placeholder', '确认管理员密码 (CONFIRM_CODE)')}
                      autoComplete="new-password"
                      enterKeyHint="go"
                      style={{ borderRadius: 0, border: '1px solid #00ff41', color: '#00ff41' }}
                    />
                  </Form.Item>
                )}

                <Form.Item style={{ marginTop: 20, marginBottom: 0 }}>
                  <Button
                    type="primary"
                    htmlType="submit"
                    block
                    loading={loading}
                    className="admin-login-submit-btn"
                  >
                    {isInitialized ? 'INITIATE_SESSION' : 'INITIALIZE_AND_LOGIN'}
                  </Button>
                </Form.Item>

                <div className="admin-login-footer">
                  {isInitialized
                    ? '[ UNIFIED CONTROL PROTOCOL ACTIVATED ]'
                    : '[ SYSTEM INITIALIZATION PROTOCOL ACTIVATED ]'}
                </div>
              </Form>
            )}
          </Card>
        </div>

        <style>
          {`
            .admin-login-page {
              min-height: 100vh;
              min-height: 100dvh;
              display: flex;
              align-items: center;
              justify-content: center;
              padding:
                max(28px, env(safe-area-inset-top))
                max(16px, env(safe-area-inset-right))
                max(28px, env(safe-area-inset-bottom))
                max(16px, env(safe-area-inset-left));
              box-sizing: border-box;
              background-color: #000;
              overflow-x: hidden;
              overflow-y: auto;
              -webkit-overflow-scrolling: touch;
              position: relative;
              color: #00ff41;
            }

            .admin-login-container {
              position: relative;
              z-index: 2;
              width: 100%;
              max-width: 450px;
              display: flex;
              flex-direction: column;
              align-items: center;
              margin: auto 0;
            }

            .admin-login-card .ant-card-body {
              padding: 40px;
            }

            .admin-login-card.is-glitch {
              transform: translate(2px, -1px) scale(1.005);
            }

            .admin-login-header {
              text-align: center;
              margin-bottom: 30px;
            }

            .admin-login-shield {
              font-size: 64px;
              color: #00ff41;
              margin-bottom: 10px;
              display: block;
            }

            .admin-login-submit-btn {
              border-radius: 0 !important;
              background-color: #00ff41 !important;
              color: #000 !important;
              font-weight: bold !important;
              box-shadow: 0 0 10px #00ff41 !important;
              border: none !important;
              height: 50px !important;
            }

            .admin-login-footer {
              text-align: center;
              font-size: 10px;
              opacity: 0.5;
              margin-top: 20px;
              word-break: break-word;
            }

            .admin-login-page .ant-input-password-icon {
              color: rgba(0, 255, 65, 0.72) !important;
            }

            .admin-login-page .ant-input-password-icon:hover {
              color: #00ff41 !important;
            }

            @keyframes scanner {
              0% { top: -100%; }
              100% { top: 100%; }
            }

            @keyframes tkeApiGlow {
              0%, 100% {
                text-shadow: 0 0 15px #00ff41, 0 0 30px #00ff41, 0 0 45px rgba(0, 255, 65, 0.6);
                transform: translateY(0) scale(1);
                letter-spacing: 8px;
              }
              50% {
                text-shadow: 0 0 25px #00ff41, 0 0 50px #00ff41, 0 0 75px #00ff41, 0 0 100px rgba(0, 255, 65, 0.9);
                transform: translateY(-4px) scale(1.03);
                letter-spacing: 10px;
              }
            }

            @keyframes tkeApiGlowMobile {
              0%, 100% {
                text-shadow: 0 0 12px #00ff41, 0 0 24px rgba(0, 255, 65, 0.6);
                transform: translateY(0);
                letter-spacing: 4px;
              }
              50% {
                text-shadow: 0 0 20px #00ff41, 0 0 36px rgba(0, 255, 65, 0.85);
                transform: translateY(-2px);
                letter-spacing: 5.5px;
              }
            }

            .tke-api-title {
              display: inline-block;
              margin: 0 0 40px 0 !important;
              padding-left: 8px;
              font-size: clamp(28px, 7.5vw, 38px) !important;
              line-height: 1.2 !important;
              animation: tkeApiGlow 3.5s ease-in-out infinite;
              user-select: none;
              transition: all 0.3s ease;
              cursor: default;
            }

            .tke-api-title:hover {
              text-shadow: 0 0 35px #00ff41, 0 0 70px #00ff41, 0 0 100px #00ff41;
              transform: translateY(-6px) scale(1.06);
            }

            @media (max-width: 576px) {
              .admin-login-page {
                padding:
                  max(20px, env(safe-area-inset-top))
                  max(14px, env(safe-area-inset-right))
                  max(24px, env(safe-area-inset-bottom))
                  max(14px, env(safe-area-inset-left));
              }

              .tke-api-title {
                margin: 0 0 22px 0 !important;
                padding-left: 4px;
                animation: tkeApiGlowMobile 3.5s ease-in-out infinite;
              }

              .tke-api-title:hover {
                transform: none;
              }

              .admin-login-card .ant-card-body {
                padding: 24px 20px;
              }

              .admin-login-card.is-glitch {
                transform: none;
              }

              .admin-login-header {
                margin-bottom: 22px;
              }

              .admin-login-shield {
                font-size: 46px;
                margin-bottom: 6px;
              }

              .admin-login-heading {
                letter-spacing: 1px !important;
              }

              .admin-login-page .ant-input,
              .admin-login-page .ant-input-affix-wrapper input {
                font-size: 16px !important;
              }

              .admin-login-submit-btn {
                height: 46px !important;
                font-size: 15px !important;
              }

              .admin-login-footer {
                margin-top: 16px;
              }
            }

            @media (max-width: 360px) {
              .admin-login-card .ant-card-body {
                padding: 20px 14px;
              }
            }

            @media (max-height: 660px) and (max-width: 768px) {
              .tke-api-title {
                margin: 0 0 14px 0 !important;
              }

              .admin-login-header {
                margin-bottom: 16px;
              }

              .admin-login-shield {
                font-size: 40px;
                margin-bottom: 4px;
              }
            }

            @media (prefers-reduced-motion: reduce) {
              .tke-api-title,
              .admin-login-card.is-glitch {
                animation: none !important;
                transform: none !important;
              }
            }

            input:-webkit-autofill,
            input:-webkit-autofill:hover,
            input:-webkit-autofill:focus,
            input:-webkit-autofill:active {
              -webkit-box-shadow: 0 0 0 1000px #0a0a0a inset !important;
              -webkit-text-fill-color: #00ff41 !important;
              caret-color: #00ff41 !important;
              transition: background-color 9999s ease-in-out 0s;
            }
          `}
        </style>
      </div>
    </ConfigProvider>
  );
};

export default AdminLogin;
