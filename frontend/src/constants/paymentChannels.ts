/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from '../i18n';

/** 列表级支付渠道 ID（通联聚合为 allinpay，拉卡拉聚合为 lakala） */
type PaymentChannelId =
  | 'alipay'
  | 'wechat'
  | 'allinpay'
  | 'lakala'
  | 'antom'
  | 'artsapi_pay'
  | 'stripe'
  | 'anyway'
  | 'infini'
  | 'hyperbc';

/** 实际下单用的 payment_method（通联与拉卡拉子渠道拆分） */
export type PaymentMethodId =
  | 'alipay'
  | 'wechat'
  | 'allinpay_alipay'
  | 'allinpay_wechat'
  | 'lakala'
  | 'lakala_alipay'
  | 'lakala_wechat'
  | 'lakala_unionpay'
  | 'lakala_dcpay'
  | 'lakala_bestpay'
  | 'lakala_unioncard'
  | 'antom'
  | 'artsapi_pay'
  | 'stripe'
  | 'anyway'
  | 'infini'
  | 'hyperbc';

export interface PaymentChannelUiItem {
  id: PaymentChannelId | string;
  sort_order: number;
  enabled: boolean;
  display_name?: string | null;
  display_name_en?: string | null;
  subtitle?: string | null;
  subtitle_en?: string | null;
  logo_url?: string | null;
  amount_color?: 'red' | 'green' | null;
  /** 通联子渠道：微信 */
  allinpay_wechat_enabled?: boolean;
  /** 通联子渠道：支付宝 */
  allinpay_alipay_enabled?: boolean;
  /** 公开接口：已开启的通联子渠道 payment_method */
  allinpay_methods?: string[];
  /** 拉卡拉子渠道：微信 */
  lakala_wechat_enabled?: boolean;
  /** 拉卡拉子渠道：支付宝 */
  lakala_alipay_enabled?: boolean;
  /** 是否在用户充值弹窗中平级独立展示微信与支付宝子渠道卡片 */
  lakala_show_sub_channels?: boolean;
  /** 平级展示时是否仍显示拉卡拉本体。缺省显示 */
  lakala_show_parent?: boolean;
  /** Antom：充值弹窗是否按已勾选方式平级出卡片。下单仍是 antom + antom_method */
  antom_show_sub_channels?: boolean;
  /** 平级展示时是否仍显示 Antom 本体。缺省显示 */
  antom_show_parent?: boolean;
  /** 公开接口：已开启的拉卡拉子渠道 payment_method */
  lakala_methods?: string[];
  /** 拉卡拉聚合支付前端展示支持的官方渠道 Logo 列表（wechat, alipay, unionpay, dcpay, bestpay, unioncard） */
  lakala_supported_logos?: string[];
  /** 渠道收款币种（按顺序优先）；后台未勾选为 null，公开接口为生效列表 */
  currencies?: string[] | null;
  /** 公开接口：按默认货币下单时渠道实际收款币种 */
  pay_currency?: string;
  pay_currency_symbol?: string;
  /** 公开接口：1 默认货币 = pay_rate 收款币种（跨币种时已含加价） */
  pay_rate?: number;
  /** 公开接口：收款币种最小单位小数位 */
  pay_decimals?: number;
  /** 开启后使用本渠道最小/最大充值，关闭则沿用全局通用充值设置 */
  recharge_limit_enabled?: boolean;
  /** 渠道最小充值（默认货币）。0 表示不限制，仅单独开启时生效 */
  min_recharge_amount?: number;
  /** 渠道最大充值（默认货币）。0 表示不限制，仅单独开启时生效 */
  max_recharge_amount?: number;
  /** 后台：钱包充值是否加收手续费 */
  fee_enabled?: boolean;
  /** 手续费百分比（3 表示 3%）；公开接口仅在开启且大于 0 时下发 */
  fee_percent?: number;
  /** 是否作为备用渠道（其它渠道故障自动下线时可自动唤醒接管） */
  is_backup?: boolean;
  /** 是否开启异常自动下线（连续触发真实网关故障达阈值时自动下线并唤醒备用渠道） */
  auto_offline_enabled?: boolean;
  /** 当前是否处于因故障被自动下线的状态 */
  fault_offline?: boolean;
}

