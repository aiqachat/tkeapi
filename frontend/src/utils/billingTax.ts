/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 */

export interface BillingTaxMeta {
  mode: 'included' | 'excluded';
  rate: number | null;
  included: boolean;
  label: string;
}

/** 根据含税状态与税率构造展示元信息（含税 / 不含税） */
export function buildBillingTaxMeta(
  mode?: string | null,
  rawRate?: number | string | null,
): BillingTaxMeta | null {
  if (mode !== 'included' && mode !== 'excluded') return null;
  const rateNum =
    rawRate !== undefined && rawRate !== null && rawRate !== ''
      ? Number(rawRate)
      : NaN;
  const rate = Number.isFinite(rateNum) ? Number(rateNum.toFixed(2)) : null;
  const rateText = rate !== null ? ` ${rate}%` : '';
  return {
    mode,
    rate,
    included: mode === 'included',
    label: `${mode === 'included' ? '含税' : '不含税'}${rateText}`,
  };
}

/** 解析计费规则 extended_config 中的 TAX 税率标注（含税 / 不含税） */
export function parseBillingTaxMeta(rawExt?: string | Record<string, unknown> | null): BillingTaxMeta | null {
  if (!rawExt) return null;
  try {
    const parsed = typeof rawExt === 'string' ? JSON.parse(rawExt) : rawExt;
    if (parsed) return buildBillingTaxMeta(parsed.tax_mode, parsed.tax_rate);
  } catch {}
  return null;
}
