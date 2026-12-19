/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { AllSettings } from '../types';

/** 与后端 `services::fx_rates::CURRENCY_CATALOG` 一致的标准货币符号映射 */
const CURRENCY_SYMBOL_MAP: Record<string, string> = {
  CNY: '¥',
  RMB: '¥',
  HKD: 'HK$',
  TWD: 'NT$',
  USD: '$',
  GBP: '£',
  EUR: '€',
  JPY: 'JP¥',
  KRW: '₩',
  SGD: 'S$',
  AUD: 'A$',
  CAD: 'CA$',
  CHF: 'CHF',
  NZD: 'NZ$',
  MYR: 'RM',
  THB: '฿',
  VND: '₫',
  IDR: 'Rp',
  INR: '₹',
  AED: 'AED',
  SAR: '﷼',
  BRL: 'R$',
  MXN: 'MX$',
  RUB: '₽',
  TRY: '₺',
};

/** 按币种代码（或常见中文别名）解析标准货币符号，未识别返回空串 */
export function lookupCurrencySymbol(code?: string | null): string {
  const raw = (code || '').trim();
  if (!raw) return '';
  const upper = raw.toUpperCase();
  if (CURRENCY_SYMBOL_MAP[upper]) {
    return CURRENCY_SYMBOL_MAP[upper];
  }
  if (raw === '人民币' || raw === '元') return '¥';
  if (raw === '美元' || raw === '$') return '$';
  return '';
}

/** 读取本站默认货币配置（与后端 `default_currency_settings()` 的 CNY / ¥ 对齐） */
export function resolveSiteCurrency(settings?: AllSettings | null): {
  code: string;
  symbol: string;
  unit: string;
} {
  const code = (settings?.currency?.default_currency || 'CNY').trim().toUpperCase() || 'CNY';
  const symbol = (settings?.currency?.currency_symbol || '').trim() || lookupCurrencySymbol(code) || '¥';
  const unit = (settings?.currency?.currency_unit || '').trim() || code;
  return { code, symbol, unit };
}

/**
 * 统一解析展示用货币符号：
 * 1. 优先采用上游同步的显式符号；
 * 2. 次按上游币种代码查标准货币符号；
 * 3. 上游未提供货币单位时默认按本站货币符号为准。
 */
export function resolveCurrencySymbol(
  explicitSymbol?: string | null,
  currencyCode?: string | null,
  fallbackSiteSymbol?: string | null,
): string {
  const explicit = (explicitSymbol || '').trim();
  if (explicit) return explicit;
  const fromCode = lookupCurrencySymbol(currencyCode);
  if (fromCode) return fromCode;
  return (fallbackSiteSymbol || '').trim();
}