export interface PaymentFailoverPolicy {
  id: string;
  name: string;
  enabled: boolean;
  auto_offline_channels: string[];
  backup_channels: string[];
}

export interface PaymentChannelFaultLog {
  id: string;
  created_at: string | number;
  channel_id: string;
  channel_name?: string;
  payment_method: string;
  out_trade_no: string;
  amount_display: string;
  user_id?: string | null;
  fault_level: 'fatal' | 'transient' | string;
  /** 当前连续失败进度（如 "1/2"、"3/5"） */
  progress: string;
  /** 执行动作："recorded" | "auto_offline" | "retained_no_backup" */
  action: 'recorded' | 'auto_offline' | 'retained_no_backup' | string;
  activated_backups: string[];
  error_message: string;
}

export interface PaymentChannelFaultState {
  fault_offline: boolean;
  fault_offline_at?: string | null;
  fault_reason?: string | null;
  fault_rule?: string | null;
  alert_dismissed?: boolean;
  activated_backups?: string[];
  consecutive_failures?: number;
  consecutive_fatal_failures?: number;
  logs: PaymentChannelFaultLog[];
}

export interface PaymentChannelDefaultMeta {
  id: PaymentChannelId;
  /** 系统默认中文名称（未自定义时使用） */
  defaultName: string;
  /** 系统默认英文名称（非中文站点语言使用） */
  defaultNameEn: string;
  /** 系统默认中文副标题/角标 */
  defaultSubtitle: string;
  /** 系统默认英文副标题/角标 */
  defaultSubtitleEn: string;
  /** 所属网关配置 key */
  gatewayKey:
    | 'payment_wechat'
    | 'payment_alipay'
    | 'payment_stripe'
    | 'payment_hyperbc'
    | 'payment_allinpay'
    | 'payment_lakala'
    | 'payment_anyway'
    | 'payment_infini'
    | 'payment_antom'
    | 'payment_artsapi_pay';
  /** 默认排序，越大越靠前 */
  defaultSort: number;
  accent: string;
}

/** 内置渠道目录（与后端 payment_channel_catalog 保持一致） */
const PAYMENT_CHANNEL_CATALOG: PaymentChannelDefaultMeta[] = [
  { id: 'alipay', defaultName: '支付宝', defaultNameEn: 'Alipay', defaultSubtitle: '快捷', defaultSubtitleEn: 'code pay', gatewayKey: 'payment_alipay', defaultSort: 70, accent: '#1677ff' },
  { id: 'wechat', defaultName: '微信支付', defaultNameEn: 'WeChat Pay', defaultSubtitle: '快捷', defaultSubtitleEn: 'code pay', gatewayKey: 'payment_wechat', defaultSort: 60, accent: '#07c160' },
  { id: 'allinpay', defaultName: '通联支付', defaultNameEn: 'Allinpay', defaultSubtitle: '微信/支付宝/信用卡', defaultSubtitleEn: 'wechat/alipay', gatewayKey: 'payment_allinpay', defaultSort: 50, accent: '#1677ff' },
  { id: 'lakala', defaultName: '拉卡拉支付', defaultNameEn: 'Lakala Pay', defaultSubtitle: '微信/支付宝', defaultSubtitleEn: 'WeChat/Alipay', gatewayKey: 'payment_lakala', defaultSort: 45, accent: '#3b82f6' },
  { id: 'artsapi_pay', defaultName: 'ArtsAPI 支付', defaultNameEn: 'ArtsAPI Pay', defaultSubtitle: 'ArtsAPI 收银台', defaultSubtitleEn: 'ArtsAPI Checkout', gatewayKey: 'payment_artsapi_pay', defaultSort: 34, accent: '#154f86' },
  { id: 'antom', defaultName: 'Antom 全球支付', defaultNameEn: 'Antom Pay', defaultSubtitle: '信用卡/全球钱包', defaultSubtitleEn: 'Cards/Wallets', gatewayKey: 'payment_antom', defaultSort: 35, accent: '#002b49' },
  { id: 'stripe', defaultName: 'Stripe 信用卡', defaultNameEn: 'Stripe Card', defaultSubtitle: '银行卡/支付宝', defaultSubtitleEn: 'Cards/Alipay', gatewayKey: 'payment_stripe', defaultSort: 30, accent: '#635bff' },
  { id: 'anyway', defaultName: 'Anyway 银行卡', defaultNameEn: 'Anyway Card', defaultSubtitle: '银行卡/Apple Pay', defaultSubtitleEn: 'Cards/Wallets', gatewayKey: 'payment_anyway', defaultSort: 20, accent: '#0f766e' },
  { id: 'infini', defaultName: 'Infini', defaultNameEn: 'Infini', defaultSubtitle: '托管收银台', defaultSubtitleEn: 'Hosted checkout', gatewayKey: 'payment_infini', defaultSort: 15, accent: '#0f766e' },
  { id: 'hyperbc', defaultName: 'HyperBC', defaultNameEn: 'HyperBC', defaultSubtitle: 'Web3', defaultSubtitleEn: 'Web3', gatewayKey: 'payment_hyperbc', defaultSort: 10, accent: '#8b5cf6' },
];

