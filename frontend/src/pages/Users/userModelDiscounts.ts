import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import timezone from 'dayjs/plugin/timezone';
import { formatWallClock } from '../../utils/timedisplay';
import { sortResolutionKeys, wallDateTimeString } from '../Models/discountSchedule';

dayjs.extend(utc);
dayjs.extend(timezone);

export interface UserModelDiscountConfig {
  /** 通用单折扣倍率 */
  discount?: number | null;
  /** 聊天模型是否单独设置缓存读取折扣 */
  use_cache_read?: boolean;
  /** 聊天模型缓存读取单独折扣倍率（关闭时跟随通用折扣） */
  cache_read_discount?: number | null;
  /** Seedance 2 模型是否开启按分辨率分别设置折扣 */
  use_resolution?: boolean;
  /** Seedance 2 按分辨率折扣映射（key 小写，如 480p / 720p / 1080p） */
  resolution_discounts?: Record<string, number | null | undefined>;
  /** 到期时间（站点运营时区墙钟 `YYYY-MM-DD HH:mm:ss`），空串表示长期有效 */
  end_at?: string;
}

export type QuickExpiryPreset = '1d' | '7d' | '1m' | '3m' | '1y';

export const QUICK_EXPIRY_PRESETS: { key: QuickExpiryPreset; labelKey: string; defaultLabel: string }[] = [
  { key: '1d', labelKey: 'users.discount_expire_1d', defaultLabel: '1天' },
  { key: '7d', labelKey: 'users.discount_expire_7d', defaultLabel: '7天' },
  { key: '1m', labelKey: 'users.discount_expire_1m', defaultLabel: '1个月' },
  { key: '3m', labelKey: 'users.discount_expire_3m', defaultLabel: '3个月' },
  { key: '1y', labelKey: 'users.discount_expire_1y', defaultLabel: '1年' },
];

export function parseUserModelDiscounts(raw?: string | null): Record<string, UserModelDiscountConfig> {
  const out: Record<string, UserModelDiscountConfig> = {};
  if (!raw || !raw.trim()) return out;
  try {
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return out;
    for (const [k, v] of Object.entries(parsed)) {
      const mid = k.trim();
      if (!mid) continue;
      if (typeof v === 'number' && Number.isFinite(v) && v > 0) {
        out[mid] = { discount: v, use_cache_read: false, cache_read_discount: null, use_resolution: false, resolution_discounts: {}, end_at: '' };
      } else if (v && typeof v === 'object' && !Array.isArray(v)) {
        const obj = v as Record<string, unknown>;
        const rawDisc = obj.discount != null && obj.discount !== '' ? Number(obj.discount) : null;
        const discount = rawDisc != null && Number.isFinite(rawDisc) && rawDisc > 0 ? rawDisc : null;
        const rawCacheDisc = obj.cache_read_discount != null && obj.cache_read_discount !== '' ? Number(obj.cache_read_discount) : null;
        const cacheReadDiscount = rawCacheDisc != null && Number.isFinite(rawCacheDisc) && rawCacheDisc > 0 ? rawCacheDisc : null;
        const resMap: Record<string, number> = {};
        if (obj.resolution_discounts && typeof obj.resolution_discounts === 'object' && !Array.isArray(obj.resolution_discounts)) {
          for (const [rk, rv] of Object.entries(obj.resolution_discounts as Record<string, unknown>)) {
            const norm = rk.trim().toLowerCase();
            const num = Number(rv);
            if (norm && Number.isFinite(num) && num > 0) {
              resMap[norm] = num;
            }
          }
        }
        const hasRes = Object.keys(resMap).length > 0;
        const endAt = typeof obj.end_at === 'string' ? wallDateTimeString(obj.end_at) : '';
        if (discount != null || cacheReadDiscount != null || hasRes) {
          out[mid] = {
            discount,
            use_cache_read: cacheReadDiscount != null,
            cache_read_discount: cacheReadDiscount,
            use_resolution: hasRes,
            resolution_discounts: resMap,
            end_at: endAt,
          };
        }
      }
    }
  } catch {
    // ignore malformed json
  }
  return out;
}

