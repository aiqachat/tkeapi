/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export function formatCreditMoney(symbol: string, value: number, signed = false) {
  const n = Number(value);
  const raw = Number.isFinite(n) ? n : 0;
  const safe = Math.abs(raw) < 0.005 ? 0 : raw;
  const text = `${symbol}${Math.abs(safe).toFixed(2)}`;
  if (!signed) return safe < 0 ? `-${text}` : text;
  if (safe > 0) return `+${text}`;
  if (safe < 0) return `-${text}`;
  return text;
}
