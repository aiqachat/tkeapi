/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState } from 'react';
import { Button, Modal, Spin, Tag } from 'antd';
import {
  ApartmentOutlined,
  BugOutlined,
  CheckOutlined,
  CloseOutlined,
  ClusterOutlined,
  CodeOutlined,
  CopyOutlined,
  EnvironmentOutlined,
  ExportOutlined,
  EyeInvisibleOutlined,
  GlobalOutlined,
  HomeOutlined,
  LockOutlined,
  MobileOutlined,
  NodeIndexOutlined,
  QuestionCircleOutlined,
  RadarChartOutlined,
  ReloadOutlined,
  RightOutlined,
  SafetyCertificateOutlined,
  WarningFilled,
} from '@ant-design/icons';
import { useThemeStore } from '../../store/theme';
import { formatApiDateTime } from '../../utils/timedisplay';
import { useTranslation } from 'react-i18next';
import i18n from '../../i18n';

interface IpbotFlags {
  residential: boolean | null;
  datacenter: boolean | null;
  mobile: boolean | null;
  vpn: boolean | null;
  proxy: boolean | null;
  tor: boolean | null;
  crawler: boolean | null;
  abuser: boolean | null;
}

export interface IpbotHealthInfo {
  ip: string;
  checked_at: string | null;
  score: number | null;
  status: 'good' | 'moderate' | 'poor' | 'unknown' | string;
  country: string | null;
  region: string | null;
  city: string | null;
  isp: string | null;
  asn: number | null;
  flags: IpbotFlags;
  region_label: string;
  is_private: boolean;
  rate_limited?: boolean;
  error?: string;
}

export function normalizeIpbotKey(raw?: string | null): string {
  return (raw || '').trim().toLowerCase();
}

const COUNTRY_META: Record<string, { flag: string; zh: string; i18nKey: string }> = {
  china: { flag: '🇨🇳', zh: '中国', i18nKey: 'users.ipbot_country_cn' },
  cn: { flag: '🇨🇳', zh: '中国', i18nKey: 'users.ipbot_country_cn' },
  'hong kong': { flag: '🇭🇰', zh: '中国香港', i18nKey: 'users.ipbot_country_hk' },
  'hong kong sar': { flag: '🇭🇰', zh: '中国香港', i18nKey: 'users.ipbot_country_hk' },
  hk: { flag: '🇭🇰', zh: '中国香港', i18nKey: 'users.ipbot_country_hk' },
  taiwan: { flag: '🇹🇼', zh: '中国台湾', i18nKey: 'users.ipbot_country_tw' },
  'taiwan, province of china': { flag: '🇹🇼', zh: '中国台湾', i18nKey: 'users.ipbot_country_tw' },
  tw: { flag: '🇹🇼', zh: '中国台湾', i18nKey: 'users.ipbot_country_tw' },
  macao: { flag: '🇲🇴', zh: '中国澳门', i18nKey: 'users.ipbot_country_mo' },
  macau: { flag: '🇲🇴', zh: '中国澳门', i18nKey: 'users.ipbot_country_mo' },
  mo: { flag: '🇲🇴', zh: '中国澳门', i18nKey: 'users.ipbot_country_mo' },
  'united states': { flag: '🇺🇸', zh: '美国', i18nKey: 'users.ipbot_country_us' },
  'united states of america': { flag: '🇺🇸', zh: '美国', i18nKey: 'users.ipbot_country_us' },
  us: { flag: '🇺🇸', zh: '美国', i18nKey: 'users.ipbot_country_us' },
  japan: { flag: '🇯🇵', zh: '日本', i18nKey: 'users.ipbot_country_jp' },
  jp: { flag: '🇯🇵', zh: '日本', i18nKey: 'users.ipbot_country_jp' },
  singapore: { flag: '🇸🇬', zh: '新加坡', i18nKey: 'users.ipbot_country_sg' },
  sg: { flag: '🇸🇬', zh: '新加坡', i18nKey: 'users.ipbot_country_sg' },
  'south korea': { flag: '🇰🇷', zh: '韩国', i18nKey: 'users.ipbot_country_kr' },
  korea: { flag: '🇰🇷', zh: '韩国', i18nKey: 'users.ipbot_country_kr' },
  'republic of korea': { flag: '🇰🇷', zh: '韩国', i18nKey: 'users.ipbot_country_kr' },
  kr: { flag: '🇰🇷', zh: '韩国', i18nKey: 'users.ipbot_country_kr' },
  'united kingdom': { flag: '🇬🇧', zh: '英国', i18nKey: 'users.ipbot_country_gb' },
  gb: { flag: '🇬🇧', zh: '英国', i18nKey: 'users.ipbot_country_gb' },
  uk: { flag: '🇬🇧', zh: '英国', i18nKey: 'users.ipbot_country_gb' },
  germany: { flag: '🇩🇪', zh: '德国', i18nKey: 'users.ipbot_country_de' },
  de: { flag: '🇩🇪', zh: '德国', i18nKey: 'users.ipbot_country_de' },
  france: { flag: '🇫🇷', zh: '法国', i18nKey: 'users.ipbot_country_fr' },
  fr: { flag: '🇫🇷', zh: '法国', i18nKey: 'users.ipbot_country_fr' },
  canada: { flag: '🇨🇦', zh: '加拿大', i18nKey: 'users.ipbot_country_ca' },
  ca: { flag: '🇨🇦', zh: '加拿大', i18nKey: 'users.ipbot_country_ca' },
  australia: { flag: '🇦🇺', zh: '澳大利亚', i18nKey: 'users.ipbot_country_au' },
  au: { flag: '🇦🇺', zh: '澳大利亚', i18nKey: 'users.ipbot_country_au' },
  russia: { flag: '🇷🇺', zh: '俄罗斯', i18nKey: 'users.ipbot_country_ru' },
  'russian federation': { flag: '🇷🇺', zh: '俄罗斯', i18nKey: 'users.ipbot_country_ru' },
  ru: { flag: '🇷🇺', zh: '俄罗斯', i18nKey: 'users.ipbot_country_ru' },
  netherlands: { flag: '🇳🇱', zh: '荷兰', i18nKey: 'users.ipbot_country_nl' },
  nl: { flag: '🇳🇱', zh: '荷兰', i18nKey: 'users.ipbot_country_nl' },
  switzerland: { flag: '🇨🇭', zh: '瑞士', i18nKey: 'users.ipbot_country_ch' },
  sweden: { flag: '🇸🇪', zh: '瑞典', i18nKey: 'users.ipbot_country_se' },
  finland: { flag: '🇫🇮', zh: '芬兰', i18nKey: 'users.ipbot_country_fi' },
  norway: { flag: '🇳🇴', zh: '挪威', i18nKey: 'users.ipbot_country_no' },
  ireland: { flag: '🇮🇪', zh: '爱尔兰', i18nKey: 'users.ipbot_country_ie' },
  italy: { flag: '🇮🇹', zh: '意大利', i18nKey: 'users.ipbot_country_it' },
  spain: { flag: '🇪🇸', zh: '西班牙', i18nKey: 'users.ipbot_country_es' },
  india: { flag: '🇮🇳', zh: '印度', i18nKey: 'users.ipbot_country_in' },
  malaysia: { flag: '🇲🇾', zh: '马来西亚', i18nKey: 'users.ipbot_country_my' },
  thailand: { flag: '🇹🇭', zh: '泰国', i18nKey: 'users.ipbot_country_th' },
  vietnam: { flag: '🇻🇳', zh: '越南', i18nKey: 'users.ipbot_country_vn' },
  'viet nam': { flag: '🇻🇳', zh: '越南', i18nKey: 'users.ipbot_country_vn' },
  indonesia: { flag: '🇮🇩', zh: '印尼', i18nKey: 'users.ipbot_country_id' },
  philippines: { flag: '🇵🇭', zh: '菲律宾', i18nKey: 'users.ipbot_country_ph' },
  'united arab emirates': { flag: '🇦🇪', zh: '阿联酋', i18nKey: 'users.ipbot_country_ae' },
  'saudi arabia': { flag: '🇸🇦', zh: '沙特', i18nKey: 'users.ipbot_country_sa' },
  turkey: { flag: '🇹🇷', zh: '土耳其', i18nKey: 'users.ipbot_country_tr' },
  'türkiye': { flag: '🇹🇷', zh: '土耳其', i18nKey: 'users.ipbot_country_tr' },
  brazil: { flag: '🇧🇷', zh: '巴西', i18nKey: 'users.ipbot_country_br' },
  mexico: { flag: '🇲🇽', zh: '墨西哥', i18nKey: 'users.ipbot_country_mx' },
  argentina: { flag: '🇦🇷', zh: '阿根廷', i18nKey: 'users.ipbot_country_ar' },
  'south africa': { flag: '🇿🇦', zh: '南非', i18nKey: 'users.ipbot_country_za' },
  'new zealand': { flag: '🇳🇿', zh: '新西兰', i18nKey: 'users.ipbot_country_nz' },
};