function sameDiscountEntry(
  a: { discount?: number; cache_read_discount?: number; resolution_discounts?: Record<string, number>; end_at?: string },
  b?: UserModelDiscountConfig,
): boolean {
  if (!b) return false;
  const bEnd = b.end_at ? wallDateTimeString(b.end_at) : '';
  if ((a.end_at || '') !== bEnd) return false;
  const aDisc = a.discount ?? null;
  const bDisc = b.use_resolution ? null : (b.discount != null && Number.isFinite(Number(b.discount)) ? Number(b.discount) : null);
  if (aDisc !== bDisc) {
    if (aDisc == null || bDisc == null || Math.abs(aDisc - bDisc) > 1e-9) return false;
  }
  const aCr = a.cache_read_discount ?? null;
  const bCr = !b.use_resolution && b.use_cache_read && b.cache_read_discount != null && Number.isFinite(Number(b.cache_read_discount))
    ? Number(b.cache_read_discount)
    : null;
  if (aCr !== bCr) {
    if (aCr == null || bCr == null || Math.abs(aCr - bCr) > 1e-9) return false;
  }
  const aRes = a.resolution_discounts || {};
  const bRes: Record<string, number> = {};
  if (b.use_resolution) {
    for (const [k, v] of Object.entries(b.resolution_discounts || {})) {
      if (v != null && (v as unknown) !== '' && Number.isFinite(Number(v)) && Number(v) > 0) {
        bRes[k.trim().toLowerCase()] = Number(v);
      }
    }
  }
  const aKeys = Object.keys(aRes);
  const bKeys = Object.keys(bRes);
  if (aKeys.length !== bKeys.length) return false;
  return aKeys.every((k) => bRes[k] !== undefined && Math.abs(aRes[k] - bRes[k]) <= 1e-9);
}

export function packUserModelDiscounts(
  mids: string[],
  map: Record<string, UserModelDiscountConfig>,
  siteTz: string,
  prevSavedMap: Record<string, UserModelDiscountConfig> = {},
  getModelName?: (mid: string) => string,
): { json: string; error?: string } {
  const payload: Record<string, number | Record<string, unknown>> = {};
  const nowStr = formatWallClock(siteTz || 'Asia/Shanghai').slice(0, 19);
  for (const mid of mids) {
    const cfg = map[mid];
    if (!cfg) continue;
    const label = getModelName ? getModelName(mid) : mid;
    const endAt = cfg.end_at ? wallDateTimeString(cfg.end_at) : '';
    if (cfg.end_at && (!endAt || !/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/.test(endAt))) {
      return { json: '', error: `${label} 的折扣到期时间格式无效` };
    }
    if (cfg.use_resolution) {
      const cleanRes: Record<string, number> = {};
      for (const [rk, rv] of Object.entries(cfg.resolution_discounts || {})) {
        if (rv == null || (rv as unknown) === '') continue;
        const num = Number(rv);
        if (!Number.isFinite(num) || num <= 0 || num > 1000) {
          return { json: '', error: `${label}（${rk}）的折扣倍率必须大于 0 且不超过 1000` };
        }
        cleanRes[rk.trim().toLowerCase()] = num;
      }
      if (Object.keys(cleanRes).length === 0) {
        return { json: '', error: `${label} 已开启按分辨率折扣，请至少填写一个分辨率的折扣倍率` };
      }
      const unchanged = sameDiscountEntry({ resolution_discounts: cleanRes, end_at: endAt }, prevSavedMap[mid]);
      if (endAt && !unchanged && endAt <= nowStr) {
        return { json: '', error: `${label} 的折扣到期时间不得早于当前时间` };
      }
      const outObj: Record<string, unknown> = { resolution_discounts: cleanRes };
      if (endAt) outObj.end_at = endAt;
      payload[mid] = outObj;
    } else {
      const hasRegular = cfg.discount != null && (cfg.discount as unknown) !== '';
      let regNum: number | undefined;
      if (hasRegular) {
        const num = Number(cfg.discount);
        if (!Number.isFinite(num) || num <= 0 || num > 1000) {
          return { json: '', error: `${label} 的折扣倍率必须大于 0 且不超过 1000` };
        }
        regNum = num;
      }
      let cacheReadNum: number | undefined;
      if (cfg.use_cache_read) {
        if (cfg.cache_read_discount == null || (cfg.cache_read_discount as unknown) === '') {
          return { json: '', error: `${label} 已开启缓存读取单独折扣，请填写缓存读取折扣倍率` };
        }
        const crNum = Number(cfg.cache_read_discount);
        if (!Number.isFinite(crNum) || crNum <= 0 || crNum > 1000) {
          return { json: '', error: `${label} 的缓存读取折扣倍率必须大于 0 且不超过 1000` };
        }
        cacheReadNum = crNum;
      }
      if (regNum === undefined && cacheReadNum === undefined) {
        if (endAt) {
          return { json: '', error: `${label} 已设置到期时间，请先填写折扣倍率` };
        }
        continue;
      }
      const unchanged = sameDiscountEntry({ discount: regNum, cache_read_discount: cacheReadNum, end_at: endAt }, prevSavedMap[mid]);
      if (endAt && !unchanged && endAt <= nowStr) {
        return { json: '', error: `${label} 的折扣到期时间不得早于当前时间` };
      }
      if (regNum !== undefined && cacheReadNum === undefined && !endAt) {
        payload[mid] = regNum;
      } else {
        const outObj: Record<string, unknown> = {};
        if (regNum !== undefined) outObj.discount = regNum;
        if (cacheReadNum !== undefined) outObj.cache_read_discount = cacheReadNum;
        if (endAt) outObj.end_at = endAt;
        payload[mid] = outObj;
      }
    }
  }
  return {
    json: Object.keys(payload).length > 0 ? JSON.stringify(payload) : '',
  };
}

