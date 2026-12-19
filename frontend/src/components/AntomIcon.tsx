/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';

// Antom (阿里国际) 官方正方形支付方式本地图标表，构建期打包随前端一起下发，避免外链超时或失效
const ANTOM_LOCAL_ICON_MODULES = import.meta.glob<string>(
  '../assets/antom-methods/*.{png,svg,webp,jpg}',
  { eager: true, import: 'default' },
);

const ANTOM_LOCAL_ICONS: Record<string, string> = {};
for (const [filePath, assetUrl] of Object.entries(ANTOM_LOCAL_ICON_MODULES)) {
  const fileName = filePath.split('/').pop() || '';
  const code = fileName.replace(/\.[^.]+$/, '').toUpperCase();
  if (code && assetUrl) {
    ANTOM_LOCAL_ICONS[code] = assetUrl;
  }
}

// Antom consult API paymentMethodType 与本地图标文件名的别名映射（仅服务 Antom 渠道）
const ANTOM_ICON_ALIASES: Record<string, string> = {
  ALIPAY: 'ALIPAY_CN',
  ALIPAYCN: 'ALIPAY_CN',
  ALIPAYHK: 'ALIPAY_HK',
  K_PLUS: 'KPLUS',
  LINE_PAY: 'RABBIT_LINE_PAY',
  LINEPAY: 'RABBIT_LINE_PAY',
  TOUCHN_GO_EWALLET: 'TNG',
  TNG_MY: 'TNG',
  KREDIVO: 'KREDIVO_ID',
  KAKAOPAY: 'KAKAO_PAY',
  IDEAL: 'IDEAL_WERO',
  APPLE_PAY: 'APPLEPAY',
  GOOGLE_PAY: 'GOOGLEPAY',
  WECHAT_PAY: 'WECHATPAY',
  NAVER_PAY: 'NAVERPAY',
  TOSS_PAY: 'TOSSPAY',
  TRUEMONEY_TH: 'TRUEMONEY',
  GCASH_PH: 'GCASH',
  DANA_ID: 'DANA',
  BOOST_MY: 'BOOST',
};

/** 解析 Antom 子渠道图标地址：优先命中本地打包的官方正方形图标，未收录的新钱包自动回退 API logoUrl */
export function resolveAntomMethodIcon(paymentMethodType?: string, fallbackUrl?: string): string {
  const normalized = (paymentMethodType || '').trim().toUpperCase();
  if (normalized) {
    const mapped = ANTOM_ICON_ALIASES[normalized] || normalized;
    if (ANTOM_LOCAL_ICONS[mapped]) {
      return ANTOM_LOCAL_ICONS[mapped];
    }
  }
  const url = (fallbackUrl || '').trim();
  return url.startsWith('https://') ? url : '';
}

interface AntomIconProps {
  className?: string;
  style?: React.CSSProperties;
}

/**
 * Antom (Ant International 蚂蚁国际全球支付) 官方品牌风格矢量 Icon
 * 融合蚂蚁国际经典莫比乌斯环流动带与全球卡/钱包跨境互联意象
 */
const AntomIcon: React.FC<AntomIconProps> = ({ className, style }) => {
  const size = style?.fontSize ?? 22;
  const color = style?.color ?? 'currentColor';

  return (
    <span
      role="img"
      aria-label="antom"
      className={`anticon anticon-antom ${className || ''}`}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontSize: size,
        color,
        lineHeight: 1,
        ...style,
      }}
    >
      <svg
        viewBox="0 0 32 32"
        width="1em"
        height="1em"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        aria-hidden="true"
        focusable="false"
      >
        <defs>
          <linearGradient id="antomGrad" x1="4" y1="4" x2="28" y2="28" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor="#002b49" />
            <stop offset="100%" stopColor="#0284c7" />
          </linearGradient>
        </defs>
        <rect x="2" y="5" width="28" height="22" rx="4.5" fill="url(#antomGrad)" />
        {/* 顶部磁条/流光 */}
        <path d="M2 11h28" stroke="#ffffff" strokeOpacity="0.25" strokeWidth="1.5" />
        {/* Antom 官方特征: 灵动的 A 环流线 */}
        <path
          d="M10 21.5L15.2 9.8c.35-.78 1.45-.78 1.8 0L22.2 21.5"
          stroke="#ffffff"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        {/* 中间包容互联横弧 */}
        <path
          d="M12.5 17.5h7.2c.9 0 1.6.7 1.6 1.6v.2"
          stroke="#38bdf8"
          strokeWidth="2"
          strokeLinecap="round"
        />
        {/* 右下互联点光 */}
        <circle cx="23.5" cy="19.5" r="1.5" fill="#38bdf8" />
      </svg>
    </span>
  );
};

interface AntomMethodIconProps {
  code?: string;
  fallbackUrl?: string;
  size?: number;
  radius?: number;
}

/** Antom 子渠道正方形图标容器：优先渲染本地 1:1 官方图标，未收录时回退远端 logoUrl 或 Antom 主图标 */
export const AntomMethodIcon: React.FC<AntomMethodIconProps> = ({
  code,
  fallbackUrl,
  size = 26,
  radius = 6,
}) => {
  const src = resolveAntomMethodIcon(code, fallbackUrl);
  if (!src) {
    return <AntomIcon style={{ fontSize: Math.max(18, size - 4) }} />;
  }
  const normalized = (code || '').trim().toUpperCase();
  const mapped = ANTOM_ICON_ALIASES[normalized] || normalized;
  const localSrc = mapped ? ANTOM_LOCAL_ICONS[mapped] : '';
  const isLocalPng = Boolean(localSrc) && !localSrc.toLowerCase().includes('.svg');
  return (
    <span
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        width: size,
        height: size,
        padding: isLocalPng ? 0 : 3,
        borderRadius: radius,
        background: isLocalPng ? 'transparent' : '#ffffff',
        border: isLocalPng ? 'none' : '1px solid rgba(0, 0, 0, 0.08)',
        overflow: 'hidden',
        flexShrink: 0,
      }}
    >
      <img
        src={src}
        alt=""
        style={{
          width: isLocalPng ? '100%' : 'auto',
          height: isLocalPng ? '100%' : 'auto',
          maxWidth: '100%',
          maxHeight: '100%',
          objectFit: 'contain',
          display: 'block',
        }}
      />
    </span>
  );
};

export default AntomIcon;
