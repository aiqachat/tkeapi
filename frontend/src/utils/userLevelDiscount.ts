/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export const DISC_SITE_FLOOR = 32;
export const MULTI_DISCOUNT_VALUES = [1, 2, 4, 8];

const DISC_V2_FLAG = 16;

/**
 * 解码用户等级折扣掩码（与后端 `relay::proxy::normalize_discount_mask` 保持同口径）：
 * - 包含第 5 项 `DISC_SITE_FLOOR (32)` 时强制单选互斥，仅返回 `32`；
 * - 其余 v2 掩码返回低 4 位组合；旧枚举 `0/1/2` 兼容映射为 `15/6/3`。
 */
export function decodeUserLevelDiscountMask(discountType?: number | null): number {
  const v = discountType ?? 0;
  if (v >= DISC_V2_FLAG) {
    return (v & DISC_SITE_FLOOR) !== 0 ? DISC_SITE_FLOOR : (v & 15);
  }
  return v === 1 ? 6 : v === 2 ? 3 : 15;
}

export function decodeDiscountOptions(discountType?: number | null): number[] {
  const mask = decodeUserLevelDiscountMask(discountType);
  if (mask === DISC_SITE_FLOOR) {
    return [DISC_SITE_FLOOR];
  }
  return MULTI_DISCOUNT_VALUES.filter((bit) => (mask & bit) !== 0);
}

export function encodeDiscountOptions(selected?: number[]): number {
  if ((selected || []).includes(DISC_SITE_FLOOR)) {
    return DISC_V2_FLAG | DISC_SITE_FLOOR;
  }
  const mask = (selected || []).reduce((acc, bit) => acc | (bit & 15), 0);
  return DISC_V2_FLAG | mask;
}
