import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Button, Col, DatePicker, Form, InputNumber, Radio, Row, Switch, Tag, TimePicker, Typography } from 'antd';
import { DeleteOutlined, PlusOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import timezone from 'dayjs/plugin/timezone';
import { formatWallClock } from '../../utils/timedisplay';
import TimeMultiplierChart from './TimeMultiplierChart';
import { convertScheduleSlots, convertWallDateTime, scheduleInputTzName, type ScheduleTzMode } from './scheduleTzConvert';
import { discountChartItems, getSeedance2Resolutions, wallDateTimeString, type DiscountSlotForm } from './discountSchedule';
import {
  ALL_WEEKDAYS,
  formatRate,
  formatWeekdayRange,
  isAllDayMultiplier,
  isAllWeekdays,
  isFreeTimeMultiplier,
  normalizeWeekdays,
  resolveTimeMultiplierAt,
} from '../../utils/timeMultipliers';

dayjs.extend(utc);
dayjs.extend(timezone);

const { Text } = Typography;

const WEEKDAY_CHIP_KEYS = [
  { v: 1, key: 'billing_rules.weekday_short_1', fallback: '一' },
  { v: 2, key: 'billing_rules.weekday_short_2', fallback: '二' },
  { v: 3, key: 'billing_rules.weekday_short_3', fallback: '三' },
  { v: 4, key: 'billing_rules.weekday_short_4', fallback: '四' },
  { v: 5, key: 'billing_rules.weekday_short_5', fallback: '五' },
  { v: 6, key: 'billing_rules.weekday_short_6', fallback: '六' },
  { v: 7, key: 'billing_rules.weekday_short_7', fallback: '日' },
];

const WeekdayPicker: React.FC<{
  value?: number[];
  onChange?: (v: number[]) => void;
}> = ({ value, onChange }) => {
  const { t } = useTranslation();
  const selected = normalizeWeekdays(value);
  const toggle = (day: number) => {
    const next = selected.includes(day)
      ? selected.filter((d) => d !== day)
      : [...selected, day].sort((a, b) => a - b);
    if (next.length === 0) return;
    onChange?.(next);
  };
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
      {WEEKDAY_CHIP_KEYS.map((chip) => {
        const checked = selected.includes(chip.v);
        return (
          <Button
            key={chip.v}
            size="small"
            type={checked ? 'primary' : 'default'}
            onClick={() => toggle(chip.v)}
            style={{ minWidth: 28, padding: '0 6px' }}
          >
            {t(chip.key, chip.fallback)}
          </Button>
        );
      })}
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([...ALL_WEEKDAYS])}>{t('rate_display.every_day', '每天')}</Button>
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([1, 2, 3, 4, 5])}>{t('billing_rules.workdays', '工作日')}</Button>
      <Button type="link" size="small" style={{ padding: '0 4px' }} onClick={() => onChange?.([6, 7])}>{t('billing_rules.weekends', '周末')}</Button>
    </div>
  );
};

function currentClock(defaultTz: string) {
  const now = dayjs();
  try {
    if (defaultTz.startsWith('UTC') || /^[+-]\d/.test(defaultTz)) {
      return now.utcOffset(defaultTz.replace('UTC', ''));
    }
    if (defaultTz) return now.tz(defaultTz);
  } catch {
    return now;
  }
  return now;
}

function discountRateText(rate: number, freeLabel: string): string {
  return isFreeTimeMultiplier(rate) ? freeLabel : formatRate(rate);
}

const FUTURE_SHOW_TIME = { defaultOpenValue: dayjs().hour(23).minute(59).second(59).millisecond(0) };

function intRange(end: number): number[] {
  return Array.from({ length: Math.max(0, end) }, (_, i) => i);
}