export function isUserDiscountExpired(endAt: string | undefined, siteTz: string): boolean {
  const trimmed = String(endAt || '').trim();
  if (!trimmed) return false;
  return formatWallClock(siteTz || 'Asia/Shanghai').slice(0, 19) >= trimmed;
}

export function formatShortEndAt(raw?: string | null): string {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return '';
  return trimmed.endsWith(':00') && trimmed.length === 19 ? trimmed.slice(0, 16) : trimmed;
}

export function currentSiteWallClock(siteTz: string): dayjs.Dayjs {
  const tz = (siteTz || 'Asia/Shanghai').trim();
  const now = dayjs();
  try {
    if (tz.startsWith('UTC') || /^[+-]\d/.test(tz)) {
      return now.utcOffset(tz.replace('UTC', ''));
    }
    return now.tz(tz);
  } catch {
    return now;
  }
}

export function computeQuickExpiryWallTime(siteTz: string, preset: QuickExpiryPreset): string {
  const base = currentSiteWallClock(siteTz);
  let target = base;
  switch (preset) {
    case '1d':
      target = base.add(1, 'day');
      break;
    case '7d':
      target = base.add(7, 'day');
      break;
    case '1m':
      target = base.add(1, 'month');
      break;
    case '3m':
      target = base.add(3, 'month');
      break;
    case '1y':
      target = base.add(1, 'year');
      break;
  }
  return wallDateTimeString(target);
}

const END_OF_DAY_SHOW_TIME = { defaultOpenValue: dayjs().hour(23).minute(59).second(59).millisecond(0) };

function intRange(end: number): number[] {
  return Array.from({ length: Math.max(0, end) }, (_, i) => i);
}

function wallDateKey(d: dayjs.Dayjs): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.year()}-${pad(d.month() + 1)}-${pad(d.date())}`;
}

/** 构造按站点运营时区禁选过去日期与时间的 DatePicker 属性（纯墙钟展示，绕开全局 timezoneInterceptor） */
export function buildUserDiscountEndPickerProps(
  siteTz: string,
  onChangeWallTime: (next: string) => void,
) {
  return {
    showNow: false,
    showTime: END_OF_DAY_SHOW_TIME,
    format: wallDateTimeString,
    disabledDate: (current: dayjs.Dayjs, info?: { type?: string }) => {
      const nowTz = currentSiteWallClock(siteTz);
      if (info?.type === 'decade') {
        return Math.floor(current.year() / 10) < Math.floor(nowTz.year() / 10);
      }
      if (info?.type === 'year') {
        return current.year() < nowTz.year();
      }
      if (info?.type === 'month') {
        return current.year() * 12 + current.month() < nowTz.year() * 12 + nowTz.month();
      }
      return wallDateKey(current) < wallDateKey(nowTz);
    },
    disabledTime: (current: dayjs.Dayjs | null) => {
      if (!current) return {};
      const nowTz = currentSiteWallClock(siteTz);
      const selDate = wallDateKey(current);
      const today = wallDateKey(nowTz);
      if (selDate < today) {
        return {
          disabledHours: () => intRange(24),
          disabledMinutes: () => intRange(60),
          disabledSeconds: () => intRange(60),
        };
      }
      if (selDate > today) return {};
      const nowH = nowTz.hour();
      const nowM = nowTz.minute();
      const nowS = nowTz.second();
      return {
        disabledHours: () => intRange(nowH),
        disabledMinutes: (h: number) => (h < nowH ? intRange(60) : h === nowH ? intRange(nowM) : []),
        disabledSeconds: (h: number, m: number) => (
          h < nowH || (h === nowH && m < nowM)
            ? intRange(60)
            : (h === nowH && m === nowM ? intRange(nowS + 1) : [])
        ),
      };
    },
    onChange: (val: dayjs.Dayjs | null) => {
      if (!val || !val.isValid()) {
        onChangeWallTime('');
        return;
      }
      const nowTz = currentSiteWallClock(siteTz);
      const selDate = wallDateKey(val);
      const today = wallDateKey(nowTz);
      if (selDate < today) {
        onChangeWallTime('');
        return;
      }
      if (selDate === today && wallDateTimeString(val) <= wallDateTimeString(nowTz)) {
        const endOfDay = val.hour(23).minute(59).second(59);
        const safe = wallDateTimeString(endOfDay) > wallDateTimeString(nowTz) ? endOfDay : endOfDay.add(1, 'day');
        onChangeWallTime(wallDateTimeString(safe));
        return;
      }
      onChangeWallTime(wallDateTimeString(val));
    },
  };
}

export function orderedResolutionEntries(resMap?: Record<string, number> | null): [string, number][] {
  if (!resMap || typeof resMap !== 'object') return [];
  return sortResolutionKeys(Object.keys(resMap))
    .map((k) => [k, Number(resMap[k])] as [string, number])
    .filter(([, v]) => Number.isFinite(v) && v > 0);
}