function resolveCountryMeta(country?: string | null): {
  flag: string;
  zh: string;
  raw: string | null;
} {
  const trimmed = (country || '').trim();
  if (!trimmed) {
    return { flag: '🌐', zh: i18n.t('users.ipbot_unknown_country', '未知国家/地区'), raw: null };
  }
  const hit = COUNTRY_META[trimmed.toLowerCase()];
  if (hit) {
    return { flag: hit.flag, zh: i18n.t(hit.i18nKey, hit.zh), raw: trimmed };
  }
  return { flag: '🌐', zh: trimmed, raw: trimmed };
}

interface StatusMeta {
  label: string;
  enLabel: string;
  rule: string;
  tone: 'solid' | 'strong' | 'muted';
}

function getStatusMeta(status: string | undefined, isPrivate: boolean): StatusMeta {
  if (isPrivate) {
    return {
      label: i18n.t('users.ipbot_status_private', '内网 / 保留地址'),
      enLabel: 'Private / Reserved',
      rule: i18n.t('users.ipbot_rule_private', '非公网路由地址'),
      tone: 'muted',
    };
  }
  switch (status) {
    case 'good':
      return {
        label: i18n.t('users.ipbot_status_good', '信誉优良'),
        enLabel: 'Good',
        rule: i18n.t('users.ipbot_rule_good', '健康评分 ≥ 75'),
        tone: 'strong',
      };
    case 'moderate':
      return {
        label: i18n.t('users.ipbot_status_moderate', '中度关注'),
        enLabel: 'Moderate',
        rule: i18n.t('users.ipbot_rule_moderate', '45 ≤ 评分 < 75'),
        tone: 'muted',
      };
    case 'poor':
      return {
        label: i18n.t('users.ipbot_status_poor', '高危预警'),
        enLabel: 'Poor',
        rule: i18n.t('users.ipbot_rule_poor', '健康评分 < 45'),
        tone: 'solid',
      };
    default:
      return {
        label: i18n.t('users.ipbot_status_unknown', '数据未知'),
        enLabel: 'Unknown',
        rule: i18n.t('users.ipbot_rule_unknown', '暂无足够情报样本'),
        tone: 'muted',
      };
  }
}

const NETWORK_TYPE_ITEMS: {
  key: 'residential' | 'mobile' | 'datacenter';
  titleKey: string;
  titleDefault: string;
  en: string;
  descKey: string;
  descDefault: string;
  icon: React.ReactNode;
}[] = [
  {
    key: 'residential',
    titleKey: 'users.ipbot_net_residential',
    titleDefault: '住宅宽带',
    en: 'Residential',
    descKey: 'users.ipbot_net_residential_desc',
    descDefault: '家庭/民用宽带终端网络',
    icon: <HomeOutlined />,
  },
  {
    key: 'mobile',
    titleKey: 'users.ipbot_net_mobile',
    titleDefault: '移动蜂窝',
    en: 'Mobile',
    descKey: 'users.ipbot_net_mobile_desc',
    descDefault: '4G / 5G 运营商基站出口',
    icon: <MobileOutlined />,
  },
  {
    key: 'datacenter',
    titleKey: 'users.ipbot_net_datacenter',
    titleDefault: '机房托管',
    en: 'Datacenter',
    descKey: 'users.ipbot_net_datacenter_desc',
    descDefault: '云厂商 / IDC 服务器机房',
    icon: <ClusterOutlined />,
  },
];

const RISK_SIGNAL_ITEMS: {
  key: 'vpn' | 'proxy' | 'tor' | 'crawler' | 'abuser';
  titleKey: string;
  titleDefault: string;
  en: string;
  descKey: string;
  descDefault: string;
  icon: React.ReactNode;
  fullSpan?: boolean;
}[] = [
  {
    key: 'vpn',
    titleKey: 'users.ipbot_risk_vpn',
    titleDefault: 'VPN 虚拟专网',
    en: 'VPN Tunnel',
    descKey: 'users.ipbot_risk_vpn_desc',
    descDefault: '商用或加密隧道出口节点',
    icon: <LockOutlined />,
  },
  {
    key: 'proxy',
    titleKey: 'users.ipbot_risk_proxy',
    titleDefault: '代理中转服务',
    en: 'Proxy Server',
    descKey: 'users.ipbot_risk_proxy_desc',
    descDefault: '开放代理、HTTP/SOCKS 中转池',
    icon: <EyeInvisibleOutlined />,
  },
  {
    key: 'tor',
    titleKey: 'users.ipbot_risk_tor',
    titleDefault: 'Tor 洋葱暗网',
    en: 'Tor Exit Node',
    descKey: 'users.ipbot_risk_tor_desc',
    descDefault: 'Tor 匿名路由网络出口节点',
    icon: <GlobalOutlined />,
  },
  {
    key: 'crawler',
    titleKey: 'users.ipbot_risk_crawler',
    titleDefault: '自动化爬虫',
    en: 'Bot / Crawler',
    descKey: 'users.ipbot_risk_crawler_desc',
    descDefault: '搜索引擎或自动化抓取节点',
    icon: <BugOutlined />,
  },
  {
    key: 'abuser',
    titleKey: 'users.ipbot_risk_abuser',
    titleDefault: '恶意滥用信誉黑名单',
    en: 'Abuser / Threat Feed',
    descKey: 'users.ipbot_risk_abuser_desc',
    descDefault: '命中历史扫描攻击、垃圾请求或高危威胁情报源记录',
    icon: <WarningFilled />,
    fullSpan: true,
  },
];

