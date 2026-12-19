/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import { Button, Typography, Space, Grid } from 'antd';
import { SafetyCertificateOutlined, RightOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../store/auth';
import useSettingsStore from '../store/settings';
import { useThemeStore } from '../store/theme';
import useUserSettingsModalStore from '../store/userSettingsModal';

const { Text } = Typography;
const { useBreakpoint } = Grid;

/**
 * 全局两步验证 (2FA / TOTP) 未设置安全提醒横幅
 *
 * 门禁规则：
 * 1. 系统开启了 2FA 且开启了横幅展示（loginSettings.enable_totp === true && loginSettings.enable_totp_banner === true，默认不显示）；
 * 2. 管理员身份（user.role === 'admin'）始终不展示；
 * 3. 用户状态必须为真正的未绑定（totp_enabled === 0）；
 *    已启用(1)或已绑定但暂停用(2)均不展示；
 * 4. 7 天免打扰期内（以用户 UID 隔离记录）不展示，到期后自动重新浮现。
 */
const TotpNoticeBanner: React.FC = () => {
  const { t } = useTranslation();
  const { openUserSettingsModal } = useUserSettingsModalStore();
  const screens = useBreakpoint();
  const { user } = useAuthStore();
  const { settings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';

  const [dismissed, setDismissed] = useState(false);

  const uid = user ? String(user.uid || user.id || '') : '';
  const storageKey = uid ? `totp_banner_dismissed_until_${uid}` : '';

  useEffect(() => {
    if (!storageKey) {
      setDismissed(false);
      return;
    }
    const val = localStorage.getItem(storageKey);
    const until = val ? Number(val) : 0;
    if (Number.isFinite(until) && until > Date.now()) {
      setDismissed(true);
    } else {
      setDismissed(false);
    }
  }, [storageKey]);

  // 1. 系统未启用 2FA 或策略不为建议模式（recommend）时，不展示横幅
  // 兼容旧字段 enable_totp_banner === true
  const isBannerAllowed =
    settings?.login?.enable_totp === true &&
    (settings?.login?.totp_policy === 'recommend' ||
      (!settings?.login?.totp_policy && settings?.login?.enable_totp_banner === true));

  if (!isBannerAllowed) {
    return null;
  }

  // 2. 管理员身份始终不显示横幅
  if (user?.role === 'admin') {
    return null;
  }

  // 3. 用户未登录或已处于免打扰期
  if (!user || dismissed) {
    return null;
  }

  // 4. 核心状态判定：仅在真正的未绑定状态（totp_enabled === 0）时提示
  // 若已绑定且开启 (1) 或已绑定但暂停用 (2)，绝对不弹横幅打扰
  const totpState = user.totp_enabled ?? 0;
  if (totpState !== 0) {
    return null;
  }

  const handleDismiss7Days = () => {
    if (storageKey) {
      const nextUntil = Date.now() + 7 * 86400 * 1000;
      localStorage.setItem(storageKey, String(nextUntil));
    }
    setDismissed(true);
  };

  const handleSetupNow = () => {
    openUserSettingsModal({ tab: 'account', securityAction: 'setup_totp' });
  };

  return (
    <div
      style={{
        marginBottom: 12,
        padding: screens.xs ? '8px 10px' : '7px 14px',
        borderRadius: 8,
        background: isLight
          ? 'linear-gradient(135deg, rgba(245, 158, 11, 0.09) 0%, rgba(251, 191, 36, 0.03) 100%)'
          : 'linear-gradient(135deg, rgba(245, 158, 11, 0.14) 0%, rgba(217, 119, 6, 0.06) 100%)',
        border: isLight
          ? '1px solid rgba(245, 158, 11, 0.28)'
          : '1px solid rgba(245, 158, 11, 0.32)',
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 8,
        boxShadow: isLight
          ? '0 1px 2px rgba(245, 158, 11, 0.05)'
          : '0 1px 3px rgba(0, 0, 0, 0.25)',
      }}
    >
      {/* 左侧：安全盾牌 + 提示说明 */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0, flex: '1 1 auto' }}>
        <div
          style={{
            width: 22,
            height: 22,
            borderRadius: 6,
            background: isLight ? '#f59e0b' : 'rgba(245, 158, 11, 0.25)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            flexShrink: 0,
          }}
        >
          <SafetyCertificateOutlined
            style={{
              fontSize: 13,
              color: isLight ? '#ffffff' : '#fbbf24',
            }}
          />
        </div>
        <div style={{ minWidth: 0 }}>
          <Text
            style={{
              fontSize: screens.xs ? 12 : 13,
              color: isLight ? '#92400e' : '#fde68a',
              lineHeight: 1.4,
              display: 'inline',
            }}
          >
            <span style={{ fontWeight: 600 }}>
              {t('totp_banner.title', '账户安全建议')}：
            </span>
            <span>
              {t(
                'totp_banner.desc',
                '当前账号尚未绑定两步验证 (2FA / TOTP)。开启后登录与敏感操作将由动态口令双重保护，防撞库防盗刷，强烈建议立即配置。',
              )}
            </span>
          </Text>
        </div>
      </div>

      {/* 右侧：立即启用 + 7 天免打扰 */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0, marginLeft: 'auto' }}>
        <Button
          type="primary"
          size="small"
          onClick={handleSetupNow}
          style={{
            height: 26,
            padding: '0 10px',
            fontSize: 12,
            borderRadius: 6,
            background: isLight ? '#d97706' : '#f59e0b',
            borderColor: isLight ? '#d97706' : '#f59e0b',
            color: '#ffffff',
            fontWeight: 600,
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
          }}
        >
          <span>{t('totp_banner.setup_now', '立即启用')}</span>
          <RightOutlined style={{ fontSize: 10 }} />
        </Button>
        <Button
          type="text"
          size="small"
          onClick={handleDismiss7Days}
          style={{
            height: 26,
            padding: '0 8px',
            fontSize: 12,
            borderRadius: 6,
            color: isLight ? '#b45309' : '#fde68a',
            opacity: 0.85,
          }}
        >
          {t('totp_banner.dismiss_7days', '7天免打扰')}
        </Button>
      </div>
    </div>
  );
};

export default TotpNoticeBanner;
