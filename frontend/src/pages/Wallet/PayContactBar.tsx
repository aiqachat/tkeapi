/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Grid } from 'antd';
import { useTranslation } from 'react-i18next';
import {
  WechatFilled,
  WechatWorkFilled,
  QqOutlined,
  DingdingOutlined,
  WhatsAppOutlined,
  DiscordFilled,
  SkypeFilled,
} from '@ant-design/icons';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import { copyWithFeedback } from '../../utils/clipboard';

const { useBreakpoint } = Grid;

function FeishuIcon() {
  return (
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="currentColor">
      <path d="M3.6 5.2c-.35-.24-.85.02-.85.45v9.9c0 1.35.8 2.58 2.04 3.1l6.1 2.55c.48.2 1.04.08 1.4-.3l8.36-8.75c.38-.4.3-1.05-.18-1.33L13.7 7.1 3.6 5.2zm6.75 6.35 6.95 1.85-4.95 5.15-5.35-2.24V9.35l3.35 2.2z" />
    </svg>
  );
}

function TelegramIcon() {
  return (
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="currentColor">
      <path d="M20.66 3.72 2.94 10.55c-1.21.48-1.2 1.16-.22 1.46l4.55 1.42 10.53-6.64c.5-.3.96-.14.58.19l-8.53 7.7-.31 4.63c.46 0 .66-.21.92-.46l2.21-2.15 4.59 3.39c.85.47 1.46.23 1.67-.78l3.01-14.2c.31-1.24-.47-1.8-1.28-1.39z" />
    </svg>
  );
}

function LineIcon() {
  return (
    <svg width="1em" height="1em" viewBox="0 0 24 24" fill="currentColor">
      <path d="M12 3c-5.52 0-10 3.58-10 8 0 3.95 3.56 7.25 8.37 7.89.33.07.77.22.88.51.1.26.07.67.03.93l-.14.85c-.04.25-.2.99.87.54 1.07-.45 5.77-3.4 7.87-5.82C21.33 14.32 22 12.27 22 11c0-4.42-4.48-8-10-8zm-4.1 10.5H5.7a.55.55 0 0 1-.55-.55V8.8a.55.55 0 0 1 1.1 0v3.6h1.65a.55.55 0 0 1 0 1.1zm1.95-.55a.55.55 0 0 1-1.1 0V8.8a.55.55 0 0 1 1.1 0v4.15zm4.6 0a.55.55 0 0 1-.99.33l-2.16-2.93v2.6a.55.55 0 0 1-1.1 0V8.8a.55.55 0 0 1 .99-.33l2.16 2.93V8.8a.55.55 0 0 1 1.1 0v4.15zm3.75-2.6a.55.55 0 0 1 0 1.1h-1.65v1h1.65a.55.55 0 0 1 0 1.1h-2.2a.55.55 0 0 1-.55-.55V8.8c0-.3.25-.55.55-.55h2.2a.55.55 0 0 1 0 1.1h-1.65v1h1.65z" />
    </svg>
  );
}

const ICONS: Record<string, React.ReactNode> = {
  wechat: <WechatFilled />,
  wecom: <WechatWorkFilled />,
  qq: <QqOutlined />,
  dingtalk: <DingdingOutlined />,
  feishu: <FeishuIcon />,
  telegram: <TelegramIcon />,
  whatsapp: <WhatsAppOutlined />,
  discord: <DiscordFilled />,
  line: <LineIcon />,
  skype: <SkypeFilled />,
};

const PayContactBar: React.FC = () => {
  const { t } = useTranslation();
  const { settings } = useSettingsStore();
  const isLight = useThemeStore().themeMode === 'light';
  const isMobile = !useBreakpoint().md;
  const site = settings?.site;

  const items = [
    { key: 'wechat', label: t('header.im_wechat', '微信'), color: '#07C160', value: (site?.contact_wechat || '').trim() },
    { key: 'wecom', label: t('header.im_wecom', '企业微信'), color: '#2B7BD6', value: (site?.contact_wecom || '').trim() },
    { key: 'qq', label: 'QQ', color: '#12B7F5', value: (site?.contact_qq || '').trim() },
    { key: 'dingtalk', label: t('header.im_dingtalk', '钉钉'), color: '#0089FF', value: (site?.contact_dingtalk || '').trim() },
    { key: 'feishu', label: t('header.im_feishu', '飞书'), color: '#3370FF', value: (site?.contact_feishu || '').trim() },
    { key: 'telegram', label: 'Telegram', color: '#26A5E4', value: (site?.contact_telegram || '').trim() },
    { key: 'whatsapp', label: 'WhatsApp', color: '#25D366', value: (site?.contact_whatsapp || '').trim() },
    { key: 'discord', label: 'Discord', color: '#5865F2', value: (site?.contact_discord || '').trim() },
    { key: 'line', label: 'Line', color: '#06C755', value: (site?.contact_line || '').trim() },
    { key: 'skype', label: 'Skype', color: '#00AFF0', value: (site?.contact_skype || '').trim() },
  ].filter((item) => item.value.length > 0);

  if (items.length === 0) return null;

  const labelColor = isLight ? '#18181b' : '#e4e4e7';
  const subColor = isLight ? '#71717a' : '#a1a1aa';
  const border = isLight ? '#e4e4e7' : '#27272a';
  const chipBg = isLight ? '#f4f4f5' : '#141417';

  return (
    <div
      style={{
        marginTop: isMobile ? 10 : 12,
        paddingTop: isMobile ? 8 : 10,
        borderTop: `1px solid ${border}`,
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        justifyContent: 'center',
        gap: '6px 6px',
      }}
    >
      <style>{`
        .pay-contact-chip {
          display: inline-flex;
          align-items: center;
          gap: 4px;
          height: 26px;
          padding: 0 8px;
          border-radius: 7px;
          border: none;
          outline: none;
          background: ${chipBg};
          font-size: 12px;
          line-height: 1;
          text-decoration: none;
          cursor: pointer;
          transition: background 0.18s ease;
          max-width: 100%;
        }
        .pay-contact-chip:hover {
          background: ${isLight ? '#ececef' : '#1c1c20'};
        }
      `}</style>
      <span style={{ fontSize: 12, color: subColor, flexShrink: 0, marginRight: 4 }}>
        {t('user_settings_modal.about_contact', '联系我们')}
      </span>
      {items.map((item) => {
        const isLink = /^https?:\/\//i.test(item.value);
        const content = (
          <>
            <span style={{ color: item.color, fontSize: 13, display: 'inline-flex', flexShrink: 0 }}>
              {ICONS[item.key]}
            </span>
            <span style={{ color: subColor, fontSize: 11.5, flexShrink: 0 }}>{item.label}</span>
            <span
              style={{
                color: labelColor,
                fontWeight: 500,
                maxWidth: 140,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {item.value}
            </span>
          </>
        );
        if (isLink) {
          return (
            <a
              key={item.key}
              className="pay-contact-chip"
              href={item.value}
              target="_blank"
              rel="noopener noreferrer"
              title={item.value}
            >
              {content}
            </a>
          );
        }
        return (
          <button
            key={item.key}
            type="button"
            className="pay-contact-chip"
            title={item.value}
            onClick={() => {
              void copyWithFeedback(item.value, t('common.copied', '已复制'));
            }}
          >
            {content}
          </button>
        );
      })}
    </div>
  );
};

export default PayContactBar;