/**
 * 拉卡拉官方 CCSS 聚合收银台真实支持的支付方式定义（绝非虚构，严格对齐拉卡拉官方开放平台 CCSS 规范）
 */
export interface LakalaOfficialPayMode {
  key: string;
  label: string;
  labelEn: string;
  code: string;
  accent: string;
  description: string;
}

export const LAKALA_OFFICIAL_PAY_MODES: LakalaOfficialPayMode[] = [
  {
    key: 'wechat',
    get label() { return i18n.t('recharge.channel_wechat_name', '微信支付'); },
    labelEn: 'WeChat Pay',
    code: 'WECHAT',
    accent: '#07c160',
    get description() { return i18n.t('recharge.lakala_mode_wechat_desc', '微信扫码与 Native 快捷支付'); },
  },
  {
    key: 'alipay',
    get label() { return i18n.t('recharge.channel_alipay_name', '支付宝'); },
    labelEn: 'Alipay',
    code: 'ALIPAY',
    accent: '#1677ff',
    get description() { return i18n.t('recharge.lakala_mode_alipay_desc', '支付宝扫码与手机端支付'); },
  },
  {
    key: 'unionpay',
    get label() { return i18n.t('recharge.lakala_mode_unionpay_label', '云闪付'); },
    labelEn: 'UnionPay App',
    code: 'UNION',
    accent: '#dc2626',
    get description() { return i18n.t('recharge.lakala_mode_unionpay_desc', '中国银联云闪付 APP 扫码'); },
  },
  {
    key: 'dcpay',
    get label() { return i18n.t('recharge.lakala_mode_dcpay_label', '数字人民币'); },
    labelEn: 'Digital RMB (e-CNY)',
    code: 'DCPAY',
    accent: '#e11d48',
    get description() { return i18n.t('recharge.lakala_mode_dcpay_desc', '央行数字货币 e-CNY 扫码'); },
  },
  {
    key: 'bestpay',
    get label() { return i18n.t('recharge.lakala_mode_bestpay_label', '翼支付'); },
    labelEn: 'BestPay',
    code: 'BESTPAY',
    accent: '#ea580c',
    get description() { return i18n.t('recharge.lakala_mode_bestpay_desc', '中国电信翼支付钱包扫码'); },
  },
  {
    key: 'unioncard',
    get label() { return i18n.t('recharge.lakala_mode_unioncard_label', '银联卡/快捷支付'); },
    labelEn: 'Bank Card / UnionPay',
    code: 'UPCARD',
    accent: '#0284c7',
    get description() { return i18n.t('recharge.lakala_mode_unioncard_desc', '银联借记卡/信用卡快捷支付'); },
  },
];

export const DEFAULT_LAKALA_SUPPORTED_LOGOS = ['wechat', 'alipay'];

/** 支付方式列表里的渠道本体。不进真实下单方式，只决定平级展示时要不要留主卡片。 */
export const PAY_CHANNEL_SELF = '__self__';

export function getLakalaSupportedLogos(item?: PaymentChannelUiItem | null): string[] {
  const raw = Array.isArray(item?.lakala_supported_logos) && item!.lakala_supported_logos.length > 0
    ? item!.lakala_supported_logos
    : DEFAULT_LAKALA_SUPPORTED_LOGOS;
  return raw.filter((key) => key && key !== PAY_CHANNEL_SELF);
}

