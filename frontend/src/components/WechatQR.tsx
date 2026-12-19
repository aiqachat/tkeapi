/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useRef } from 'react';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';

// 声明微信 JS SDK 全局类型（函数式，new 调用）
declare global {
  interface Window {
    WxLogin?: Function;
  }
}

interface WechatQRProps {
  appId: string;
  redirectUri: string;
  state: string;
  /** 默认 true：在二维码 iframe 内自跳转并通过 postMessage 通知父窗口，避免多域名回调被浏览器拦截顶层重定向 */
  selfRedirect?: boolean;
  style?: number;
}

// 动态加载微信 JS SDK（单例，避免重复注入）
function loadWxSdk(): Promise<void> {
  return new Promise((resolve, reject) => {
    if (window.WxLogin) { resolve(); return; }
    if (document.getElementById('wx-login-sdk')) {
      // 脚本已注入但还未执行完，等待
      const check = setInterval(() => {
        if (window.WxLogin) { clearInterval(check); resolve(); }
      }, 50);
      return;
    }
    const script = document.createElement('script');
    script.id = 'wx-login-sdk';
    script.src = 'https://res.wx.qq.com/connect/zh_CN/htmledition/js/wxLogin.js';
    script.onload = () => resolve();
    script.onerror = () => reject(new Error('微信 JS SDK 加载失败'));
    document.head.appendChild(script);
  });
}

const WechatQR: React.FC<WechatQRProps> = ({ appId, redirectUri, state, selfRedirect = true, style = 0 }) => {
  // 每个组件实例使用唯一 id，支持同页多实例
  const containerId = useRef(`wx_qr_${Math.random().toString(36).slice(2, 9)}`).current;
  const navigate = useNavigate();
  const { t } = useTranslation();

  useEffect(() => {
    if (!redirectUri) return;
    const onMessage = (e: MessageEvent) => {
      if (e.data?.type !== 'tokensbyte:wechat-oauth' || typeof e.data.url !== 'string') return;
      try {
        if (e.origin !== new URL(redirectUri, window.location.origin).origin) return;
        const target = new URL(e.data.url, window.location.origin);
        if (target.origin === window.location.origin) {
          const currentRedirect = new URLSearchParams(window.location.search).get('redirect');
          if (currentRedirect && !target.searchParams.has('redirect')) {
            target.searchParams.set('redirect', currentRedirect);
          }
          navigate(`${target.pathname}${target.search}`, { replace: true });
        }
      } catch {}
    };
    window.addEventListener('message', onMessage);
    return () => window.removeEventListener('message', onMessage);
  }, [redirectUri, navigate]);

  useEffect(() => {
    if (!appId || !redirectUri) return;
    let cancelled = false;

    loadWxSdk().then(() => {
      if (cancelled || !window.WxLogin) return;
      const el = document.getElementById(containerId);
      if (el) el.innerHTML = '';

      new (window.WxLogin as any)({
        self_redirect: selfRedirect,
        id: containerId,
        appid: appId,
        scope: 'snsapi_login',
        redirect_uri: encodeURIComponent(redirectUri),
        state,
        fast_login: 1,
        stylelite: style,        // 新版简洁样式
        color_scheme: 'dark', // 深色主题适配
        href: '',
      });
    }).catch(err => console.error('[WechatQR]', err));

    return () => { cancelled = true; };
  }, [appId, redirectUri, state, selfRedirect, containerId]);

  if (!appId) {
    return <div style={{ padding: '40px 0', color: '#8c8c8c', textAlign: 'center' }}>{t('profile.wechat_not_configured', '未配置微信登录')}</div>;
  }

  return (
    <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', minHeight: 260 }}>
      <div id={containerId} style={{ textAlign: 'center' }} />
    </div>
  );
};

export default WechatQR;