const ScoreRingGauge: React.FC<{
  score: number | null;
  isDark: boolean;
}> = ({ score, isDark }) => {
  const size = 94;
  const stroke = 6.5;
  const radius = (size - stroke * 2) / 2;
  const circumference = 2 * Math.PI * radius;
  const clamped = score !== null ? Math.max(0, Math.min(100, score)) : 0;
  const dashOffset = circumference - (clamped / 100) * circumference;
  const gradId = isDark ? 'ipbot-mono-ring-dark' : 'ipbot-mono-ring-light';

  return (
    <div
      style={{
        position: 'relative',
        width: size,
        height: size,
        flexShrink: 0,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
    >
      <svg width={size} height={size} style={{ transform: 'rotate(-90deg)' }}>
        <defs>
          <linearGradient id={gradId} x1="0%" y1="0%" x2="100%" y2="100%">
            <stop offset="0%" stopColor={isDark ? '#a1a1aa' : '#71717a'} />
            <stop offset="100%" stopColor={isDark ? '#fafafa' : '#18181b'} />
          </linearGradient>
        </defs>
        <circle
          cx={size / 2}
          cy={size / 2}
          r={radius}
          fill="none"
          stroke={isDark ? 'rgba(255,255,255,0.10)' : 'rgba(0,0,0,0.08)'}
          strokeWidth={stroke}
        />
        {score !== null && (
          <circle
            cx={size / 2}
            cy={size / 2}
            r={radius}
            fill="none"
            stroke={`url(#${gradId})`}
            strokeWidth={stroke}
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={dashOffset}
            style={{
              transition: 'stroke-dashoffset 0.55s cubic-bezier(0.22, 1, 0.36, 1)',
            }}
          />
        )}
      </svg>
      <div
        style={{
          position: 'absolute',
          inset: 0,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          lineHeight: 1,
        }}
      >
        {score !== null ? (
          <>
            <span
              style={{
                fontSize: 25,
                fontWeight: 700,
                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                color: isDark ? '#f4f4f5' : '#18181b',
                letterSpacing: '-0.5px',
              }}
            >
              {score}
            </span>
            <span
              style={{
                marginTop: 4,
                fontSize: 10,
                fontWeight: 600,
                color: isDark ? 'rgba(255,255,255,0.42)' : '#71717a',
                letterSpacing: '0.5px',
              }}
            >
              / 100
            </span>
          </>
        ) : (
          <span
            style={{
              fontSize: 12,
              fontWeight: 600,
              color: isDark ? 'rgba(255,255,255,0.45)' : '#71717a',
            }}
          >
            N/A
          </span>
        )}
      </div>
    </div>
  );
};

const CopyChip: React.FC<{
  value: string;
  label?: string;
  isDark: boolean;
}> = ({ value, label, isDark }) => {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);

  const handleCopy = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!navigator.clipboard) return;
    navigator.clipboard.writeText(value).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    });
  };

  return (
    <button
      type="button"
      onClick={handleCopy}
      className="ipbot-glass-copy-chip"
      title={copied ? t('common.copied', '已复制') : t('users.ipbot_copy_value', '复制 {{value}}', { value })}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 4,
        height: 22,
        padding: '0 8px',
        borderRadius: 6,
        fontSize: 11,
        fontWeight: 500,
        cursor: 'pointer',
        transition: 'all 0.18s ease',
        border: copied
          ? isDark
            ? '1px solid #f4f4f5'
            : '1px solid #18181b'
          : isDark
            ? '1px solid rgba(255, 255, 255, 0.14)'
            : '1px solid rgba(0, 0, 0, 0.10)',
        background: copied
          ? isDark
            ? '#f4f4f5'
            : '#18181b'
          : isDark
            ? 'rgba(255, 255, 255, 0.06)'
            : 'rgba(0, 0, 0, 0.04)',
        color: copied
          ? isDark
            ? '#09090b'
            : '#fafafa'
          : isDark
            ? '#e4e4e7'
            : '#3f3f46',
      }}
    >
      {copied ? <CheckOutlined style={{ fontSize: 11 }} /> : <CopyOutlined style={{ fontSize: 11 }} />}
      {label && <span>{copied ? t('common.copied', '已复制') : label}</span>}
    </button>
  );
};

const PRIVATE_REGION_LABELS = new Set([
  '本地回环',
  '内网地址',
  '链路本地',
  '内网/保留',
  '保留地址',
]);

const PRIVATE_REGION_I18N_KEY: Record<string, string> = {
  '本地回环': 'users.ipbot_private_loopback',
  '内网地址': 'users.ipbot_private_lan',
  '链路本地': 'users.ipbot_private_link_local',
  '内网/保留': 'users.ipbot_private_lan_reserved',
  '保留地址': 'users.ipbot_private_reserved',
};

const ZH_COUNTRY_TO_FLAG: Record<string, string> = (() => {
  const map: Record<string, string> = {};
  for (const item of Object.values(COUNTRY_META)) {
    if (!map[item.zh]) {
      map[item.zh] = item.flag;
    }
  }
  return map;
})();

interface IpbotInlineExtrasProps {
  ip: string;
  region?: string | null;
  loading?: boolean;
  onOpenDetail?: (ip: string) => void;
}