/** 没有单独保存过展示顺序时，沿用渠道排序，子卡片紧跟所属渠道。 */
export function orderByDisplayKeys<T extends { key: string }>(items: T[], order: string[] | undefined | null): T[] {
  if (!order || order.length === 0) return items;
  const rank = new Map(order.map((key, index) => [key, index]));
  return items
    .map((item, index) => ({ item, index, rank: rank.get(item.key) }))
    .sort((a, b) => (a.rank ?? order.length + a.index) - (b.rank ?? order.length + b.index))
    .map((row) => row.item);
}

export const getChannelMeta = (id: string): PaymentChannelDefaultMeta | undefined =>
  PAYMENT_CHANNEL_CATALOG.find((c) => c.id === id);

const isZhLocale = (lang?: string): boolean => {
  const current = lang || i18n.language || (typeof window !== 'undefined' ? localStorage.getItem('i18nextLng') : '') || 'zh';
  return current.toLowerCase().startsWith('zh');
};

export const resolveChannelName = (item: Pick<PaymentChannelUiItem, 'id' | 'display_name' | 'display_name_en'>, lang?: string): string => {
  const meta = getChannelMeta(item.id);
  if (isZhLocale(lang)) {
    const custom = (item.display_name || '').trim();
    if (custom) return custom;
    return i18n.t(`recharge.channel_${item.id}_name`, { defaultValue: meta?.defaultName || item.id });
  }
  const customEn = (item.display_name_en || '').trim();
  if (customEn) return customEn;
  return i18n.t(`recharge.channel_${item.id}_name`, { defaultValue: meta?.defaultNameEn || meta?.defaultName || item.id });
};

export const artsPaymentLabel = (channel?: string | null, withBalance = false): string => {
  const label = `ArtsAPI · ${resolveChannelName({ id: channel || 'antom' })}`;
  return withBalance ? `${i18n.t('orders.pay_method_balance')} + ${label}` : label;
};

export const resolveChannelSubtitle = (item: PaymentChannelUiItem, lang?: string): string => {
  const meta = getChannelMeta(item.id);
  if (isZhLocale(lang)) {
    const custom = (item.subtitle || '').trim();
    if (custom) return custom;
    return i18n.t(`recharge.channel_${item.id}_subtitle`, { defaultValue: meta?.defaultSubtitle || '' });
  }
  const customEn = (item.subtitle_en || '').trim();
  if (customEn) return customEn;
  return i18n.t(`recharge.channel_${item.id}_subtitle`, { defaultValue: meta?.defaultSubtitleEn || '' });
};

export const getAllinpayMethods = (item: PaymentChannelUiItem): PaymentMethodId[] => {
  // 公开接口若带了 allinpay_methods（含空数组），以它为准，避免回退成「双开」
  if (Array.isArray(item.allinpay_methods)) {
    return item.allinpay_methods.filter(
      (m): m is PaymentMethodId => m === 'allinpay_wechat' || m === 'allinpay_alipay',
    );
  }
  const methods: PaymentMethodId[] = [];
  if (item.allinpay_wechat_enabled !== false) methods.push('allinpay_wechat');
  if (item.allinpay_alipay_enabled !== false) methods.push('allinpay_alipay');
  return methods;
};

export const getLakalaMethods = (item: PaymentChannelUiItem): PaymentMethodId[] => {
  if (Array.isArray(item.lakala_methods) && item.lakala_methods.length > 0) {
    return item.lakala_methods as PaymentMethodId[];
  }
  const logos = getLakalaSupportedLogos(item);
  const methods: PaymentMethodId[] = [];
  logos.forEach((key) => {
    methods.push(`lakala_${key}` as PaymentMethodId);
  });
  return methods;
};