function wallDateKey(d: dayjs.Dayjs): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.year()}-${pad(d.month() + 1)}-${pad(d.date())}`;
}

/** 构造按所选时区墙钟禁选过去日期与时间的 DatePicker 属性（仅允许选择未来时刻） */
function buildFutureEndPickerProps(
  tz: string,
  fieldName: string,
  form: ReturnType<typeof Form.useFormInstance>,
) {
  return {
    showNow: false,
    showTime: FUTURE_SHOW_TIME,
    disabledDate: (current: dayjs.Dayjs, info?: { type?: string }) => {
      const nowTz = currentClock(tz);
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
      const nowTz = currentClock(tz);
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
      if (!val || !val.isValid()) return;
      const nowTz = currentClock(tz);
      const selDate = wallDateKey(val);
      const today = wallDateKey(nowTz);
      if (selDate < today) {
        form.setFieldValue(fieldName, null);
        return;
      }
      // 从已过期旧值点选「今天」时，Antd 会沿用旧时刻（如 00:00:00），自动顺延至今天 23:59:59 避免落入已过期时刻
      if (selDate === today && wallDateTimeString(val) <= wallDateTimeString(nowTz)) {
        const endOfDay = val.hour(23).minute(59).second(59);
        form.setFieldValue(
          fieldName,
          wallDateTimeString(endOfDay) > wallDateTimeString(nowTz) ? endOfDay : endOfDay.add(1, 'day'),
        );
      }
    },
  };
}

/** 秒级时钟文字：独立组件自刷新，不牵动父级编辑器重绘 */
const LiveClock: React.FC<{ tz: string }> = ({ tz }) => {
  const [, setTick] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setTick((n) => n + 1), 1000);
    return () => clearInterval(timer);
  }, []);
  return <>{formatWallClock(tz)}</>;
};

const DiscountRateInput: React.FC<{
  value?: number | null;
  onChange?: (value: number | null) => void;
  addonBefore?: React.ReactNode;
  placeholder?: string;
  min?: number;
}> = ({ value, onChange, addonBefore, placeholder, min = 0 }) => {
  const { t } = useTranslation();
  const [editing, setEditing] = useState(false);
  const freeLabel = t('rate_display.free', '免费');
  return (
    <InputNumber
      value={value ?? undefined}
      placeholder={placeholder}
      onChange={(next) => {
        if (next == null || (next as unknown) === '') {
          onChange?.(null);
          return;
        }
        const n = Number(next);
        onChange?.(Number.isFinite(n) ? n : null);
      }}
      min={min}
      precision={3}
      step={0.1}
      style={{ width: '100%' }}
      addonBefore={addonBefore}
      onFocus={() => setEditing(true)}
      onBlur={() => setEditing(false)}
      formatter={(raw, info) => {
        if (info?.userTyping) return info.input;
        if (raw == null || (raw as unknown) === '') return '';
        const n = Number(raw);
        if (isFreeTimeMultiplier(n)) return editing ? '0' : freeLabel;
        return String(raw);
      }}
      parser={(raw) => {
        const str = String(raw ?? '');
        if (str.includes('免费') || (freeLabel && str.includes(freeLabel))) return 0;
        const text = str.trim();
        if (text === '' || text === '.') return '' as unknown as number;
        const n = Number(text);
        return Number.isFinite(n) ? n : ('' as unknown as number);
      }}
    />
  );
};

const DiscountScheduleEditor: React.FC<{
  isLight: boolean;
  operationTz: string;
  adminTz: string;
  allBillingRules?: any[];
}> = ({ isLight, operationTz, adminTz, allBillingRules = [] }) => {
  const { t } = useTranslation();
  const freeLabel = t('rate_display.free', '免费');
  const form = Form.useFormInstance();
  const enabled = Form.useWatch('discount_schedule_enabled', form);
  const limitedEnabled = !!Form.useWatch('limited_discount_enabled', form);
  const limitedHasEnd = !!Form.useWatch('limited_discount_has_end', form);
  const limitedEndAt = Form.useWatch('limited_discount_end_at', form);
  const scheduleHasEnd = !!Form.useWatch('discount_schedule_has_end', form);
  const scheduleEndAt = Form.useWatch('discount_schedule_end_at', form);
  const billingRuleId = Form.useWatch('billing_rule_id', form);
  const siteOn = Form.useWatch('site_discount_enabled', form);
  const globalOn = Form.useWatch('global_discount_enabled', form);
  const inputTzMode = (Form.useWatch('discount_schedule_input_tz', form) || 'operation') as ScheduleTzMode;
  const limitedTzMode = (Form.useWatch('limited_discount_input_tz', form) || 'operation') as ScheduleTzMode;
  const rawSiteDiscount = Form.useWatch('site_discount', form);
  const siteFallback = rawSiteDiscount != null && rawSiteDiscount !== '' && Number.isFinite(Number(rawSiteDiscount)) && Number(rawSiteDiscount) > 0
    ? Number(rawSiteDiscount)
    : 1;
  const rawGlobalDiscount = Form.useWatch('global_discount', form);
  const globalFallback = rawGlobalDiscount != null && rawGlobalDiscount !== '' && Number.isFinite(Number(rawGlobalDiscount)) && Number(rawGlobalDiscount) > 0
    ? Number(rawGlobalDiscount)
    : 1;
  const rawLimitedSiteDiscount = Form.useWatch('limited_site_discount', form);
  const rawLimitedDiscountRate = Form.useWatch('limited_discount_rate', form);
  const rawLimitedResDiscounts = Form.useWatch('limited_resolution_discounts', form) as Record<string, number | null | undefined> | undefined;
  const rawLimitedResSiteDiscounts = Form.useWatch('limited_resolution_site_discounts', form) as Record<string, number | null | undefined> | undefined;
  const effectiveLimitedFloor = rawLimitedSiteDiscount != null
    && (rawLimitedSiteDiscount as unknown) !== ''
    && Number.isFinite(Number(rawLimitedSiteDiscount))
    && Number(rawLimitedSiteDiscount) >= 0
    ? Number(rawLimitedSiteDiscount)
    : siteFallback;
  const slots = (Form.useWatch('discount_slots', form) || []) as DiscountSlotForm[];
  const clockTz = scheduleInputTzName(inputTzMode, operationTz, adminTz);
  const limitedTz = scheduleInputTzName(limitedTzMode, operationTz, adminTz);
  const [, setTick] = useState(0);
  const now = currentClock(clockTz);

  const selectedBr = useMemo(
    () => allBillingRules.find((b: any) => b.id === billingRuleId),
    [allBillingRules, billingRuleId],
  );
  const isSeedance2 = selectedBr?.billing_rule === 'seedance2.0';

  const sd2Resolutions = useMemo(
    () => getSeedance2Resolutions(selectedBr),
    [selectedBr],
  );
  const sd2ResolutionsKey = sd2Resolutions.join(',');

  const resolveTierFloor = (resKey: string): number => {
    const raw = rawLimitedResSiteDiscounts?.[resKey];
    if (raw != null && (raw as unknown) !== '' && Number.isFinite(Number(raw)) && Number(raw) >= 0) {
      return Number(raw);
    }
    return siteFallback;
  };

  // 活动限价与未自定义的时段限价默认与上方 API 折扣限价保持同步：未填或与上一次 API 限价一致时跟随联动
  const hasSiteValue = rawSiteDiscount != null && rawSiteDiscount !== '' && Number.isFinite(Number(rawSiteDiscount)) && Number(rawSiteDiscount) > 0;
  const prevSiteFallbackRef = useRef<number | null>(hasSiteValue ? siteFallback : null);
  useEffect(() => {
    const prev = prevSiteFallbackRef.current;
    prevSiteFallbackRef.current = hasSiteValue ? siteFallback : null;
    if (!siteOn || !hasSiteValue) return;
    const shouldFollow = (val: unknown) => {
      if (val == null || val === '') return true;
      return prev !== null && Number.isFinite(Number(val)) && Math.abs(Number(val) - prev) <= 1e-9 && Math.abs(siteFallback - prev) > 1e-9;
    };
    if (shouldFollow(form.getFieldValue('limited_site_discount'))) {
      form.setFieldValue('limited_site_discount', siteFallback);
    }
    if (isSeedance2 && sd2Resolutions.length > 0) {
      const curResSites = (form.getFieldValue('limited_resolution_site_discounts') || {}) as Record<string, unknown>;
      let resSiteChanged = false;
      const nextResSites: Record<string, unknown> = { ...curResSites };
      sd2Resolutions.forEach((rk) => {
        if (shouldFollow(curResSites[rk])) {
          resSiteChanged = true;
          nextResSites[rk] = siteFallback;
        }
      });
      if (resSiteChanged) {
        form.setFieldValue('limited_resolution_site_discounts', nextResSites);
      }
    }
    const curSlots = form.getFieldValue('discount_slots');
    if (Array.isArray(curSlots) && curSlots.length > 0) {
      let changed = false;
      const nextSlots = curSlots.map((slot: DiscountSlotForm) => {
        if (slot && shouldFollow(slot.site_discount)) {
          changed = true;
          return { ...slot, site_discount: siteFallback };
        }
        return slot;
      });
      if (changed) {
        form.setFieldValue('discount_slots', nextSlots);
      }
    }
  }, [hasSiteValue, siteFallback, siteOn, isSeedance2, sd2ResolutionsKey, form]);

  const limitedBelowFloorItems = useMemo(() => {
    if (!globalOn || !limitedEnabled || !siteOn) return [] as { label: string; resKey?: string; rate: number; floor: number; isFallback?: boolean }[];
    const list: { label: string; resKey?: string; rate: number; floor: number; isFallback?: boolean }[] = [];
    if (isSeedance2) {
      sd2Resolutions.forEach((resKey) => {
        const tierFloor = resolveTierFloor(resKey);
        const raw = rawLimitedResDiscounts?.[resKey];
        if (raw != null && (raw as unknown) !== '') {
          const n = Number(raw);
          if (Number.isFinite(n) && n >= 0 && n < tierFloor - 1e-6) {
            list.push({ label: resKey, resKey, rate: n, floor: tierFloor });
          }
          return;
        }
        const rawFloor = rawLimitedResSiteDiscounts?.[resKey];
        if (rawFloor != null && (rawFloor as unknown) !== '' && globalFallback < tierFloor - 1e-6) {
          list.push({ label: resKey, resKey, rate: globalFallback, floor: tierFloor, isFallback: true });
        }
      });
    } else if (rawLimitedDiscountRate != null && (rawLimitedDiscountRate as unknown) !== '') {
      const n = Number(rawLimitedDiscountRate);
      if (Number.isFinite(n) && n >= 0 && n < effectiveLimitedFloor - 1e-6) {
        list.push({ label: t('models.limited_rate_addon', '活动折扣'), rate: n, floor: effectiveLimitedFloor });
      }
    }
    return list;
  }, [globalOn, limitedEnabled, siteOn, isSeedance2, sd2Resolutions, rawLimitedResDiscounts, rawLimitedResSiteDiscounts, rawLimitedDiscountRate, effectiveLimitedFloor, siteFallback, globalFallback, t]);
  const minBelowFloorRate = limitedBelowFloorItems.length > 0
    ? Math.min(...limitedBelowFloorItems.map((i) => i.rate))
    : null;

  useEffect(() => {
    // 时段命中/到期状态按 30 秒刷新即可；秒级时钟文字由 LiveClock 自行刷新，避免整块编辑器（含图表与时段表单）每秒重绘
    if (!globalOn) return;
    const timer = setInterval(() => setTick((n) => n + 1), 30_000);
    return () => clearInterval(timer);
  }, [globalOn]);

  const limNow = currentClock(limitedTz);
  const limitedEndStr = limitedHasEnd ? wallDateTimeString(limitedEndAt) : '';
  const isLimitedExpired = Boolean(
    limitedEnabled
    && limitedHasEnd
    && limitedEndStr
    && wallDateTimeString(limNow) >= limitedEndStr,
  );

  const weekday = now.day() === 0 ? 7 : now.day();
  const minutes = now.hour() * 60 + now.minute();
  const scheduleEndStr = scheduleHasEnd ? wallDateTimeString(scheduleEndAt) : '';
  const isScheduleExpired = Boolean(scheduleEndStr && wallDateTimeString(now) >= scheduleEndStr);
  const scheduleActive = !limitedEnabled && !!enabled;
  const scheduleLive = scheduleActive && !isScheduleExpired;
  const siteNow = scheduleLive && siteOn
    ? resolveTimeMultiplierAt(discountChartItems(slots, 'site_discount', siteFallback), false, weekday, minutes)
    : siteFallback;
  const globalNow = scheduleLive && globalOn
    ? resolveTimeMultiplierAt(discountChartItems(slots, 'global_discount', globalFallback), false, weekday, minutes)
    : globalFallback;

  return (
    <div style={{ display: globalOn ? 'block' : 'none' }}>
      {/* 高级设置 · 限时折扣 */}
      <div style={{
        marginBottom: 12,
        padding: 12,
        borderRadius: 8,
        border: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.08)',
        background: isLight ? 'rgba(114,46,209,0.03)' : 'rgba(114,46,209,0.07)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: limitedEnabled ? 10 : 0 }}>
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text strong>{t('models.adv_limited_discount_title', '高级设置 · 限时折扣')}</Text>
              <Tag color={isSeedance2 ? 'purple' : 'blue'} style={{ margin: 0, fontSize: 10.5, lineHeight: '16px', paddingInline: 5 }}>
                {isSeedance2 ? t('models.limited_mode_sd2', 'Seedance 2 按分辨率') : t('models.limited_mode_single', '通用单折扣')}
              </Tag>
              {limitedEnabled && (
                <Tag color={isLimitedExpired ? 'default' : 'success'} style={{ margin: 0, fontSize: 10.5, lineHeight: '16px', paddingInline: 5 }}>
                  {isLimitedExpired
                    ? t('models.discount_status_expired', '已到期 · 已恢复全站折扣倍率')
                    : (limitedHasEnd && limitedEndStr
                      ? t('models.discount_status_active_until', { end: limitedEndStr, defaultValue: `生效中 · 截止 ${limitedEndStr}` })
                      : t('models.discount_status_active_permanent', '长期生效中'))}
                </Tag>
              )}
            </div>
            <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 4 }}>
              {isSeedance2
                ? t('models.limited_desc_sd2', '按分辨率设置活动折扣；可设结束时间，到期自动恢复上方全站折扣倍率')
                : t('models.limited_desc_single', '设置活动折扣；可设结束时间，到期自动恢复上方全站折扣倍率')}
            </Text>
          </div>
          <Form.Item name="limited_discount_enabled" valuePropName="checked" initialValue={false} style={{ margin: 0 }}>
            <Switch
              size="small"
              checkedChildren={t('redemptions.switch_on', '开启')}
              unCheckedChildren={t('redemptions.switch_off', '关闭')}
              onChange={(checked) => {
                if (checked) {
                  form.setFieldValue('discount_schedule_enabled', false);
                  if (siteOn) {
                    if (isSeedance2) {
                      const curResSites = (form.getFieldValue('limited_resolution_site_discounts') || {}) as Record<string, unknown>;
                      const nextResSites: Record<string, unknown> = { ...curResSites };
                      sd2Resolutions.forEach((rk) => {
                        if (nextResSites[rk] == null || nextResSites[rk] === '') {
                          nextResSites[rk] = siteFallback;
                        }
                      });
                      form.setFieldValue('limited_resolution_site_discounts', nextResSites);
                    } else {
                      const curLimSite = form.getFieldValue('limited_site_discount');
                      if (curLimSite == null || curLimSite === '') {
                        form.setFieldValue('limited_site_discount', siteFallback);
                      }
                    }
                  }
                }
              }}
            />
          </Form.Item>
        </div>

        <div style={{ display: limitedEnabled ? 'block' : 'none' }}>
          {!isSeedance2 && (
            <Row gutter={[10, 10]}>
              <Col xs={24} sm={12} style={{ display: siteOn ? 'block' : 'none' }}>
                <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 4 }}>
                  {t('models.limited_site_label', { fallback: discountRateText(siteFallback, freeLabel), defaultValue: `活动限价（0 为免费，默认同步API折扣限价 ${discountRateText(siteFallback, freeLabel)}）` })}
                </Text>
                <Form.Item name="limited_site_discount" style={{ marginBottom: 0 }}>
                  <DiscountRateInput
                    addonBefore={t('models.limited_site_addon', '限价')}
                    placeholder={t('models.default_rate_placeholder', { val: discountRateText(siteFallback, freeLabel), defaultValue: `默认 ${discountRateText(siteFallback, freeLabel)}` })}
                  />
                </Form.Item>
              </Col>
              <Col xs={24} sm={12}>
                <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 4 }}>
                  {t('models.limited_rate_label', '活动折扣（0 为免费）')}
                </Text>
                <Form.Item
                  name="limited_discount_rate"
                  dependencies={['limited_discount_enabled', 'global_discount_enabled', 'site_discount_enabled', 'site_discount', 'limited_site_discount']}
                  help=""
                  style={{ marginBottom: 0 }}
                  rules={[{
                    validator: (_: any, value: number | null | undefined) => {
                      if (!globalOn || !limitedEnabled || !siteOn) return Promise.resolve();
                      if (value == null || (value as unknown) === '') return Promise.resolve();
                      const n = Number(value);
                      if (Number.isFinite(n) && n >= 0 && n < effectiveLimitedFloor - 1e-6) {
                        return Promise.reject(new Error(t('models.err_limited_rate_below_floor', {
                          rate: discountRateText(n, freeLabel),
                          floor: discountRateText(effectiveLimitedFloor, freeLabel),
                          defaultValue: `活动折扣 ${discountRateText(n, freeLabel)} 不能低于活动限价 ${discountRateText(effectiveLimitedFloor, freeLabel)}，请先调整`,
                        })));
                      }
                      return Promise.resolve();
                    },
                  }]}
                >
                  <DiscountRateInput addonBefore={t('models.limited_rate_addon', '折扣')} placeholder={t('models.limited_rate_placeholder', '输入活动折扣')} />
                </Form.Item>
              </Col>
            </Row>
          )}

          {isSeedance2 && (
            <div>
              {siteOn && (
                <div style={{ marginBottom: 10 }}>
                  <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 4 }}>
                    {t('models.limited_sd2_site_label', { fallback: discountRateText(siteFallback, freeLabel), defaultValue: `各分辨率活动限价（0 为免费，留空默认同步API折扣限价 ${discountRateText(siteFallback, freeLabel)}）` })}
                  </Text>
                  <Row gutter={[10, 8]}>
                    {sd2Resolutions.map((resKey) => (
                      <Col xs={24} sm={12} key={resKey}>
                        <Form.Item
                          name={['limited_resolution_site_discounts', resKey]}
                          style={{ marginBottom: 0 }}
                        >
                          <DiscountRateInput
                            addonBefore={resKey}
                            placeholder={t('models.default_rate_placeholder', { val: discountRateText(siteFallback, freeLabel), defaultValue: `默认 ${discountRateText(siteFallback, freeLabel)}` })}
                          />
                        </Form.Item>
                      </Col>
                    ))}
                  </Row>
                </div>
              )}
              <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 4 }}>
                {t('models.limited_sd2_rates_label', { fallback: discountRateText(globalFallback, freeLabel), defaultValue: `各分辨率活动折扣（0 为免费，留空沿用全站折扣倍率 ${discountRateText(globalFallback, freeLabel)}）` })}
              </Text>
              <Row gutter={[10, 8]}>
                {sd2Resolutions.map((resKey) => (
                  <Col xs={24} sm={12} key={resKey}>
                    <Form.Item
                      name={['limited_resolution_discounts', resKey]}
                      dependencies={['limited_discount_enabled', 'global_discount_enabled', 'site_discount_enabled', 'site_discount', ['limited_resolution_site_discounts', resKey]]}
                      help=""
                      style={{ marginBottom: 0 }}
                      rules={[{
                        validator: (_: any, value: number | null | undefined) => {
                          if (!globalOn || !limitedEnabled || !siteOn) return Promise.resolve();
                          if (value == null || (value as unknown) === '') return Promise.resolve();
                          const n = Number(value);
                          const tierFloor = resolveTierFloor(resKey);
                          if (Number.isFinite(n) && n >= 0 && n < tierFloor - 1e-6) {
                            return Promise.reject(new Error(t('models.err_limited_res_below_floor', {
                              res: resKey,
                              rate: discountRateText(n, freeLabel),
                              floor: discountRateText(tierFloor, freeLabel),
                              defaultValue: `分辨率 ${resKey} 的活动折扣 ${discountRateText(n, freeLabel)} 不能低于活动限价 ${discountRateText(tierFloor, freeLabel)}，请先调整`,
                            })));
                          }
                          return Promise.resolve();
                        },
                      }]}
                    >
                      <DiscountRateInput
                        addonBefore={resKey}
                        placeholder={t('models.default_rate_placeholder', { val: discountRateText(globalFallback, freeLabel), defaultValue: `默认 ${discountRateText(globalFallback, freeLabel)}` })}
                      />
                    </Form.Item>
                  </Col>
                ))}
              </Row>
            </div>
          )}

          {siteOn && limitedBelowFloorItems.length > 0 && minBelowFloorRate !== null && (
            <div style={{ marginTop: 6 }}>
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginBottom: 2 }}>
                {isSeedance2
                  ? t('models.err_limited_res_below_floor_inline', {
                    items: limitedBelowFloorItems
                      .map((i) => `${i.label} (${discountRateText(i.rate, freeLabel)} < ${t('models.limited_site_addon', '限价')} ${discountRateText(i.floor, freeLabel)})`)
                      .join('、'),
                    defaultValue: `${limitedBelowFloorItems.map((i) => `${i.label} (${discountRateText(i.rate, freeLabel)} < 限价 ${discountRateText(i.floor, freeLabel)})`).join('、')}，请先调整对应分辨率的活动限价或活动折扣后保存`,
                  })
                  : t('models.err_limited_below_floor_inline', {
                    items: limitedBelowFloorItems.map((i) => `${i.label} (${discountRateText(i.rate, freeLabel)})`).join('、'),
                    floor: discountRateText(effectiveLimitedFloor, freeLabel),
                    defaultValue: `${limitedBelowFloorItems.map((i) => `${i.label} (${discountRateText(i.rate, freeLabel)})`).join('、')} 低于活动限价 ${discountRateText(effectiveLimitedFloor, freeLabel)}，请先调整活动限价或活动折扣后保存`,
                  })}
              </div>
              <Button
                type="link"
                size="small"
                style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                onClick={() => {
                  if (isSeedance2) {
                    const curResSites = (form.getFieldValue('limited_resolution_site_discounts') || {}) as Record<string, unknown>;
                    const nextResSites: Record<string, unknown> = { ...curResSites };
                    limitedBelowFloorItems.forEach((item) => {
                      if (item.resKey) nextResSites[item.resKey] = item.rate;
                    });
                    form.setFieldValue('limited_resolution_site_discounts', nextResSites);
                  } else {
                    form.setFieldValue('limited_site_discount', minBelowFloorRate);
                  }
                  form.validateFields().catch(() => {});
                }}
              >
                {isSeedance2
                  ? t('models.sync_limited_res_site_discount_btn', '👉 点击将对应分辨率的「活动限价」同步对齐到活动折扣')
                  : t('models.sync_limited_site_discount_btn', {
                    val: discountRateText(minBelowFloorRate, freeLabel),
                    defaultValue: `👉 点击将「活动限价」同步设为 ${discountRateText(minBelowFloorRate, freeLabel)}`,
                  })}
              </Button>
            </div>
          )}

          {siteOn && limitedBelowFloorItems.length === 0 && (
            <Text type="secondary" style={{ fontSize: 11.5, display: 'block', marginTop: 6 }}>
              {t('models.limited_below_floor_hint', '活动折扣不能低于活动限价；如需更低折扣或免费，请先调整上方活动限价。')}
            </Text>
          )}

          <div
            style={{
              marginTop: 10,
              paddingTop: 10,
              borderTop: isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.1)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: limitedHasEnd ? 8 : 4 }}>
              <Text style={{ fontSize: 12 }}>{t('models.discount_validity_label', '折扣有效期')}</Text>
              <Form.Item name="limited_discount_has_end" initialValue={false} style={{ margin: 0 }}>
                <Radio.Group size="small" buttonStyle="solid">
                  <Radio.Button value={false}>{t('redemptions.permanent', '长期有效')}</Radio.Button>
                  <Radio.Button value={true}>{t('models.set_end_time', '设置结束时间')}</Radio.Button>
                </Radio.Group>
              </Form.Item>
            </div>
            <div style={{ display: limitedHasEnd ? 'block' : 'none' }}>
              <Form.Item name="limited_discount_input_tz" initialValue="operation" style={{ marginBottom: 8 }}>
                <Radio.Group
                  buttonStyle="solid"
                  size="small"
                  onChange={(e) => {
                    const next = e.target.value as ScheduleTzMode;
                    if (!limitedEndStr) return;
                    const converted = convertWallDateTime(
                      limitedEndStr,
                      limitedTz,
                      scheduleInputTzName(next, operationTz, adminTz),
                    );
                    form.setFieldValue('limited_discount_end_at', dayjs(converted));
                  }}
                >
                  <Radio.Button value="operation">{t('billing_rules.tz_operation', '运营时区')}</Radio.Button>
                  <Radio.Button value="admin_display">{t('billing_rules.tz_admin_display', '后台时区')}</Radio.Button>
                </Radio.Group>
              </Form.Item>
              <Form.Item name="limited_discount_end_at" style={{ marginBottom: 4 }}>
                <DatePicker
                  {...buildFutureEndPickerProps(limitedTz, 'limited_discount_end_at', form)}
                  format={wallDateTimeString}
                  placeholder={t('models.limited_end_placeholder', '选择活动结束时间')}
                  style={{ width: '100%' }}
                  needConfirm={false}
                />
              </Form.Item>
              <Text type="secondary" style={{ fontSize: 11.5, display: 'block' }}>
                {t('models.limited_tz_hint_prefix', {
                  tzMode: limitedTzMode === 'admin_display' ? t('billing_rules.tz_admin_display', '后台时区') : t('billing_rules.tz_operation', '运营时区'),
                  tz: limitedTz,
                  defaultValue: `按${limitedTzMode === 'admin_display' ? '后台时区' : '运营时区'} (${limitedTz}，当前 `,
                })}
                <LiveClock tz={limitedTz} />
                {t('models.limited_tz_hint_suffix', {
                  operationTz,
                  globalFallback: discountRateText(globalFallback, freeLabel),
                  defaultValue: `) 填写，保存后按运营时区 (${operationTz}) 判定；到期恢复全站折扣倍率 (${discountRateText(globalFallback, freeLabel)})。`,
                })}
              </Text>
            </div>
            {!limitedHasEnd && (
              <Text type="secondary" style={{ fontSize: 11.5, display: 'block' }}>
                {t('models.discount_permanent_hint', {
                  globalFallback: discountRateText(globalFallback, freeLabel),
                  defaultValue: `不设结束时间即长期有效；关闭开关即恢复全站折扣倍率 (${discountRateText(globalFallback, freeLabel)})。`,
                })}
              </Text>
            )}
          </div>
        </div>
      </div>

      {/* 高级设置 · 按天规划时段折扣 */}
      <div style={{
        marginBottom: 16,
        padding: 12,
        borderRadius: 8,
        border: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.08)',
        background: isLight ? 'rgba(22,119,255,0.03)' : 'rgba(22,119,255,0.06)',
        opacity: limitedEnabled ? 0.6 : 1,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: scheduleActive ? 8 : 0 }}>
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text strong>{t('models.adv_schedule_discount_title', '高级设置 · 按天规划时段折扣')}</Text>
              {scheduleActive && (
                <Tag color={isScheduleExpired ? 'default' : 'success'} style={{ margin: 0, fontSize: 10.5, lineHeight: '16px', paddingInline: 5 }}>
                  {isScheduleExpired
                    ? t('models.discount_status_expired', '已到期 · 已恢复全站折扣倍率')
                    : (scheduleEndStr
                      ? t('models.discount_status_active_until', { end: scheduleEndStr, defaultValue: `生效中 · 截止 ${scheduleEndStr}` })
                      : t('models.discount_status_active_permanent', '长期生效中'))}
                </Tag>
              )}
            </div>
            {limitedEnabled ? (
              <Text type="warning" style={{ fontSize: 12, display: 'block', marginTop: 4 }}>
                {t('models.schedule_disabled_by_limited', '已开启「高级设置 · 限时折扣」，按天规划时段折扣不可同时使用')}
              </Text>
            ) : (
              <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 4 }}>
                {inputTzMode === 'admin_display' ? t('billing_rules.admin_time', '后台时间') : t('billing_rules.operation_time', '运营时间')}: <LiveClock tz={clockTz} /> · {clockTz}
                {scheduleLive && siteOn ? ` · ${t('models.now_site_discount_short', { rate: discountRateText(siteNow, freeLabel), defaultValue: `此刻API折扣限价 ${discountRateText(siteNow, freeLabel)}` })}` : ''}
                {scheduleLive && globalOn ? ` · ${t('models.now_global_discount_short', { rate: discountRateText(globalNow, freeLabel), defaultValue: `全站折扣 ${discountRateText(globalNow, freeLabel)}` })}` : ''}
              </Text>
            )}
          </div>
          <Form.Item name="discount_schedule_enabled" valuePropName="checked" initialValue={false} style={{ margin: 0 }}>
            <Switch size="small" disabled={limitedEnabled} checkedChildren={t('redemptions.switch_on', '开启')} unCheckedChildren={t('redemptions.switch_off', '关闭')} />
          </Form.Item>
        </div>
        <div style={{ display: scheduleActive ? 'block' : 'none' }}>
          <Form.Item name="discount_schedule_input_tz" initialValue="operation" style={{ marginBottom: 8 }}>
            <Radio.Group
              buttonStyle="solid"
              size="small"
              onChange={(e) => {
                const next = e.target.value as ScheduleTzMode;
                const fromTz = scheduleInputTzName(inputTzMode, operationTz, adminTz);
                const toTz = scheduleInputTzName(next, operationTz, adminTz);
                form.setFieldsValue({
                  discount_slots: convertScheduleSlots(slots, fromTz, toTz),
                  ...(scheduleEndStr ? { discount_schedule_end_at: dayjs(convertWallDateTime(scheduleEndStr, fromTz, toTz)) } : {}),
                });
              }}
            >
              <Radio.Button value="operation">{t('billing_rules.tz_operation', '运营时区')}</Radio.Button>
              <Radio.Button value="admin_display">{t('billing_rules.tz_admin_display', '后台时区')}</Radio.Button>
            </Radio.Group>
          </Form.Item>
          <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 12 }}>
            {t('models.schedule_tz_fill_hint', '按所选时区填时段，保存后按运营时区计费；未命中用上方统一折扣。填 0 为免费，全站免费时限价也须为 0。')}
          </Text>
        <Form.List name="discount_slots" initialValue={[]}>
          {(fields, { add, remove }) => (
            <>
              {fields.map(({ key, name: listName, ...restField }) => {
                const row = slots[listName] || {};
                const allDay = isAllDayMultiplier(row);
                const slotSiteNum = row.site_discount != null && (row.site_discount as unknown) !== '' && Number.isFinite(Number(row.site_discount)) && Number(row.site_discount) >= 0
                  ? Number(row.site_discount)
                  : siteFallback;
                const slotGlobalNum = row.global_discount != null && (row.global_discount as unknown) !== '' && Number.isFinite(Number(row.global_discount)) && Number(row.global_discount) >= 0
                  ? Number(row.global_discount)
                  : globalFallback;
                const slotBelowFloor = Boolean(globalOn && scheduleActive && siteOn && slotGlobalNum < slotSiteNum - 1e-6);
                const daysLabel = isAllWeekdays(row.days)
                  ? t('rate_display.every_day', '每天')
                  : formatWeekdayRange(row.days, WEEKDAY_CHIP_KEYS.map((chip) => t(chip.key, chip.fallback)), t('rate_display.every_day', '每天'));
                return (
                  <div
                    key={key}
                    style={{
                      marginBottom: 12,
                      padding: '12px 12px 8px',
                      borderRadius: 8,
                      border: isLight ? '1px solid #f0f0f0' : '1px solid #303030',
                      background: isLight ? '#fff' : 'rgba(0,0,0,0.15)',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, marginBottom: 8 }}>
                      <Form.Item {...restField} name={[listName, 'all_day']} initialValue={false} style={{ margin: 0 }}>
                        <Radio.Group buttonStyle="solid" size="small">
                          <Radio.Button value={false}>{t('billing_rules.slot_label', '时段')}</Radio.Button>
                          <Radio.Button value={true}>{t('rate_display.all_day', '全天')}</Radio.Button>
                        </Radio.Group>
                      </Form.Item>
                      <Button type="text" danger icon={<DeleteOutlined />} onClick={() => remove(listName)} size="small" />
                    </div>
                    {!allDay && (
                      <Row gutter={12}>
                        <Col xs={24} sm={12}>
                          <Form.Item
                            {...restField}
                            name={[listName, 'start']}
                            rules={globalOn && scheduleActive && !allDay ? [{ required: true, message: t('billing_rules.select_start_time', '选择开始时间') }] : []}
                            style={{ marginBottom: 8 }}
                          >
                            <TimePicker placeholder={t('billing_rules.start_time_placeholder', '开始时间')} format="HH:mm" style={{ width: '100%' }} allowClear={false} needConfirm={false} />
                          </Form.Item>
                        </Col>
                        <Col xs={24} sm={12}>
                          <Form.Item
                            {...restField}
                            name={[listName, 'end']}
                            rules={globalOn && scheduleActive && !allDay ? [{ required: true, message: t('billing_rules.select_end_time', '选择结束时间') }] : []}
                            style={{ marginBottom: 8 }}
                          >
                            <TimePicker placeholder={t('billing_rules.end_time_placeholder', '结束时间')} format="HH:mm" style={{ width: '100%' }} allowClear={false} needConfirm={false} />
                          </Form.Item>
                        </Col>
                      </Row>
                    )}
                    <Row gutter={12}>
                      <Col xs={24} sm={12} style={{ display: siteOn ? 'block' : 'none' }}>
                        <Form.Item
                          {...restField}
                          name={[listName, 'site_discount']}
                          style={{ marginBottom: 8 }}
                          initialValue={siteFallback}
                        >
                          <DiscountRateInput
                            addonBefore={t('models.limited_site_addon', '限价')}
                            placeholder={t('models.default_rate_placeholder', { val: discountRateText(siteFallback, freeLabel), defaultValue: `默认 ${discountRateText(siteFallback, freeLabel)}` })}
                          />
                        </Form.Item>
                      </Col>
                      <Col xs={24} sm={12} style={{ display: globalOn ? 'block' : 'none' }}>
                        <Form.Item
                          {...restField}
                          name={[listName, 'global_discount']}
                          dependencies={['discount_schedule_enabled', 'limited_discount_enabled', 'global_discount_enabled', 'site_discount_enabled', 'site_discount', ['discount_slots', listName, 'site_discount']]}
                          help=""
                          style={{ marginBottom: 8 }}
                          initialValue={globalFallback}
                          rules={[{
                            validator: (_: any, value: number | null | undefined) => {
                              if (!globalOn || !scheduleActive || !siteOn) return Promise.resolve();
                              const curGlobal = value == null || (value as unknown) === '' ? globalFallback : Number(value);
                              const rawSlotSite = form.getFieldValue(['discount_slots', listName, 'site_discount']);
                              const curSite = rawSlotSite != null && rawSlotSite !== '' && Number.isFinite(Number(rawSlotSite)) && Number(rawSlotSite) >= 0
                                ? Number(rawSlotSite)
                                : siteFallback;
                              if (Number.isFinite(curGlobal) && curGlobal >= 0 && curGlobal < curSite - 1e-6) {
                                return Promise.reject(new Error(t('models.err_schedule_slot_below_floor', {
                                  index: listName + 1,
                                  global: discountRateText(curGlobal, freeLabel),
                                  site: discountRateText(curSite, freeLabel),
                                  defaultValue: `第 ${listName + 1} 条规则的全站折扣 ${discountRateText(curGlobal, freeLabel)} 低于API折扣限价 ${discountRateText(curSite, freeLabel)}`,
                                })));
                              }
                              return Promise.resolve();
                            },
                          }]}
                        >
                          <DiscountRateInput
                            addonBefore={t('models.slot_global_addon', '全站')}
                            placeholder={t('models.default_rate_placeholder', { val: discountRateText(globalFallback, freeLabel), defaultValue: `默认 ${discountRateText(globalFallback, freeLabel)}` })}
                          />
                        </Form.Item>
                      </Col>
                    </Row>
                    {slotBelowFloor && (
                      <div style={{ marginBottom: 8 }}>
                        <div style={{ fontSize: 11.5, color: '#ff4d4f', marginBottom: 2 }}>
                          {t('models.err_schedule_slot_below_floor_inline', {
                            global: discountRateText(slotGlobalNum, freeLabel),
                            site: discountRateText(slotSiteNum, freeLabel),
                            defaultValue: `全站折扣 ${discountRateText(slotGlobalNum, freeLabel)} 不能低于此条限价 ${discountRateText(slotSiteNum, freeLabel)}，请先调整后保存`,
                          })}
                        </div>
                        <Button
                          type="link"
                          size="small"
                          style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                          onClick={() => {
                            form.setFieldValue(['discount_slots', listName, 'site_discount'], slotGlobalNum);
                            form.validateFields().catch(() => {});
                          }}
                        >
                          {t('models.sync_slot_site_discount_btn', {
                            val: discountRateText(slotGlobalNum, freeLabel),
                            defaultValue: `👉 点击将此条「限价」同步设为 ${discountRateText(slotGlobalNum, freeLabel)}`,
                          })}
                        </Button>
                      </div>
                    )}
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                      <Text type="secondary" style={{ fontSize: 12 }}>{t('billing_rules.weekday_label', '星期')}</Text>
                      <Form.Item {...restField} name={[listName, 'days']} initialValue={[...ALL_WEEKDAYS]} style={{ marginBottom: 0, flex: 1 }}>
                        <WeekdayPicker />
                      </Form.Item>
                    </div>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {allDay
                        ? t('models.slot_all_day_summary', { days: daysLabel, defaultValue: `${daysLabel}全天` })
                        : t('models.slot_range_summary', { days: daysLabel, defaultValue: `${daysLabel}：此时段用上面折扣，其余用统一折扣` })}
                    </Text>
                  </div>
                );
              })}
              <div style={{ display: 'flex', gap: 8 }}>
                <Button
                  type="dashed"
                  block
                  icon={<PlusOutlined />}
                  onClick={() => add({
                    all_day: false,
                    days: [...ALL_WEEKDAYS],
                    site_discount: siteFallback,
                    global_discount: globalFallback,
                  })}
                >
                  {t('billing_rules.add_slot', '添加时段')}
                </Button>
                <Button
                  type="dashed"
                  block
                  icon={<PlusOutlined />}
                  onClick={() => {
                    const used = new Set<number>();
                    slots.forEach((item) => {
                      if (isAllDayMultiplier(item)) normalizeWeekdays(item.days).forEach((day) => used.add(day));
                    });
                    const nextDay = [6, 7, 1, 2, 3, 4, 5].find((day) => !used.has(day)) || 7;
                    add({
                      all_day: true,
                      days: [nextDay],
                      site_discount: siteFallback,
                      global_discount: globalFallback,
                    });
                  }}
                >
                  {t('billing_rules.add_weekday_all_day', '添加某天全天')}
                </Button>
              </div>
            </>
          )}
        </Form.List>
        {scheduleActive && slots.length > 0 && siteOn && (
          <TimeMultiplierChart
            items={discountChartItems(slots, 'site_discount', siteFallback)}
            invert={false}
            isLight={isLight}
            title={t('models.api_site_discount_title', 'API折扣限价')}
            description={t('models.chart_site_discount_desc', '色块是该时段API折扣限价，空白用上方统一限价。')}
          />
        )}
        {scheduleActive && slots.length > 0 && globalOn && (
          <TimeMultiplierChart
            items={discountChartItems(slots, 'global_discount', globalFallback)}
            invert={false}
            isLight={isLight}
            title={t('models.global_discount_title', '全站折扣')}
            description={t('models.chart_global_discount_desc', '色块是该时段全站折扣，空白用上方统一折扣。')}
          />
        )}
        <div
          style={{
            marginTop: 10,
            paddingTop: 10,
            borderTop: isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.1)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: scheduleHasEnd ? 8 : 4 }}>
            <Text style={{ fontSize: 12 }}>{t('models.schedule_validity_label', '规划有效期')}</Text>
            <Form.Item name="discount_schedule_has_end" initialValue={false} style={{ margin: 0 }}>
              <Radio.Group size="small" buttonStyle="solid">
                <Radio.Button value={false}>{t('redemptions.permanent', '长期有效')}</Radio.Button>
                <Radio.Button value={true}>{t('models.set_end_time', '设置结束时间')}</Radio.Button>
              </Radio.Group>
            </Form.Item>
          </div>
          <div style={{ display: scheduleHasEnd ? 'block' : 'none' }}>
            <Form.Item name="discount_schedule_end_at" style={{ marginBottom: 4 }}>
              <DatePicker
                {...buildFutureEndPickerProps(clockTz, 'discount_schedule_end_at', form)}
                format={wallDateTimeString}
                placeholder={t('models.schedule_end_placeholder', '选择规划结束时间')}
                style={{ width: '100%' }}
                needConfirm={false}
              />
            </Form.Item>
            <Text type="secondary" style={{ fontSize: 11.5, display: 'block' }}>
              {t('models.schedule_tz_end_hint', {
                clockTz,
                operationTz,
                globalFallback: discountRateText(globalFallback, freeLabel),
                defaultValue: `按上方所选时区 (${clockTz}) 填写，保存后按运营时区 (${operationTz}) 判定；到期恢复全站折扣倍率 (${discountRateText(globalFallback, freeLabel)})。`,
              })}
            </Text>
          </div>
          {!scheduleHasEnd && (
            <Text type="secondary" style={{ fontSize: 11.5, display: 'block' }}>
              {t('models.discount_permanent_hint', {
                globalFallback: discountRateText(globalFallback, freeLabel),
                defaultValue: `不设结束时间即长期有效；关闭开关即恢复全站折扣倍率 (${discountRateText(globalFallback, freeLabel)})。`,
              })}
            </Text>
          )}
        </div>
        </div>
      </div>
    </div>
  );
};

export default DiscountScheduleEditor;