export const IpbotInlineExtras: React.FC<IpbotInlineExtrasProps> = ({
  ip,
  region,
  loading,
  onOpenDetail,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isDark = themeMode === 'dark';

  const savedLabel = (region || '').trim();
  const regionText = !savedLabel
    ? (loading ? t('users.ipbot_querying', '查询中...') : t('users.ipbot_unknown_region', '未知地区'))
    : savedLabel === '查询中...'
      ? t('users.ipbot_querying', '查询中...')
      : savedLabel === '未知地区'
        ? t('users.ipbot_unknown_region', '未知地区')
        : savedLabel === '待查询'
          ? t('users.ipbot_pending_query', '待查询')
          : PRIVATE_REGION_I18N_KEY[savedLabel]
            ? t(PRIVATE_REGION_I18N_KEY[savedLabel], savedLabel)
            : savedLabel;

  const isNonGeo =
    !savedLabel ||
    savedLabel === '查询中...' ||
    savedLabel === '未知地区' ||
    savedLabel === '待查询' ||
    PRIVATE_REGION_LABELS.has(savedLabel);

  const hasGeo = !isNonGeo;
  const headSegment = (savedLabel.split('·')[0] || '').trim();
  const resolvedFlag =
    ZH_COUNTRY_TO_FLAG[headSegment] ||
    COUNTRY_META[headSegment.toLowerCase()]?.flag ||
    '';
  const flagPrefix = hasGeo && resolvedFlag ? `${resolvedFlag} ` : '';

  return (
    <>
      <Tag
        color={hasGeo ? 'geekblue' : 'default'}
        style={{
          margin: 0,
          padding: '0 6px',
          fontSize: 11,
          lineHeight: '18px',
          borderRadius: 5,
          maxWidth: 160,
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
          verticalAlign: 'middle',
        }}
      >
        {flagPrefix}
        {regionText}
      </Tag>
      {onOpenDetail && <Button
        size="small"
        aria-label="IPBot"
        icon={<RadarChartOutlined style={{ fontSize: 12 }} />}
        style={{
          width: 20,
          minWidth: 20,
          height: 20,
          padding: 0,
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRadius: 5,
          verticalAlign: 'middle',
          color: isDark ? '#93c5fd' : '#2563eb',
          borderColor: isDark ? 'rgba(96, 165, 250, 0.32)' : 'rgba(37, 99, 235, 0.28)',
          background: isDark ? 'rgba(59, 130, 246, 0.10)' : 'rgba(37, 99, 235, 0.05)',
        }}
        onClick={(e) => {
          e.stopPropagation();
          onOpenDetail(ip);
        }}
      />}
    </>
  );
};

const IPBOT_MODAL_STATIC_CSS = `
  .ipbot-detail-modal-root .ant-modal-mask {
    -webkit-backdrop-filter: none !important;
    backdrop-filter: none !important;
  }
  .ipbot-detail-modal.ant-modal {
    padding: 0 !important;
    border-radius: 18px !important;
    overflow: hidden !important;
    background: rgba(24, 24, 27, 0.76) !important;
    -webkit-backdrop-filter: blur(24px) saturate(130%) !important;
    backdrop-filter: blur(24px) saturate(130%) !important;
    border: 1px solid rgba(255, 255, 255, 0.12) !important;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.08),
      0 24px 56px rgba(0, 0, 0, 0.52) !important;
  }
  [data-theme='light'] .ipbot-detail-modal.ant-modal {
    background: rgba(255, 255, 255, 0.80) !important;
    border: 1px solid rgba(24, 24, 27, 0.09) !important;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.72),
      0 24px 56px rgba(0, 0, 0, 0.14) !important;
  }
  @supports not ((backdrop-filter: blur(1px)) or (-webkit-backdrop-filter: blur(1px))) {
    .ipbot-detail-modal.ant-modal {
      background: rgba(24, 24, 27, 0.95) !important;
    }
    [data-theme='light'] .ipbot-detail-modal.ant-modal {
      background: rgba(255, 255, 255, 0.96) !important;
    }
  }
  .ipbot-detail-modal .ant-modal-container,
  .ipbot-detail-modal .ant-modal-content,
  .ipbot-detail-modal .ant-modal-body {
    padding: 0 !important;
    background: transparent !important;
    background-color: transparent !important;
    box-shadow: none !important;
    border: none !important;
  }
  .ipbot-glass-action-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid rgba(255, 255, 255, 0.11);
    background: rgba(255, 255, 255, 0.04);
    color: rgba(255, 255, 255, 0.62);
    font-size: 12px;
    font-weight: 500;
    line-height: 1;
    text-decoration: none;
    cursor: pointer;
    user-select: none;
    transition: background 0.16s ease, border-color 0.16s ease, color 0.16s ease, transform 0.12s ease;
  }
  .ipbot-glass-action-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.10);
    border-color: rgba(255, 255, 255, 0.22);
    color: #f4f4f5;
  }
  [data-theme='light'] .ipbot-glass-action-btn {
    border: 1px solid rgba(0, 0, 0, 0.09);
    background: rgba(0, 0, 0, 0.03);
    color: #52525b;
  }
  [data-theme='light'] .ipbot-glass-action-btn:hover:not(:disabled) {
    background: rgba(0, 0, 0, 0.065);
    border-color: rgba(0, 0, 0, 0.16);
    color: #18181b;
  }
  .ipbot-glass-action-btn:active:not(:disabled) {
    transform: scale(0.96);
  }
  .ipbot-glass-action-btn:disabled {
    opacity: 0.5;
    cursor: wait;
  }
  .ipbot-glass-copy-chip:hover {
    border-color: rgba(255, 255, 255, 0.22) !important;
  }
  [data-theme='light'] .ipbot-glass-copy-chip:hover {
    border-color: rgba(0, 0, 0, 0.16) !important;
  }
  .ipbot-glass-scroll::-webkit-scrollbar {
    width: 5px;
    height: 5px;
  }
  .ipbot-glass-scroll::-webkit-scrollbar-track {
    background: transparent;
  }
  .ipbot-glass-scroll::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.18);
    border-radius: 9999px;
  }
  .ipbot-glass-scroll::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.28);
  }
  [data-theme='light'] .ipbot-glass-scroll::-webkit-scrollbar-thumb {
    background: rgba(0, 0, 0, 0.15);
  }
  [data-theme='light'] .ipbot-glass-scroll::-webkit-scrollbar-thumb:hover {
    background: rgba(0, 0, 0, 0.26);
  }
`;

interface IpbotDetailModalProps {
  open: boolean;
  ip: string | null;
  info?: IpbotHealthInfo | null;
  loading: boolean;
  onClose: () => void;
  onRefresh: (ip: string) => void;
}

const IpbotDetailModal: React.FC<IpbotDetailModalProps> = ({
  open,
  ip,
  info,
  loading,
  onClose,
  onRefresh,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isDark = themeMode === 'dark';
  const isLight = !isDark;
  const [rawExpandedIp, setRawExpandedIp] = useState<string | null>(null);

  const isPrivate = Boolean(info?.is_private);
  const statusMeta = getStatusMeta(info?.status, isPrivate);
  const countryMeta = resolveCountryMeta(info?.country);
  const displayIp = info?.ip || ip || '';
  const isIpv6 = displayIp.includes(':');
  const rawExpanded = Boolean(displayIp && rawExpandedIp === displayIp);

  // 与右上角头像 Popover / 工作空间弹窗 (.custom-premium-popover) 同系黑白灰半透明色阶
  const mp = isLight
    ? {
        footerBg: 'rgba(0, 0, 0, 0.025)',
        divider: 'rgba(0, 0, 0, 0.06)',
        heroBg: 'rgba(0, 0, 0, 0.036)',
        heroBorder: 'rgba(0, 0, 0, 0.10)',
        heroInset: 'inset 0 1px 0 rgba(255, 255, 255, 0.65)',
        cardBg: 'rgba(0, 0, 0, 0.03)',
        cardSubtleBg: 'rgba(0, 0, 0, 0.018)',
        cardBorder: 'rgba(0, 0, 0, 0.08)',
        activeBg: 'rgba(0, 0, 0, 0.06)',
        activeBorder: 'rgba(24, 24, 27, 0.34)',
        iconBoxBg: 'rgba(0, 0, 0, 0.045)',
        iconBoxBorder: 'rgba(0, 0, 0, 0.08)',
        chipBg: 'rgba(0, 0, 0, 0.05)',
        chipBorder: 'rgba(0, 0, 0, 0.10)',
        strongChipBg: 'rgba(24, 24, 27, 0.07)',
        strongChipBorder: 'rgba(24, 24, 27, 0.20)',
        solidBg: '#18181b',
        solidBorder: '#18181b',
        solidText: '#fafafa',
        textPrimary: '#18181b',
        textSecondary: '#52525b',
        textMuted: '#71717a',
        codeWellBg: 'rgba(0, 0, 0, 0.04)',
        codeText: '#27272a',
      }
    : {
        footerBg: 'rgba(255, 255, 255, 0.02)',
        divider: 'rgba(255, 255, 255, 0.08)',
        heroBg: 'rgba(255, 255, 255, 0.048)',
        heroBorder: 'rgba(255, 255, 255, 0.13)',
        heroInset: 'inset 0 1px 0 rgba(255, 255, 255, 0.06)',
        cardBg: 'rgba(255, 255, 255, 0.04)',
        cardSubtleBg: 'rgba(255, 255, 255, 0.024)',
        cardBorder: 'rgba(255, 255, 255, 0.10)',
        activeBg: 'rgba(255, 255, 255, 0.09)',
        activeBorder: 'rgba(255, 255, 255, 0.36)',
        iconBoxBg: 'rgba(255, 255, 255, 0.06)',
        iconBoxBorder: 'rgba(255, 255, 255, 0.12)',
        chipBg: 'rgba(255, 255, 255, 0.07)',
        chipBorder: 'rgba(255, 255, 255, 0.14)',
        strongChipBg: 'rgba(255, 255, 255, 0.10)',
        strongChipBorder: 'rgba(255, 255, 255, 0.24)',
        solidBg: '#f4f4f5',
        solidBorder: '#f4f4f5',
        solidText: '#09090b',
        textPrimary: '#f4f4f5',
        textSecondary: 'rgba(255, 255, 255, 0.62)',
        textMuted: 'rgba(255, 255, 255, 0.42)',
        codeWellBg: 'rgba(0, 0, 0, 0.26)',
        codeText: '#d4d4d8',
      };

  const regionValue = (() => {
    const r = (info?.region || '').trim();
    const c = (info?.city || '').trim();
    if (r && c) {
      return r.toLowerCase() === c.toLowerCase() ? r : `${r} · ${c}`;
    }
    return r || c || null;
  })();

  const riskStats = (() => {
    const flags = info?.flags;
    if (!flags) return { hitCount: 0, unknownCount: 5 };
    let hitCount = 0;
    let unknownCount = 0;
    for (const item of RISK_SIGNAL_ITEMS) {
      const val = flags[item.key];
      if (val === true) hitCount += 1;
      else if (val === null || val === undefined) unknownCount += 1;
    }
    return { hitCount, unknownCount };
  })();

  const rawApiJson = info
    ? JSON.stringify(
        {
          ip: info.ip,
          checked_at: info.checked_at,
          score: info.score,
          status: info.status,
          country: info.country,
          region: info.region,
          city: info.city,
          isp: info.isp,
          asn: info.asn,
          flags: info.flags,
        },
        null,
        2,
      )
    : '';

  const statusPillStyle: React.CSSProperties =
    statusMeta.tone === 'solid'
      ? {
          background: mp.solidBg,
          border: `1px solid ${mp.solidBorder}`,
          color: mp.solidText,
        }
      : statusMeta.tone === 'strong'
        ? {
            background: mp.strongChipBg,
            border: `1px solid ${mp.strongChipBorder}`,
            color: mp.textPrimary,
          }
        : {
            background: mp.chipBg,
            border: `1px solid ${mp.chipBorder}`,
            color: mp.textSecondary,
          };

  return (
    <>
      <style>{IPBOT_MODAL_STATIC_CSS}</style>

      <Modal
        open={open}
        onCancel={onClose}
        footer={null}
        closable={false}
        centered
        width="min(680px, 94vw)"
        className="ipbot-detail-modal"
        rootClassName="ipbot-detail-modal-root"
        styles={{
          container: {
            padding: 0,
            background: 'transparent',
            boxShadow: 'none',
          },
          body: {
            padding: 0,
            background: 'transparent',
          },
        }}
      >
        <div
          style={{
            position: 'relative',
            color: mp.textPrimary,
            height: 'min(812px, 86vh)',
            display: 'flex',
            flexDirection: 'column',
          }}
        >
          {/* ── 顶栏 Command Bar（右上角同款毛玻璃极简黑白灰顶栏） ── */}
          <div
            style={{
              padding: '16px 20px 14px',
              flexShrink: 0,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 12,
              borderBottom: `1px solid ${mp.divider}`,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
              <div
                style={{
                  width: 36,
                  height: 36,
                  borderRadius: 10,
                  flexShrink: 0,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  background: mp.iconBoxBg,
                  border: `1px solid ${mp.iconBoxBorder}`,
                  color: mp.textPrimary,
                  fontSize: 17,
                }}
              >
                <RadarChartOutlined />
              </div>
              <div style={{ minWidth: 0 }}>
                <div
                  style={{
                    fontSize: 15.5,
                    fontWeight: 600,
                    lineHeight: 1.25,
                    color: mp.textPrimary,
                    letterSpacing: '-0.01em',
                  }}
                >
                  {t('users.ipbot_modal_title', 'IPBot 网络画像与威胁情报')}
                </div>
                <div style={{ fontSize: 11.5, color: mp.textMuted, marginTop: 2 }}>
                  IP Threat Intelligence & Autonomous System Telemetry
                </div>
              </div>
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
              {ip && (
                <>
                  <button
                    type="button"
                    className="ipbot-glass-action-btn"
                    disabled={loading}
                    onClick={() => onRefresh(ip)}
                  >
                    <ReloadOutlined spin={loading} style={{ fontSize: 12 }} />
                    <span>{t('common.refresh', '刷新')}</span>
                  </button>
                  <a
                    className="ipbot-glass-action-btn"
                    href="https://ipbot.net"
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    <ExportOutlined style={{ fontSize: 12 }} />
                    <span>ipbot.net</span>
                  </a>
                </>
              )}
              <button
                type="button"
                onClick={onClose}
                aria-label={t('common.close', '关闭')}
                className="ipbot-glass-action-btn"
                style={{
                  width: 28,
                  padding: 0,
                  marginLeft: 2,
                }}
              >
                <CloseOutlined style={{ fontSize: 12 }} />
              </button>
            </div>
          </div>

          {/* ── 主体固定高度内容区（加载态与详情态尺寸完全一致，仅切换内部内容） ── */}
          <div
            className="ipbot-glass-scroll"
            style={{
              padding: '16px 20px 18px',
              flex: 1,
              minHeight: 0,
              overflowY: 'auto',
              display: !info ? 'flex' : 'block',
              flexDirection: 'column',
              alignItems: !info ? 'center' : undefined,
              justifyContent: !info ? 'center' : undefined,
            }}
          >
            {loading && !info ? (
              <div
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  gap: 12,
                  textAlign: 'center',
                }}
              >
                <Spin size="large" />
                {displayIp && (
                  <span
                    style={{
                      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                      fontSize: 13,
                      fontWeight: 600,
                      color: mp.textPrimary,
                      padding: '2px 10px',
                      borderRadius: 6,
                      background: mp.chipBg,
                      border: `1px solid ${mp.chipBorder}`,
                    }}
                  >
                    {displayIp}
                  </span>
                )}
                <div style={{ fontSize: 12.5, color: mp.textSecondary }}>
                  {t('users.ipbot_loading_snapshot', '正在检索 IPBot 离线归属库与威胁情报快照...')}
                </div>
              </div>
            ) : info ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 13 }}>
                {/* ── 1. Hero Telemetry 主视觉横幅 ── */}
                <div
                  style={{
                    padding: '16px 18px',
                    borderRadius: 14,
                    background: mp.heroBg,
                    border: `1px solid ${mp.heroBorder}`,
                    boxShadow: mp.heroInset,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 16,
                    flexWrap: 'wrap',
                  }}
                >
                  <div style={{ flex: '1 1 320px', minWidth: 0 }}>
                    {/* 协议标签 + 黑白灰状态胶囊 */}
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                      <span
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          height: 20,
                          padding: '0 7px',
                          borderRadius: 5,
                          fontSize: 11,
                          fontWeight: 600,
                          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                          background: mp.chipBg,
                          border: `1px solid ${mp.chipBorder}`,
                          color: mp.textSecondary,
                        }}
                      >
                        {isIpv6 ? 'IPv6' : 'IPv4'}
                      </span>

                      <span
                        style={{
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 6,
                          height: 22,
                          padding: '0 9px',
                          borderRadius: 999,
                          fontSize: 11.5,
                          fontWeight: 600,
                          ...statusPillStyle,
                        }}
                      >
                        <span
                          style={{
                            width: 5.5,
                            height: 5.5,
                            borderRadius: '50%',
                            background: 'currentColor',
                            opacity: statusMeta.tone === 'muted' ? 0.65 : 0.95,
                          }}
                        />
                        {statusMeta.label} · {statusMeta.enLabel}
                      </span>

                      <span style={{ fontSize: 11, color: mp.textMuted }}>{statusMeta.rule}</span>
                    </div>

                    {/* 大字号单行 IP + 复制芯片 */}
                    <div
                      style={{
                        marginTop: 10,
                        display: 'flex',
                        alignItems: 'center',
                        gap: 10,
                        flexWrap: 'wrap',
                      }}
                    >
                      <span
                        style={{
                          fontSize: displayIp.length > 22 ? 16 : 22,
                          fontWeight: 700,
                          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                          color: mp.textPrimary,
                          letterSpacing: '0.3px',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {displayIp}
                      </span>
                      <CopyChip value={displayIp} label={t('users.ipbot_copy_ip', '复制 IP')} isDark={isDark} />
                    </div>

                    {/* 归属摘要与采样时间 */}
                    <div
                      style={{
                        marginTop: 10,
                        display: 'flex',
                        alignItems: 'center',
                        flexWrap: 'wrap',
                        gap: '4px 10px',
                        fontSize: 12.5,
                        color: mp.textSecondary,
                      }}
                    >
                      <span style={{ fontWeight: 500, color: mp.textPrimary }}>
                        {isPrivate ? '' : `${countryMeta.flag} `}
                        {info.region_label || t('users.ipbot_unknown_region', '未知地区')}
                      </span>
                      {info.isp && (
                        <>
                          <span style={{ opacity: 0.35 }}>|</span>
                          <span>{info.isp}</span>
                        </>
                      )}
                      {info.asn !== null && info.asn !== undefined && (
                        <>
                          <span style={{ opacity: 0.35 }}>|</span>
                          <span
                            style={{
                              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                              fontSize: 12,
                            }}
                          >
                            AS{info.asn}
                          </span>
                        </>
                      )}
                    </div>

                    <div style={{ marginTop: 5, fontSize: 11.5, color: mp.textMuted }}>
                      {t('users.ipbot_checked_at_prefix', '采样响应时间：')}
                      {info.checked_at ? formatApiDateTime(info.checked_at) : t('users.ipbot_local_instant_detect', '本地即时识别（无需外部采样）')}
                    </div>
                  </div>

                  {/* 右侧极简黑白灰环形仪表盘 / 私网徽章 */}
                  {!isPrivate ? (
                    <div
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'center',
                        gap: 4,
                        paddingLeft: 4,
                      }}
                    >
                      <ScoreRingGauge score={info.score} isDark={isDark} />
                      <span style={{ fontSize: 11, fontWeight: 500, color: mp.textMuted }}>
                        {t('users.ipbot_health_score', '健康度指数')}
                      </span>
                    </div>
                  ) : (
                    <div
                      style={{
                        padding: '12px 16px',
                        borderRadius: 12,
                        background: mp.cardBg,
                        border: `1px solid ${mp.cardBorder}`,
                        textAlign: 'center',
                      }}
                    >
                      <SafetyCertificateOutlined style={{ fontSize: 24, color: mp.textPrimary }} />
                      <div
                        style={{
                          marginTop: 4,
                          fontSize: 12,
                          fontWeight: 600,
                          color: mp.textSecondary,
                        }}
                      >
                        {t('users.ipbot_private_subnet_badge', '内网 / 保留网段')}
                      </div>
                    </div>
                  )}
                </div>

                {/* ── 异常或私网说明条 ── */}
                {(isPrivate || info.error) && (
                  <div
                    style={{
                      padding: '10px 14px',
                      borderRadius: 10,
                      fontSize: 12.5,
                      background: mp.cardBg,
                      border: `1px solid ${mp.cardBorder}`,
                      color: mp.textSecondary,
                    }}
                  >
                    {isPrivate
                      ? info.error ||
                        t('users.ipbot_private_subnet_desc', '该地址属于本地回环、局域网私有或 RFC 保留地址段，不参与公网威胁情报评分。')
                      : info.error}
                  </div>
                )}

                {/* ── 2. 地理与路由归属四宫格 Bento（统一黑白灰玻璃卡片） ── */}
                <div
                  style={{
                    display: 'grid',
                    gridTemplateColumns: 'repeat(auto-fit, minmax(240px, 1fr))',
                    gap: 9,
                  }}
                >
                  {/* 国家/地区 */}
                  <div
                    style={{
                      padding: '11px 14px',
                      borderRadius: 12,
                      background: mp.cardBg,
                      border: `1px solid ${mp.cardBorder}`,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 11,
                    }}
                  >
                    <div
                      style={{
                        width: 32,
                        height: 32,
                        borderRadius: 8,
                        flexShrink: 0,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        background: mp.iconBoxBg,
                        border: `1px solid ${mp.iconBoxBorder}`,
                        color: mp.textPrimary,
                        fontSize: 14,
                      }}
                    >
                      <GlobalOutlined />
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ fontSize: 11, color: mp.textMuted }}>{t('users.ipbot_country_label', '国家 / 地区 (Country)')}</div>
                      <div
                        style={{
                          marginTop: 2,
                          fontSize: 13.5,
                          fontWeight: 600,
                          color: mp.textPrimary,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {info.country ? (
                          <>
                            {countryMeta.flag} {countryMeta.zh}
                            {countryMeta.raw && countryMeta.raw !== countryMeta.zh && (
                              <span
                                style={{
                                  marginLeft: 6,
                                  fontSize: 11.5,
                                  fontWeight: 400,
                                  color: mp.textMuted,
                                }}
                              >
                                {countryMeta.raw}
                              </span>
                            )}
                          </>
                        ) : (
                          <span style={{ color: mp.textMuted, fontWeight: 400 }}>{t('users.ipbot_unknown', '未知')}</span>
                        )}
                      </div>
                    </div>
                  </div>

                  {/* 省州 / 城市 */}
                  <div
                    style={{
                      padding: '11px 14px',
                      borderRadius: 12,
                      background: mp.cardBg,
                      border: `1px solid ${mp.cardBorder}`,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 11,
                    }}
                  >
                    <div
                      style={{
                        width: 32,
                        height: 32,
                        borderRadius: 8,
                        flexShrink: 0,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        background: mp.iconBoxBg,
                        border: `1px solid ${mp.iconBoxBorder}`,
                        color: mp.textPrimary,
                        fontSize: 14,
                      }}
                    >
                      <EnvironmentOutlined />
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ fontSize: 11, color: mp.textMuted }}>{t('users.ipbot_region_city_label', '行政区划 / 城市 (Region & City)')}</div>
                      <div
                        style={{
                          marginTop: 2,
                          fontSize: 13.5,
                          fontWeight: 600,
                          color: mp.textPrimary,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {regionValue || <span style={{ color: mp.textMuted, fontWeight: 400 }}>{t('users.ipbot_unknown', '未知')}</span>}
                      </div>
                    </div>
                  </div>

                  {/* 运营商 ISP */}
                  <div
                    style={{
                      padding: '11px 14px',
                      borderRadius: 12,
                      background: mp.cardBg,
                      border: `1px solid ${mp.cardBorder}`,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 11,
                    }}
                  >
                    <div
                      style={{
                        width: 32,
                        height: 32,
                        borderRadius: 8,
                        flexShrink: 0,
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        background: mp.iconBoxBg,
                        border: `1px solid ${mp.iconBoxBorder}`,
                        color: mp.textPrimary,
                        fontSize: 14,
                      }}
                    >
                      <ApartmentOutlined />
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ fontSize: 11, color: mp.textMuted }}>{t('users.ipbot_isp_label', '所属运营商 / 机构 (ISP)')}</div>
                      <div
                        style={{
                          marginTop: 2,
                          fontSize: 13.5,
                          fontWeight: 600,
                          color: mp.textPrimary,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                        title={info.isp || undefined}
                      >
                        {info.isp || <span style={{ color: mp.textMuted, fontWeight: 400 }}>{t('users.ipbot_unknown', '未知')}</span>}
                      </div>
                    </div>
                  </div>

                  {/* 自治系统 ASN */}
                  <div
                    style={{
                      padding: '11px 14px',
                      borderRadius: 12,
                      background: mp.cardBg,
                      border: `1px solid ${mp.cardBorder}`,
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 11, minWidth: 0 }}>
                      <div
                        style={{
                          width: 32,
                          height: 32,
                          borderRadius: 8,
                          flexShrink: 0,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          background: mp.iconBoxBg,
                          border: `1px solid ${mp.iconBoxBorder}`,
                          color: mp.textPrimary,
                          fontSize: 14,
                        }}
                      >
                        <NodeIndexOutlined />
                      </div>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontSize: 11, color: mp.textMuted }}>{t('users.ipbot_asn_label', '自治系统号 (ASN)')}</div>
                        <div
                          style={{
                            marginTop: 2,
                            fontSize: 13.5,
                            fontWeight: 650,
                            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                            color: mp.textPrimary,
                          }}
                        >
                          {info.asn !== null && info.asn !== undefined ? (
                            `AS${info.asn}`
                          ) : (
                            <span style={{ color: mp.textMuted, fontWeight: 400, fontFamily: 'inherit' }}>
                              {t('users.ipbot_unknown', '未知')}
                            </span>
                          )}
                        </div>
                      </div>
                    </div>
                    {info.asn !== null && info.asn !== undefined && (
                      <CopyChip value={`AS${info.asn}`} isDark={isDark} />
                    )}
                  </div>
                </div>

                {/* ── 3. 网络接入属性（三栏黑白反色命中对比卡） ── */}
                {!isPrivate && (
                  <div>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        marginBottom: 8,
                      }}
                    >
                      <span style={{ fontSize: 12.5, fontWeight: 600, color: mp.textPrimary }}>
                        {t('users.ipbot_network_attrs_title', '网络接入属性')}
                      </span>
                      <span style={{ fontSize: 11, color: mp.textMuted }}>
                        {t('users.ipbot_network_attrs_subtitle', '识别出口所属基础设施类型')}
                      </span>
                    </div>

                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: 'repeat(auto-fit, minmax(180px, 1fr))',
                        gap: 9,
                      }}
                    >
                      {NETWORK_TYPE_ITEMS.map((item) => {
                        const val = info.flags?.[item.key];
                        const active = val === true;
                        const isUnknown = val === null || val === undefined;

                        return (
                          <div
                            key={item.key}
                            style={{
                              padding: '11px 13px',
                              borderRadius: 12,
                              background: active ? mp.activeBg : mp.cardSubtleBg,
                              border: active
                                ? `1px solid ${mp.activeBorder}`
                                : isUnknown
                                  ? `1px dashed ${mp.cardBorder}`
                                  : `1px solid ${mp.cardBorder}`,
                              opacity: active ? 1 : 0.72,
                              transition: 'all 0.2s ease',
                            }}
                          >
                            <div
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 8,
                              }}
                            >
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 7,
                                  fontSize: 13,
                                  fontWeight: 600,
                                  color: mp.textPrimary,
                                }}
                              >
                                {item.icon}
                                <span>{t(item.titleKey, item.titleDefault)}</span>
                              </span>
                              <span
                                style={{
                                  fontSize: 11,
                                  fontWeight: active ? 600 : 500,
                                  lineHeight: '18px',
                                  padding: active ? '0 7px' : '0 2px',
                                  borderRadius: 5,
                                  background: active ? mp.solidBg : 'transparent',
                                  color: active ? mp.solidText : mp.textMuted,
                                }}
                              >
                                {active ? t('users.ipbot_flag_hit', '当前命中') : isUnknown ? t('users.ipbot_unknown', '未知') : t('users.ipbot_flag_miss', '未命中')}
                              </span>
                            </div>
                            <div style={{ marginTop: 4, fontSize: 11, color: mp.textMuted }}>
                              {t(item.descKey, item.descDefault)}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* ── 4. 风险与匿名代理检测矩阵（2+2+1 对称黑白灰布局） ── */}
                {!isPrivate && (
                  <div>
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        flexWrap: 'wrap',
                        gap: 8,
                        marginBottom: 8,
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <span style={{ fontSize: 12.5, fontWeight: 600, color: mp.textPrimary }}>
                          {t('users.ipbot_risk_matrix_title', '风险与匿名化检测')}
                        </span>
                        <span style={{ fontSize: 11, color: mp.textMuted }}>
                          {t('users.ipbot_unknown_not_safe', '未知不等于安全')}
                        </span>
                      </div>

                      {riskStats.hitCount > 0 ? (
                        <span
                          style={{
                            fontSize: 11,
                            fontWeight: 600,
                            padding: '2px 9px',
                            borderRadius: 999,
                            background: mp.solidBg,
                            border: `1px solid ${mp.solidBorder}`,
                            color: mp.solidText,
                          }}
                        >
                          {t('users.ipbot_risk_hits_badge', '⚠ 检出 {{count}} 项风险信号', { count: riskStats.hitCount })}
                        </span>
                      ) : riskStats.unknownCount === 0 ? (
                        <span
                          style={{
                            display: 'inline-flex',
                            alignItems: 'center',
                            gap: 4,
                            fontSize: 11,
                            fontWeight: 500,
                            padding: '2px 9px',
                            borderRadius: 999,
                            background: mp.chipBg,
                            border: `1px solid ${mp.chipBorder}`,
                            color: mp.textSecondary,
                          }}
                        >
                          <CheckOutlined style={{ fontSize: 10 }} />
                          {t('users.ipbot_risk_clean_badge', '5/5 项未检出异常信号')}
                        </span>
                      ) : (
                        <span
                          style={{
                            fontSize: 11,
                            fontWeight: 500,
                            padding: '2px 9px',
                            borderRadius: 999,
                            background: mp.cardBg,
                            border: `1px solid ${mp.cardBorder}`,
                            color: mp.textMuted,
                          }}
                        >
                          {t('users.ipbot_risk_unknown_badge', '含 {{count}} 项未知指标', { count: riskStats.unknownCount })}
                        </span>
                      )}
                    </div>

                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
                        gap: 8,
                      }}
                    >
                      {RISK_SIGNAL_ITEMS.map((item) => {
                        const val = info.flags?.[item.key];
                        const isHit = val === true;
                        const isClean = val === false;

                        return (
                          <div
                            key={item.key}
                            style={{
                              gridColumn: item.fullSpan ? '1 / -1' : undefined,
                              padding: '10px 13px',
                              borderRadius: 11,
                              background: isHit ? mp.activeBg : mp.cardBg,
                              border: isHit
                                ? `1px solid ${mp.activeBorder}`
                                : `1px solid ${mp.cardBorder}`,
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              gap: 10,
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                              <span
                                style={{
                                  width: 28,
                                  height: 28,
                                  borderRadius: 7,
                                  flexShrink: 0,
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  justifyContent: 'center',
                                  fontSize: 13,
                                  background: isHit ? mp.solidBg : mp.iconBoxBg,
                                  border: `1px solid ${isHit ? mp.solidBorder : mp.iconBoxBorder}`,
                                  color: isHit ? mp.solidText : mp.textSecondary,
                                }}
                              >
                                {item.icon}
                              </span>
                              <div style={{ minWidth: 0 }}>
                                <div
                                  style={{
                                    fontSize: 12.5,
                                    fontWeight: 600,
                                    color: mp.textPrimary,
                                    whiteSpace: 'nowrap',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                  }}
                                >
                                  {t(item.titleKey, item.titleDefault)}
                                  <span
                                    style={{
                                      marginLeft: 6,
                                      fontSize: 11,
                                      fontWeight: 400,
                                      color: mp.textMuted,
                                    }}
                                  >
                                    {item.en}
                                  </span>
                                </div>
                                <div
                                  style={{
                                    fontSize: 11,
                                    color: mp.textMuted,
                                    whiteSpace: 'nowrap',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                  }}
                                >
                                  {t(item.descKey, item.descDefault)}
                                </div>
                              </div>
                            </div>

                            <div style={{ flexShrink: 0 }}>
                              {isHit ? (
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    padding: '2px 8px',
                                    borderRadius: 6,
                                    fontSize: 11.5,
                                    fontWeight: 600,
                                    background: mp.solidBg,
                                    color: mp.solidText,
                                  }}
                                >
                                  <WarningFilled style={{ fontSize: 11 }} />
                                  {t('users.ipbot_risk_hit', '命中风险')}
                                </span>
                              ) : isClean ? (
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    fontSize: 11.5,
                                    fontWeight: 500,
                                    color: mp.textSecondary,
                                  }}
                                >
                                  <CheckOutlined style={{ fontSize: 11, color: mp.textMuted }} />
                                  {t('users.ipbot_risk_clean', '未检出')}
                                </span>
                              ) : (
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    fontSize: 11.5,
                                    color: mp.textMuted,
                                  }}
                                >
                                  <QuestionCircleOutlined style={{ fontSize: 12 }} />
                                  {t('users.ipbot_unknown', '未知')}
                                </span>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* ── 5. 可展开原始 JSON 报文抽屉 ── */}
                {!isPrivate && rawApiJson && (
                  <div
                    style={{
                      borderRadius: 11,
                      border: `1px solid ${mp.cardBorder}`,
                      background: mp.cardSubtleBg,
                      overflow: 'hidden',
                    }}
                  >
                    <div
                      onClick={() =>
                        setRawExpandedIp((prev) => (prev === displayIp ? null : displayIp))
                      }
                      style={{
                        padding: '8px 12px',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        cursor: 'pointer',
                        userSelect: 'none',
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: 8,
                          fontSize: 12,
                          color: mp.textSecondary,
                        }}
                      >
                        <RightOutlined
                          style={{
                            fontSize: 10,
                            transition: 'transform 0.2s ease',
                            transform: rawExpanded ? 'rotate(90deg)' : 'rotate(0deg)',
                          }}
                        />
                        <CodeOutlined style={{ fontSize: 12 }} />
                        <span>{t('users.ipbot_raw_json_title', 'API 原始响应报文 (GET /api/ip/health)')}</span>
                      </div>
                      {rawExpanded && <CopyChip value={rawApiJson} label={t('users.ipbot_copy_json', '复制 JSON')} isDark={isDark} />}
                    </div>

                    {rawExpanded && (
                      <pre
                        className="ipbot-glass-scroll"
                        style={{
                          margin: 0,
                          padding: '10px 14px',
                          borderTop: `1px solid ${mp.divider}`,
                          background: mp.codeWellBg,
                          color: mp.codeText,
                          fontSize: 11.5,
                          lineHeight: 1.55,
                          fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                          overflowX: 'auto',
                          maxHeight: 200,
                        }}
                      >
                        {rawApiJson}
                      </pre>
                    )}
                  </div>
                )}
              </div>
            ) : (
              <div style={{ textAlign: 'center', color: mp.textSecondary, fontSize: 13 }}>
                {t('users.ipbot_no_data', '暂未获取到该 IP 的详情数据')}
              </div>
            )}
          </div>

          {/* ── 弹窗底部毛玻璃隔离说明栏（对齐工作空间弹窗底栏） ── */}
          <div
            style={{
              padding: '11px 20px',
              flexShrink: 0,
              background: mp.footerBg,
              borderTop: `1px solid ${mp.divider}`,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 8,
              fontSize: 11.5,
              color: mp.textMuted,
            }}
          >
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <SafetyCertificateOutlined style={{ fontSize: 13 }} />
              {t('users.ipbot_footer_note', '数据源：ipbot.net 离线地理位置库与威胁情报快照 · 信誉分仅供风控辅助参考')}
            </span>
          </div>
        </div>
      </Modal>
    </>
  );
};

export default IpbotDetailModal;