export const mergeChannelList = (
  saved?: PaymentChannelUiItem[] | null,
): PaymentChannelUiItem[] => {
  const raw = saved || [];
  const byId = new Map(raw.map((c) => [c.id, c]));

  // 兼容旧版拆分渠道
  const legacyWechat = byId.get('allinpay_wechat');
  const legacyAlipay = byId.get('allinpay_alipay');
  if (!byId.has('allinpay') && (legacyWechat || legacyAlipay)) {
    byId.set('allinpay', {
      id: 'allinpay',
      sort_order: Math.max(legacyWechat?.sort_order || 0, legacyAlipay?.sort_order || 0, 50),
      enabled: !!(legacyWechat?.enabled || legacyAlipay?.enabled),
      display_name: legacyWechat?.display_name || legacyAlipay?.display_name || null,
      display_name_en: legacyWechat?.display_name_en || legacyAlipay?.display_name_en || null,
      subtitle: legacyWechat?.subtitle || legacyAlipay?.subtitle || null,
      subtitle_en: legacyWechat?.subtitle_en || legacyAlipay?.subtitle_en || null,
      logo_url: legacyWechat?.logo_url || legacyAlipay?.logo_url || null,
      allinpay_wechat_enabled: legacyWechat ? !!legacyWechat.enabled : true,
      allinpay_alipay_enabled: legacyAlipay ? !!legacyAlipay.enabled : true,
    });
  }

  return PAYMENT_CHANNEL_CATALOG.map((meta) => {
    const existing = byId.get(meta.id);
    if (existing) {
      const wechatOn = existing.allinpay_wechat_enabled !== false;
      const alipayOn = existing.allinpay_alipay_enabled !== false;
      const lakalaLogos = meta.id === 'lakala'
        ? (existing.lakala_supported_logos || DEFAULT_LAKALA_SUPPORTED_LOGOS)
        : undefined;
      return {
        id: meta.id,
        sort_order: existing.sort_order ?? meta.defaultSort,
        enabled: !!existing.enabled,
        display_name: existing.display_name ?? null,
        display_name_en: existing.display_name_en ?? null,
        subtitle: existing.subtitle ?? null,
        subtitle_en: existing.subtitle_en ?? null,
        logo_url: existing.logo_url ?? null,
        amount_color: existing.amount_color ?? 'red',
        allinpay_wechat_enabled: meta.id === 'allinpay' ? wechatOn : undefined,
        allinpay_alipay_enabled: meta.id === 'allinpay' ? alipayOn : undefined,
        lakala_wechat_enabled: meta.id === 'lakala' ? lakalaLogos?.includes('wechat') : undefined,
        lakala_alipay_enabled: meta.id === 'lakala' ? lakalaLogos?.includes('alipay') : undefined,
        lakala_show_sub_channels: meta.id === 'lakala' ? !!existing.lakala_show_sub_channels : undefined,
        lakala_show_parent: meta.id === 'lakala' ? existing.lakala_show_parent !== false : undefined,
        antom_show_sub_channels: meta.id === 'antom' ? !!existing.antom_show_sub_channels : undefined,
        antom_show_parent: meta.id === 'antom' ? existing.antom_show_parent !== false : undefined,
        lakala_supported_logos: lakalaLogos,
        currencies: existing.currencies ?? null,
        recharge_limit_enabled: !!existing.recharge_limit_enabled,
        min_recharge_amount: Number(existing.min_recharge_amount) || 0,
        max_recharge_amount: Number(existing.max_recharge_amount) || 0,
        fee_enabled: !!existing.fee_enabled,
        fee_percent: Number(existing.fee_percent) || 0,
        is_backup: !!existing.is_backup,
        auto_offline_enabled: !!existing.auto_offline_enabled,
        fault_offline: !existing.enabled && !!existing.fault_offline,
      };
    }
    return {
      id: meta.id,
      sort_order: meta.defaultSort,
      enabled: false,
      display_name: null,
      display_name_en: null,
      subtitle: null,
      subtitle_en: null,
      logo_url: null,
      ...(meta.id === 'allinpay'
        ? { allinpay_wechat_enabled: true, allinpay_alipay_enabled: true }
        : {}),
      ...(meta.id === 'lakala'
        ? { lakala_wechat_enabled: true, lakala_alipay_enabled: true, lakala_show_sub_channels: false, lakala_show_parent: true, lakala_supported_logos: DEFAULT_LAKALA_SUPPORTED_LOGOS }
        : {}),
      ...(meta.id === 'antom' ? { antom_show_sub_channels: false, antom_show_parent: true } : {}),
      recharge_limit_enabled: false,
      min_recharge_amount: 0,
      max_recharge_amount: 0,
      fee_enabled: false,
      fee_percent: 0,
      is_backup: false,
      auto_offline_enabled: false,
      fault_offline: false,
    };
  }).sort((a, b) => (b.sort_order || 0) - (a.sort_order || 0) || a.id.localeCompare(b.id));
};
