/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Button, Input, InputNumber, Spin, Typography } from 'antd';
import { ArrowLeftOutlined, SearchOutlined } from '@ant-design/icons';
import { Check, TrendingDown, TrendingUp, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import {
  Area,
  AreaChart,
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import dayjs from 'dayjs';
import ErrorBoundary from '../../components/ErrorBoundary';
import useAuthStore from '../../store/auth';
import { statsCalendarNow } from '../../utils/dateRangeParams';
import type { ModelTrend30dResponse } from '../../types';
import { fetchModelTrend, peekModelTrend } from './modelTrendCache';

const { Title, Text } = Typography;

const DEFAULT_CARD_LIMIT = 30;
const OTHER_MODEL = '__other__';
const CHART_OUTLINE_NONE: React.CSSProperties = { outline: 'none' };
const CARD_CHART_MARGIN = { top: 6, left: 2, right: 8, bottom: 0 };
const CARD_AXIS_TICK = { fontSize: 10, fill: 'var(--muted-foreground)' };
const TOOLTIP_WRAPPER_STYLE: React.CSSProperties = { zIndex: 30 };
const EMPTY_SERIES: DayPoint[] = [];

const CHART_COLORS = [
  'var(--chart-1)',
  'var(--chart-2)',
  'var(--chart-3)',
  'var(--chart-4)',
  'var(--chart-5)',
];

const SERIES_COLORS = [
  'hsl(217, 91%, 60%)',
  'hsl(199, 89%, 48%)',
  'hsl(221, 83%, 53%)',
  'hsl(210, 100%, 66%)',
  'hsl(226, 70%, 45%)',
  'hsl(205, 85%, 42%)',
  'hsl(230, 75%, 62%)',
  'hsl(195, 80%, 40%)',
  'hsl(214, 90%, 72%)',
  'hsl(222, 55%, 36%)',
  'hsl(200, 90%, 55%)',
  'hsl(235, 60%, 55%)',
  'hsl(190, 70%, 45%)',
  'hsl(215, 70%, 48%)',
  'hsl(208, 95%, 35%)',
  'hsl(212, 80%, 52%)',
];

type DayPoint = { date: string; cost: number | null; requests: number | null };
type OverviewPoint = { date: string; requests: number | null; cost: number | null };
type OverviewKey = 'requests' | 'cost';
type TrendRange = { mode: 'month' } | { mode: 'days'; days: number };
type ModelSummary = { model: string; count: number; total_cost: number };
type SeriesMeta = { key: string; label: string; color: string };
type ChartRow = Record<string, string | number | null>;

function formatCost(value: number, symbol: string): string {
  return `${symbol}${value.toFixed(6)}`;
}

function barDate(row: unknown): string {
  if (!row || typeof row !== 'object') return '';
  const obj = row as Record<string, unknown>;
  if (typeof obj.date === 'string') return obj.date;
  const payload = obj.payload;
  if (payload && typeof payload === 'object') {
    const nested = (payload as Record<string, unknown>).date;
    if (typeof nested === 'string') return nested;
  }
  return '';
}

/**
 * 按统计时区生成当前统计范围的连续日期序列（YYYY-MM-DD）：
 * - `month`：当月完整日历（1 日至月末），`elapsedDays` 为截至今天的已过天数，后续未到日期留空占位以保持左对齐；
 * - `days`：最近 N 天（1~90 天，含今天）。
 */
function buildActiveDates(range: TrendRange): { dates: string[]; elapsedDays: number } {
  const today = statsCalendarNow().startOf('day');
  const dates: string[] = [];
  if (range.mode === 'month') {
    const start = today.startOf('month');
    const totalDays = today.daysInMonth();
    for (let i = 0; i < totalDays; i += 1) {
      dates.push(start.add(i, 'day').format('YYYY-MM-DD'));
    }
    return { dates, elapsedDays: today.date() };
  }
  const n = Math.min(90, Math.max(1, Math.round(range.days) || 30));
  for (let i = n - 1; i >= 0; i -= 1) {
    dates.push(today.subtract(i, 'day').format('YYYY-MM-DD'));
  }
  return { dates, elapsedDays: n };
}

function buildSelectedUsageArea(
  data: ModelTrend30dResponse | null,
  dates: string[],
  elapsedDays: number,
  selectedModels: string[],
  metric: OverviewKey,
): { rows: ChartRow[]; series: SeriesMeta[]; totalCost: number; totalRequests: number } {
  const dateSet = new Set(dates.slice(0, elapsedDays));
  const selectedSet = new Set(selectedModels);
  const byModel = new Map<string, Map<string, { cost: number; requests: number }>>();
  for (const model of selectedModels) {
    byModel.set(model, new Map());
  }

  let totalCost = 0;
  let totalRequests = 0;
  for (const item of data?.daily_data ?? []) {
    if (!dateSet.has(item.date) || !selectedSet.has(item.model)) continue;
    let dayMap = byModel.get(item.model);
    if (!dayMap) {
      dayMap = new Map();
      byModel.set(item.model, dayMap);
    }
    const cost = item.total_cost || 0;
    const reqs = item.count || 0;
    const prev = dayMap.get(item.date) || { cost: 0, requests: 0 };
    prev.cost += cost;
    prev.requests += reqs;
    dayMap.set(item.date, prev);
    totalCost += cost;
    totalRequests += reqs;
  }

  const ranked = selectedModels
    .map((model) => {
      const dayMap = byModel.get(model);
      const total = dayMap
        ? [...dayMap.values()].reduce(
            (sum, v) => sum + (metric === 'cost' ? v.cost : v.requests),
            0,
          )
        : 0;
      return { model, total };
    })
    .sort((a, b) => b.total - a.total);

  const series: SeriesMeta[] = ranked.map((item, index) => ({
    key: `m${index}`,
    label: item.model,
    color: SERIES_COLORS[index % SERIES_COLORS.length],
  }));

  const rows = dates.map((date, idx) => {
    const row: ChartRow = { date };
    const isFuture = idx >= elapsedDays;
    ranked.forEach((item, index) => {
      if (isFuture) {
        row[`m${index}`] = null;
        return;
      }
      const cell = byModel.get(item.model)?.get(date);
      row[`m${index}`] = cell ? (metric === 'cost' ? cell.cost : cell.requests) : 0;
    });
    return row;
  });

  return { rows, series, totalCost, totalRequests };
}

function UsageTooltip({
  active,
  payload,
  label,
  series,
  totalLabel,
  currencySymbol,
  metric,
}: {
  active?: boolean;
  payload?: readonly { payload?: ChartRow }[];
  label?: string;
  series: SeriesMeta[];
  totalLabel: string;
  currencySymbol: string;
  metric: OverviewKey;
}) {
  if (!active || !payload?.length) return null;
  const row = payload[0]?.payload;
  if (!row) return null;
  const items = series
    .map((item) => ({
      ...item,
      value: Number(row[item.key] || 0),
    }))
    .filter((item) => item.value > 0);
  if (items.length === 0) return null;
  const total = items.reduce((sum, item) => sum + item.value, 0);
  const fmt = (val: number) =>
    metric === 'cost' ? formatCost(val, currencySymbol) : Math.round(val).toLocaleString();
  const multiColumn = items.length > 15;
  return (
    <div className="grid min-w-[10rem] gap-1 rounded-md border border-border/50 bg-background px-2 py-1.5 text-[11px] leading-tight shadow-xl">
      <div className="font-medium text-foreground">{dayjs(String(label)).format('YYYY-MM-DD')}</div>
      <div className={multiColumn ? 'grid grid-cols-2 gap-x-3 gap-y-0.5' : 'grid gap-0.5'}>
        {items.map((item) => {
          const pct = total > 0 ? (item.value / total) * 100 : 0;
          return (
            <div key={item.key} className="flex items-center gap-1.5">
              <span className="h-1.5 w-1.5 shrink-0 rounded-[2px]" style={{ backgroundColor: item.color }} />
              <span className="max-w-[8rem] truncate text-muted-foreground">{item.label}</span>
              <span className="ml-auto font-medium tabular-nums text-foreground">
                {fmt(item.value)}
                <span className="ml-1 font-normal text-muted-foreground">{pct.toFixed(1)}%</span>
              </span>
            </div>
          );
        })}
      </div>
      <div className="flex items-center gap-1.5 border-t border-border/60 pt-1">
        <span className="text-muted-foreground">{totalLabel}</span>
        <span className="ml-auto font-medium tabular-nums text-foreground">{fmt(total)}</span>
      </div>
    </div>
  );
}

/**
 * 单趟索引所选日期范围内的全站总览、各模型按日明细与当前范围成本排行：
 * - `overviewSeries` 累加全部明细模型 + `__other__` 长尾模型，保证默认总览 100% 等于全站完整消耗；
 * - `byModelDay` 为每个明细模型建立 O(1) 按日查询表，避免为每张卡片重复遍历 daily_data；
 * - `models` 按当前统计范围的实际消耗重新汇总并按成本降序排行，使卡片与顶部总览口径完全一致。
 */
function buildRangeIndex(
  data: ModelTrend30dResponse | null,
  dates: string[],
  elapsedDays: number,
): {
  overviewSeries: OverviewPoint[];
  byModelDay: Map<string, Map<string, { cost: number; requests: number }>>;
  models: ModelSummary[];
  hasOtherInRange: boolean;
} {
  const overviewMap = new Map<string, { requests: number; cost: number }>();
  for (let i = 0; i < elapsedDays && i < dates.length; i += 1) {
    overviewMap.set(dates[i], { requests: 0, cost: 0 });
  }

  const byModelDay = new Map<string, Map<string, { cost: number; requests: number }>>();
  const modelTotals = new Map<string, { count: number; total_cost: number }>();
  let hasOtherInRange = false;

  for (const item of data?.daily_data ?? []) {
    const dayBucket = overviewMap.get(item.date);
    if (!dayBucket) continue;
    const reqs = item.count || 0;
    const cost = item.total_cost || 0;
    dayBucket.requests += reqs;
    dayBucket.cost += cost;

    if (item.model === OTHER_MODEL) {
      if (reqs > 0 || cost !== 0) hasOtherInRange = true;
      continue;
    }

    let mMap = byModelDay.get(item.model);
    if (!mMap) {
      mMap = new Map();
      byModelDay.set(item.model, mMap);
    }
    const prev = mMap.get(item.date) || { cost: 0, requests: 0 };
    prev.cost += cost;
    prev.requests += reqs;
    mMap.set(item.date, prev);

    const total = modelTotals.get(item.model) || { count: 0, total_cost: 0 };
    total.count += reqs;
    total.total_cost += cost;
    modelTotals.set(item.model, total);
  }

  const overviewSeries: OverviewPoint[] = dates.map((date, idx) => {
    if (idx >= elapsedDays) {
      return { date: date.slice(5), requests: null, cost: null };
    }
    const v = overviewMap.get(date)!;
    return {
      date: date.slice(5),
      requests: v.requests,
      cost: parseFloat(v.cost.toFixed(6)),
    };
  });

  const models: ModelSummary[] = [...modelTotals.entries()]
    .filter(([, v]) => v.count > 0)
    .map(([model, v]) => ({
      model,
      count: v.count,
      total_cost: v.total_cost,
    }))
    .sort(
      (a, b) =>
        b.total_cost - a.total_cost ||
        b.count - a.count ||
        a.model.localeCompare(b.model),
    );

  return { overviewSeries, byModelDay, models, hasOtherInRange };
}

function weekTrendPercent(series: DayPoint[]): number | null {
  const valid = series.filter((d) => d.cost != null);
  if (valid.length < 14) return null;
  const last = valid.slice(-7).reduce((sum, d) => sum + (d.cost ?? 0), 0);
  const prev = valid.slice(-14, -7).reduce((sum, d) => sum + (d.cost ?? 0), 0);
  if (prev === 0) return last > 0 ? 100 : 0;
  return ((last - prev) / prev) * 100;
}

function axisDigits(max: number): number {
  if (max >= 100) return 0;
  if (max >= 1) return 2;
  if (max >= 0.01) return 4;
  return 6;
}

function formatAxisCost(value: number, symbol: string, digits: number): string {
  const abs = Math.abs(value);
  if (abs >= 1_000_000) return `${symbol}${(value / 1_000_000).toFixed(1)}M`;
  if (abs >= 10_000) return `${symbol}${(value / 1_000).toFixed(1)}K`;
  return `${symbol}${value.toFixed(digits)}`;
}

function formatAxisRequests(value: number): string {
  const abs = Math.abs(value);
  if (abs >= 1_000_000) return `${(value / 1_000_000).toFixed(1)}M`;
  if (abs >= 10_000) return `${(value / 1_000).toFixed(1)}K`;
  return Math.round(value).toLocaleString();
}

function axisTickCeiling(max: number): number {
  if (max <= 0) return 0;
  const exp = 10 ** Math.floor(Math.log10(max));
  const n = max / exp;
  const nice = n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10;
  return nice * exp;
}

function measureAxisWidth(
  max: number,
  format: (value: number) => string,
  compact = false,
): number {
  const ceil = axisTickCeiling(max);
  const candidates = [
    0,
    max,
    ceil,
    max * 0.25,
    max * 0.5,
    max * 0.75,
    ceil * 0.25,
    ceil * 0.5,
    ceil * 0.75,
  ];
  const maxLen = candidates.reduce((len, v) => Math.max(len, format(v).length), 0);
  return compact
    ? Math.max(34, Math.ceil(maxLen * 6.5) + 10)
    : Math.max(40, Math.ceil(maxLen * 7.5) + 14);
}

const DIGITS = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

const RollingDigit: React.FC<{ digit: number; delayMs: number }> = ({ digit, delayMs }) => {
  const [activeDigit, setActiveDigit] = useState(0);

  useEffect(() => {
    const raf = window.requestAnimationFrame(() => {
      setActiveDigit(digit);
    });
    return () => window.cancelAnimationFrame(raf);
  }, [digit]);

  return (
    <span className="relative inline-block h-[1.25em] overflow-hidden align-bottom leading-[1.25em]">
      <span className="invisible select-none">{digit}</span>
      <span
        className="absolute inset-x-0 top-0 flex flex-col items-center will-change-transform"
        style={{
          transform: `translate3d(0, -${activeDigit * 10}%, 0)`,
          transition: `transform 520ms cubic-bezier(0.16, 1, 0.3, 1) ${delayMs}ms`,
        }}
      >
        {DIGITS.map((n) => (
          <span key={n} className="h-[1.25em] leading-[1.25em]">
            {n}
          </span>
        ))}
      </span>
    </span>
  );
};

const RollingCost: React.FC<{ symbol: string; value: number }> = ({ symbol, value }) => {
  const text = String(parseFloat(value.toFixed(6)));
  const [intPart, fracPart] = text.split('.');
  const intChars = intPart.split('');
  const fracChars = fracPart ? fracPart.split('') : [];

  return (
    <span className="ml-2 inline-flex items-baseline font-medium tabular-nums text-foreground">
      <span className="inline-block h-[1.25em] leading-[1.25em]">{symbol}</span>
      {intChars.map((ch, idx) => {
        const place = intChars.length - 1 - idx;
        const code = ch.charCodeAt(0) - 48;
        if (code >= 0 && code <= 9) {
          return <RollingDigit key={`int-${place}`} digit={code} delayMs={idx * 16} />;
        }
        return (
          <span key={`int-sep-${place}`} className="inline-block h-[1.25em] leading-[1.25em]">
            {ch}
          </span>
        );
      })}
      {fracChars.length > 0 && (
        <>
          <span className="inline-block h-[1.25em] leading-[1.25em]">.</span>
          {fracChars.map((ch, idx) => {
            const code = ch.charCodeAt(0) - 48;
            return (
              <RollingDigit
                key={`frac-${idx}`}
                digit={code >= 0 && code <= 9 ? code : 0}
                delayMs={(intChars.length + idx) * 16}
              />
            );
          })}
        </>
      )}
    </span>
  );
};

function ChartTooltipBox({
  active,
  payload,
  label,
  valueLabel,
  formatValue,
}: {
  active?: boolean;
  payload?: Array<{ value?: number | null; color?: string; fill?: string }>;
  label?: string;
  valueLabel: string;
  formatValue: (value: number) => string;
}) {
  if (!active || !payload?.length) return null;
  const item = payload[0];
  if (item.value == null) return null;
  const value = Number(item.value);
  return (
    <div className="grid min-w-[9rem] gap-1.5 rounded-lg border border-border/50 bg-background px-2.5 py-1.5 text-xs shadow-xl">
      <div className="font-medium text-foreground">{label}</div>
      <div className="flex items-center gap-2">
        <span
          className="h-2.5 w-2.5 shrink-0 rounded-[2px]"
          style={{ backgroundColor: item.fill || item.color }}
        />
        <span className="text-muted-foreground">{valueLabel}</span>
        <span className="ml-auto font-medium tabular-nums text-foreground">
          {formatValue(value)}
        </span>
      </div>
    </div>
  );
}

interface ModelTrendCardProps {
  model: string;
  totalCost: number;
  count: number;
  rank: number;
  fill: string;
  series: DayPoint[];
  currencySymbol: string;
  costLabel: string;
  isSelected: boolean;
  highlightedDate: string;
  onToggle: (model: string) => void;
}

const ModelTrendCard = React.memo<ModelTrendCardProps>(
  ({
    model,
    totalCost,
    count,
    rank,
    fill,
    series,
    currencySymbol,
    costLabel,
    isSelected,
    highlightedDate,
    onToggle,
  }) => {
    const { t } = useTranslation();
    const { trend, modelDigits, modelAxisWidth } = useMemo(() => {
      const modelMax = series.reduce((max, d) => Math.max(max, d.cost ?? 0), 0);
      const digits = axisDigits(modelMax);
      return {
        trend: weekTrendPercent(series),
        modelDigits: digits,
        modelAxisWidth: measureAxisWidth(
          modelMax,
          (v) => formatAxisCost(v, currencySymbol, digits),
          true,
        ),
      };
    }, [series, currencySymbol]);
    const up = trend != null && trend >= 0;
    const highlightedModelDay = highlightedDate
      ? series.find((d) => d.date === highlightedDate && d.cost != null)
      : undefined;

    return (
      <div
        role="button"
        tabIndex={0}
        aria-pressed={isSelected}
        data-selected={isSelected}
        onClick={() => onToggle(model)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            onToggle(model);
          }
        }}
        className="flex cursor-pointer flex-col rounded-xl border border-border bg-[#fafafa] text-card-foreground shadow-sm outline-none transition-colors hover:border-foreground/30 focus:outline-none focus-visible:outline-none data-[selected=true]:border-foreground/70 data-[selected=true]:ring-1 data-[selected=true]:ring-foreground/50 dark:bg-[#141414]"
      >
        <div className="flex items-center justify-between gap-1.5 px-3.5 pt-3">
          <div
            title={model}
            className="truncate text-xs font-semibold leading-none tracking-tight"
          >
            {model}
          </div>
          <span className="shrink-0 text-[10px] font-medium tabular-nums text-muted-foreground">
            #{rank}
          </span>
        </div>
        <div className="px-2 pt-1.5 pb-0">
          <div className="h-[132px] w-full [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none">
            <ResponsiveContainer width="100%" height="100%">
              <BarChart
                accessibilityLayer={false}
                data={series}
                margin={CARD_CHART_MARGIN}
                style={CHART_OUTLINE_NONE}
              >
                <CartesianGrid vertical={false} stroke="var(--border-custom)" />
                <YAxis
                  domain={[0, 'auto']}
                  allowDataOverflow={false}
                  interval={0}
                  tickCount={4}
                  tickLine={false}
                  axisLine={false}
                  tickSize={0}
                  tickMargin={4}
                  width={modelAxisWidth}
                  tick={CARD_AXIS_TICK}
                  tickFormatter={(value: number) =>
                    formatAxisCost(value, currencySymbol, modelDigits)
                  }
                />
                <XAxis
                  dataKey="date"
                  height={20}
                  tickLine={false}
                  axisLine={false}
                  tickMargin={5}
                  minTickGap={18}
                  tick={CARD_AXIS_TICK}
                />
                <Tooltip
                  cursor={false}
                  wrapperStyle={TOOLTIP_WRAPPER_STYLE}
                  content={(props) => (
                    <ChartTooltipBox
                      active={props.active}
                      payload={
                        props.payload as unknown as Array<{
                          value?: number | null;
                          color?: string;
                          fill?: string;
                        }>
                      }
                      label={props.label as string | undefined}
                      valueLabel={costLabel}
                      formatValue={(v) => `${currencySymbol}${parseFloat(v.toFixed(6))}`}
                    />
                  )}
                />
                <Bar
                  dataKey="cost"
                  fill={fill}
                  radius={3}
                  maxBarSize={20}
                  isAnimationActive={false}
                >
                  {highlightedDate
                    ? series.map((d) => (
                        <Cell
                          key={d.date}
                          fill={fill}
                          fillOpacity={d.date !== highlightedDate ? 0.2 : 1}
                        />
                      ))
                    : null}
                </Bar>
              </BarChart>
            </ResponsiveContainer>
          </div>
        </div>
        <div className="flex flex-col items-center justify-center gap-1 px-3 pt-1.5 pb-3 text-center text-[10.5px]">
          {trend != null && Math.abs(trend) >= 0.05 && (
            <div className="flex items-center gap-1 font-medium leading-tight">
              {up
                ? t('dashboard.cost_trend_up', {
                    pct: Math.abs(trend).toFixed(1),
                    defaultValue: `近 7 日成本上升 ${Math.abs(trend).toFixed(1)}%`,
                  })
                : t('dashboard.cost_trend_down', {
                    pct: Math.abs(trend).toFixed(1),
                    defaultValue: `近 7 日成本下降 ${Math.abs(trend).toFixed(1)}%`,
                  })}
              {up ? <TrendingUp className="size-3" /> : <TrendingDown className="size-3" />}
            </div>
          )}
          <div className="text-muted-foreground leading-snug tabular-nums">
            {highlightedModelDay ? (
              <>
                {highlightedModelDay.date} {currencySymbol}
                {parseFloat((highlightedModelDay.cost ?? 0).toFixed(6))}
                <span className="mx-1.5">·</span>
                {t('dashboard.call_count', '调用次数')} {highlightedModelDay.requests ?? 0}
              </>
            ) : (
              <>
                {t('dashboard.total_spend', '总花费')} {currencySymbol}
                {parseFloat(Number(totalCost).toFixed(6))}
                <span className="mx-1.5">·</span>
                {t('dashboard.call_count', '调用次数')} {count}
              </>
            )}
          </div>
        </div>
      </div>
    );
  },
);

const ModelDistribution30d: React.FC<{
  data: ModelTrend30dResponse | null;
  loading: boolean;
  currencySymbol: string;
  onBack: () => void;
  userScope?: boolean;
}> = ({ data, loading, currencySymbol, onBack, userScope = false }) => {
  const { t } = useTranslation();
  const user = useAuthStore((s) => s.user);
  const costLabel = t('dashboard.estimated_cost');
  const requestsLabel = t('dashboard.total_requests');
  const [activeOverview, setActiveOverview] = useState<OverviewKey>('cost');
  const [activeDate, setActiveDate] = useState<string>('');
  const [selectedModels, setSelectedModels] = useState<string[]>([]);
  const [range, setRange] = useState<TrendRange>({ mode: 'month' });
  const [data90d, setData90d] = useState<ModelTrend30dResponse | null>(() =>
    peekModelTrend(90, userScope),
  );
  const [loading90d, setLoading90d] = useState(false);
  const [showAllModels, setShowAllModels] = useState(false);
  const [modelKeyword, setModelKeyword] = useState('');

  const selectRange = (next: TrendRange) => {
    setActiveDate('');
    setRange(next);
  };

  useEffect(() => {
    setData90d(peekModelTrend(90, userScope));
  }, [userScope, user?.id, user?.current_team_id]);

  const { dates: activeDates, elapsedDays } = useMemo(
    () => buildActiveDates(range),
    [range, data],
  );
  const needs90d = elapsedDays > 30;

  useEffect(() => {
    if (!needs90d) return undefined;
    const cached = peekModelTrend(90, userScope);
    if (cached) {
      setData90d(cached);
      setLoading90d(false);
      return undefined;
    }
    let cancelled = false;
    setLoading90d(true);
    fetchModelTrend(90, userScope)
      .then((res) => {
        if (!cancelled) setData90d(res);
      })
      .catch((error) => {
        console.error(error);
      })
      .finally(() => {
        if (!cancelled) setLoading90d(false);
      });
    return () => {
      cancelled = true;
    };
  }, [needs90d, userScope, user?.id, user?.current_team_id]);

  const toggleModel = useCallback((model: string) => {
    setActiveDate('');
    setSelectedModels((prev) =>
      prev.includes(model) ? prev.filter((item) => item !== model) : [...prev, model],
    );
  }, []);
  const highlightedDate = selectedModels.length === 0 ? activeDate : '';

  const totalLabel = t('dashboard.usage_area_total', '当日合计');
  const rangeLabel =
    range.mode === 'month'
      ? t('dashboard.usage_area_range_month', '当月')
      : range.days === 7
        ? t('dashboard.usage_area_range_7d', '最近 7 天')
        : range.days === 30
          ? t('dashboard.usage_area_range_30d', '最近 30 天')
          : range.days === 90
            ? t('dashboard.usage_area_range_90d', '最近 3 个月')
            : t('dashboard.usage_area_range_custom', {
                days: range.days,
                defaultValue: `最近 ${range.days} 天`,
              });

  const activeData = needs90d ? (data90d ?? data) : data;
  const chartLoading = loading || (needs90d && loading90d);
  const {
    rows: areaRows,
    series: areaSeries,
    totalCost: selectedTotalCost,
    totalRequests: selectedTotalRequests,
  } = useMemo(
    () => buildSelectedUsageArea(activeData, activeDates, elapsedDays, selectedModels, activeOverview),
    [activeData, activeDates, elapsedDays, selectedModels, activeOverview],
  );
  const areaYMax = useMemo(
    () =>
      areaRows.reduce((max, row) => {
        const total = areaSeries.reduce((sum, item) => sum + Number(row[item.key] || 0), 0);
        return Math.max(max, total);
      }, 0),
    [areaRows, areaSeries],
  );
  const areaYDigits = axisDigits(areaYMax);
  const areaYAxisWidth =
    activeOverview === 'cost'
      ? measureAxisWidth(areaYMax, (v) => formatAxisCost(v, currencySymbol, areaYDigits))
      : measureAxisWidth(areaYMax, formatAxisRequests);

  const {
    overviewSeries,
    byModelDay,
    models: allModels,
    hasOtherInRange,
  } = useMemo(
    () => buildRangeIndex(activeData, activeDates, elapsedDays),
    [activeData, activeDates, elapsedDays],
  );
  const isFullSourceWindow =
    range.mode === 'days' && (range.days === 30 || (range.days === 90 && Boolean(data90d)));
  const totalSiteModels = isFullSourceWindow
    ? Math.max(activeData?.total_models ?? allModels.length, allModels.length)
    : hasOtherInRange
      ? Math.max(allModels.length + 1, activeData?.total_models ?? allModels.length)
      : allModels.length;

  const overviewTotals = useMemo(
    () => ({
      requests: overviewSeries.reduce((sum, d) => sum + (d.requests ?? 0), 0),
      cost: overviewSeries.reduce((sum, d) => sum + (d.cost ?? 0), 0),
    }),
    [overviewSeries],
  );
  const activeDayPoint = useMemo(
    () =>
      highlightedDate
        ? overviewSeries.find((d) => d.date === highlightedDate && d.cost != null) ?? null
        : null,
    [overviewSeries, highlightedDate],
  );

  const overviewCostMax = useMemo(
    () => overviewSeries.reduce((max, d) => Math.max(max, d.cost ?? 0), 0),
    [overviewSeries],
  );
  const overviewRequestsMax = useMemo(
    () => overviewSeries.reduce((max, d) => Math.max(max, d.requests ?? 0), 0),
    [overviewSeries],
  );
  const overviewCostDigits = axisDigits(overviewCostMax);
  const overviewAxisWidth =
    activeOverview === 'cost'
      ? measureAxisWidth(overviewCostMax, (v) =>
          formatAxisCost(v, currencySymbol, overviewCostDigits),
        )
      : measureAxisWidth(overviewRequestsMax, formatAxisRequests);

  const trimmedKeyword = modelKeyword.trim().toLowerCase();
  const visibleModels = useMemo(() => {
    if (!allModels.length) return [];
    if (trimmedKeyword) {
      return allModels.filter((m) => m.model.toLowerCase().includes(trimmedKeyword));
    }
    return showAllModels ? allModels : allModels.slice(0, DEFAULT_CARD_LIMIT);
  }, [allModels, trimmedKeyword, showAllModels]);

  const rankIndexMap = useMemo(() => {
    const map = new Map<string, number>();
    allModels.forEach((m, idx) => map.set(m.model, idx));
    return map;
  }, [allModels]);

  const seriesByModel = useMemo(() => {
    const map: Record<string, DayPoint[]> = {};
    for (const m of allModels) {
      const mMap = byModelDay.get(m.model);
      map[m.model] = activeDates.map((date, idx) => {
        if (idx >= elapsedDays) {
          return { date: date.slice(5), cost: null, requests: null };
        }
        const cell = mMap?.get(date);
        return {
          date: date.slice(5),
          cost: cell ? parseFloat(cell.cost.toFixed(6)) : 0,
          requests: cell ? cell.requests : 0,
        };
      });
    }
    return map;
  }, [allModels, byModelDay, activeDates, elapsedDays]);

  const selectedModelSet = useMemo(() => new Set(selectedModels), [selectedModels]);

  const visibleModelsCostSum = useMemo(
    () => visibleModels.reduce((sum, m) => sum + (Number(m.total_cost) || 0), 0),
    [visibleModels],
  );
  const hiddenModelCount = !trimmedKeyword ? Math.max(0, totalSiteModels - visibleModels.length) : 0;
  const hiddenModelCost = Math.max(0, overviewTotals.cost - visibleModelsCostSum);

  const rangeControls = (
    <div className="flex flex-wrap items-center gap-2">
      <Button
        size="small"
        type={range.mode === 'month' ? 'primary' : 'default'}
        onClick={() => selectRange({ mode: 'month' })}
      >
        {t('dashboard.usage_area_range_month', '当月')}
      </Button>
      {(
        [
          { days: 7, label: t('dashboard.usage_area_range_7d', '最近 7 天') },
          { days: 30, label: t('dashboard.usage_area_range_30d', '最近 30 天') },
          { days: 90, label: t('dashboard.usage_area_range_90d', '最近 3 个月') },
        ] as const
      ).map((item) => (
        <Button
          key={item.days}
          size="small"
          type={range.mode === 'days' && range.days === item.days ? 'primary' : 'default'}
          onClick={() => selectRange({ mode: 'days', days: item.days })}
        >
          {item.label}
        </Button>
      ))}
      <InputNumber
        size="small"
        min={1}
        max={90}
        precision={0}
        value={range.mode === 'days' ? range.days : elapsedDays}
        aria-label={t('dashboard.usage_area_title', '用量趋势')}
        suffix={t('common.days', '天')}
        onChange={(value) => {
          if (value === null || value === undefined) {
            selectRange({ mode: 'month' });
            return;
          }
          const num = Number(value);
          if (Number.isFinite(num) && num >= 1) {
            selectRange({ mode: 'days', days: Math.min(90, Math.max(1, Math.round(num))) });
          }
        }}
        style={{ width: 96 }}
      />
    </div>
  );

  return (
    <ErrorBoundary>
      <div style={{ animation: 'fadeIn 0.2s' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 24, flexWrap: 'wrap' }}>
          <Button icon={<ArrowLeftOutlined />} onClick={onBack}>{t('common.back', '返回')}</Button>
          <Title level={5} style={{ margin: 0, fontSize: 16, whiteSpace: 'nowrap' }}>
            {t('dashboard.model_distribution_trend', {
              range: rangeLabel,
              defaultValue: `模型分布 (按成本) - ${rangeLabel}趋势`,
            })}
          </Title>
          <Input
            allowClear
            prefix={<SearchOutlined style={{ color: 'var(--muted-foreground)' }} />}
            placeholder={t('models.search_placeholder', '搜索模型...')}
            value={modelKeyword}
            onChange={(e) => setModelKeyword(e.target.value)}
            style={{ width: 220 }}
          />
          {selectedModels.length > 0 && (
            <Button size="small" onClick={() => setSelectedModels([])}>
              {t('dashboard.back_to_site_total', {
                count: selectedModels.length,
                defaultValue: `已选 ${selectedModels.length} 个模型 · 返回全站汇总`,
              })}
            </Button>
          )}
        </div>

        {activeData ? (
          <>
            {selectedModels.length > 0 ? (
              <div className="mb-4 flex flex-col rounded-xl border border-border bg-[#fafafa] text-card-foreground shadow-sm dark:bg-[#141414]">
                <div className="flex flex-col items-stretch border-b border-border lg:flex-row">
                  <div className="flex min-w-0 flex-1 flex-col justify-between gap-3 px-4 py-4 sm:px-6 sm:py-5">
                    <div className="grid min-w-0 gap-1">
                      <Title level={5} style={{ margin: 0, fontWeight: 500 }}>
                        {t('dashboard.selected_models_trend', {
                          count: selectedModels.length,
                          defaultValue: `已选模型趋势 (${selectedModels.length})`,
                        })}
                      </Title>
                      <Text type="secondary" style={{ fontSize: 13 }}>
                        {activeOverview === 'cost' ? (
                          <>
                            {t('dashboard.usage_area_desc', {
                              range: rangeLabel,
                              defaultValue: `展示${rangeLabel}各模型消费金额`,
                            })}
                            <RollingCost symbol={currencySymbol} value={selectedTotalCost} />
                          </>
                        ) : (
                          <>
                            {t('dashboard.selected_requests_desc', {
                              range: rangeLabel,
                              defaultValue: `展示${rangeLabel}已选模型请求次数`,
                            })}
                            <span className="ml-2 font-medium tabular-nums text-foreground">
                              {selectedTotalRequests.toLocaleString()}
                            </span>
                          </>
                        )}
                      </Text>
                    </div>
                    {rangeControls}
                  </div>
                  <div className="flex border-t border-border lg:border-t-0 lg:border-l">
                    {(
                      [
                        {
                          key: 'cost' as const,
                          label: costLabel,
                          value: `${currencySymbol}${selectedTotalCost.toFixed(3)}`,
                        },
                        {
                          key: 'requests' as const,
                          label: requestsLabel,
                          value: selectedTotalRequests.toLocaleString(),
                        },
                      ]
                    ).map((item) => (
                      <button
                        key={item.key}
                        type="button"
                        data-active={activeOverview === item.key}
                        className="relative flex flex-1 cursor-pointer flex-col justify-center gap-1 px-6 py-4 text-left even:border-l even:border-border sm:px-8 sm:py-6 data-[active=true]:bg-muted/50"
                        onClick={() => setActiveOverview(item.key)}
                      >
                        <span className="text-xs text-muted-foreground">{item.label}</span>
                        <span className="text-lg font-bold leading-none tabular-nums sm:text-2xl">
                          {item.value}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
                <div className="px-2 pt-4 pb-4 sm:px-6 sm:pt-6">
                  <Spin spinning={chartLoading}>
                    <div className="h-[250px] w-full [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none">
                      <ResponsiveContainer width="100%" height="100%">
                        <AreaChart
                          data={areaRows}
                          margin={{ left: 8, right: 12, top: 8 }}
                          accessibilityLayer={false}
                          style={{ outline: 'none' }}
                        >
                          <defs>
                            {areaSeries.map((item) => (
                              <linearGradient
                                key={item.key}
                                id={`modelDistUsageFill-${item.key}`}
                                x1="0"
                                y1="0"
                                x2="0"
                                y2="1"
                              >
                                <stop offset="5%" stopColor={item.color} stopOpacity={0.8} />
                                <stop offset="95%" stopColor={item.color} stopOpacity={0.1} />
                              </linearGradient>
                            ))}
                          </defs>
                          <CartesianGrid vertical={false} stroke="var(--border-custom)" />
                          <YAxis
                            domain={[0, 'auto']}
                            allowDataOverflow={false}
                            allowDecimals={activeOverview === 'cost'}
                            tickLine={false}
                            axisLine={false}
                            tickMargin={8}
                            width={areaYAxisWidth}
                            tick={{ fontSize: 12, fill: 'var(--muted-foreground)' }}
                            tickFormatter={(value: number) =>
                              activeOverview === 'cost'
                                ? formatAxisCost(value, currencySymbol, areaYDigits)
                                : formatAxisRequests(value)
                            }
                          />
                          <XAxis
                            dataKey="date"
                            tickLine={false}
                            axisLine={false}
                            tickMargin={8}
                            minTickGap={32}
                            tick={{ fontSize: 12, fill: 'var(--muted-foreground)' }}
                            tickFormatter={(value: string) => dayjs(value).format('MM-DD')}
                          />
                          <Tooltip
                            cursor={false}
                            wrapperStyle={TOOLTIP_WRAPPER_STYLE}
                            content={(props) => (
                              <UsageTooltip
                                active={props.active}
                                payload={props.payload as readonly { payload?: ChartRow }[] | undefined}
                                label={props.label as string | undefined}
                                series={areaSeries}
                                totalLabel={totalLabel}
                                currencySymbol={currencySymbol}
                                metric={activeOverview}
                              />
                            )}
                          />
                          {areaSeries.map((item) => (
                            <Area
                              key={item.key}
                              dataKey={item.key}
                              name={item.label}
                              type="monotone"
                              fill={`url(#modelDistUsageFill-${item.key})`}
                              stroke={item.color}
                              strokeWidth={1}
                              stackId="usage"
                              dot={elapsedDays === 1 ? { r: 3 } : false}
                            />
                          ))}
                        </AreaChart>
                      </ResponsiveContainer>
                    </div>
                    <div className="flex flex-wrap items-center justify-center gap-x-3 gap-y-1.5 pt-2 text-[11px] leading-none">
                      {areaSeries.map((item) => (
                        <span
                          key={item.key}
                          className="inline-flex max-w-full items-center gap-1 text-muted-foreground"
                        >
                          <span
                            className="h-1.5 w-1.5 shrink-0 rounded-[2px]"
                            style={{ backgroundColor: item.color }}
                          />
                          <span className="truncate">{item.label}</span>
                          <button
                            type="button"
                            aria-label={`${t('common.delete', '删除')} ${item.label}`}
                            onClick={() => toggleModel(item.label)}
                            className="inline-flex shrink-0 cursor-pointer items-center rounded p-0.5 text-muted-foreground/70 transition-colors hover:bg-muted hover:text-foreground"
                          >
                            <X className="size-3" />
                          </button>
                        </span>
                      ))}
                      <button
                        type="button"
                        onClick={() => setSelectedModels(visibleModels.map((m) => m.model))}
                        className="inline-flex shrink-0 cursor-pointer items-center gap-0.5 rounded border border-border/70 px-1.5 py-0.5 text-[11px] leading-none text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                      >
                        <Check className="size-3" />
                        <span>{t('common.select_all', '全选')}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setSelectedModels([])}
                        className="inline-flex shrink-0 cursor-pointer items-center gap-0.5 rounded border border-border/70 px-1.5 py-0.5 text-[11px] leading-none text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                      >
                        <X className="size-3" />
                        <span>{t('common.delete_all', '全部删除')}</span>
                      </button>
                    </div>
                  </Spin>
                </div>
              </div>
            ) : (
              <div className="mb-4 flex flex-col rounded-xl border border-border bg-[#fafafa] text-card-foreground shadow-sm dark:bg-[#141414]">
                <div className="flex flex-col items-stretch border-b border-border lg:flex-row">
                  <div className="flex min-w-0 flex-1 flex-col justify-between gap-3 px-4 py-4 sm:px-6 sm:py-5">
                    <div className="grid min-w-0 gap-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-base font-semibold leading-none tracking-tight">
                          {t('dashboard.trend_range_title', {
                            range: rangeLabel,
                            defaultValue: `${rangeLabel}数据趋势`,
                          })}
                        </span>
                        {activeDayPoint && (
                          <button
                            type="button"
                            onClick={() => setActiveDate('')}
                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-muted/60 px-2 py-0.5 text-xs text-foreground transition-colors hover:bg-muted"
                          >
                            <span className="font-medium tabular-nums">{activeDayPoint.date}</span>
                            <span className="text-muted-foreground">·</span>
                            <span className="tabular-nums">
                              {currencySymbol}
                              {parseFloat((activeDayPoint.cost ?? 0).toFixed(6))}
                            </span>
                            <span className="text-muted-foreground">·</span>
                            <span className="tabular-nums">
                              {(activeDayPoint.requests ?? 0).toLocaleString()}{' '}
                              {t('dashboard.times_unit', '次')}
                            </span>
                            <X className="size-3 text-muted-foreground" />
                          </button>
                        )}
                      </div>
                      <p className="m-0 text-sm text-muted-foreground">
                        {t('dashboard.trend_range_desc', {
                          range: rangeLabel,
                          defaultValue: `按请求次数与预估成本查看${rangeLabel}消耗`,
                        })}
                      </p>
                    </div>
                    {rangeControls}
                  </div>
                  <div className="flex border-t border-border lg:border-t-0 lg:border-l">
                    {(
                      [
                        {
                          key: 'cost' as const,
                          label: costLabel,
                          value: `${currencySymbol}${overviewTotals.cost.toFixed(3)}`,
                        },
                        {
                          key: 'requests' as const,
                          label: requestsLabel,
                          value: overviewTotals.requests.toLocaleString(),
                        },
                      ]
                    ).map((item) => (
                      <button
                        key={item.key}
                        type="button"
                        data-active={activeOverview === item.key}
                        className="relative flex flex-1 cursor-pointer flex-col justify-center gap-1 px-6 py-4 text-left even:border-l even:border-border sm:px-8 sm:py-6 data-[active=true]:bg-muted/50"
                        onClick={() => setActiveOverview(item.key)}
                      >
                        <span className="text-xs text-muted-foreground">{item.label}</span>
                        <span className="text-lg font-bold leading-none tabular-nums sm:text-3xl">
                          {item.value}
                        </span>
                      </button>
                    ))}
                  </div>
                </div>
                <div className="px-2 pt-4 pb-4 sm:p-6">
                  <Spin spinning={chartLoading}>
                    <div className="h-[250px] w-full [&_.recharts-responsive-container]:outline-none [&_.recharts-surface]:outline-none [&_.recharts-wrapper]:outline-none [&_.recharts-wrapper:focus]:outline-none [&_.recharts-wrapper:focus-visible]:outline-none">
                      <ResponsiveContainer width="100%" height="100%">
                        <BarChart
                          accessibilityLayer={false}
                          data={overviewSeries}
                          margin={{ left: 8, right: 12, top: 8 }}
                          style={{ outline: 'none' }}
                        >
                          <CartesianGrid vertical={false} stroke="var(--border-custom)" />
                          <YAxis
                            domain={[0, 'auto']}
                            allowDataOverflow={false}
                            allowDecimals={activeOverview === 'cost'}
                            tickLine={false}
                            axisLine={false}
                            tickMargin={8}
                            width={overviewAxisWidth}
                            tick={{ fontSize: 10, fill: 'var(--muted-foreground)' }}
                            tickFormatter={(value: number) =>
                              activeOverview === 'cost'
                                ? formatAxisCost(value, currencySymbol, overviewCostDigits)
                                : formatAxisRequests(value)
                            }
                          />
                          <XAxis
                            dataKey="date"
                            tickLine={false}
                            axisLine={false}
                            tickMargin={8}
                            minTickGap={24}
                            tick={{ fontSize: 10, fill: 'var(--muted-foreground)' }}
                          />
                          <Tooltip
                            cursor={false}
                            wrapperStyle={TOOLTIP_WRAPPER_STYLE}
                            content={(props) => (
                              <ChartTooltipBox
                                active={props.active}
                                payload={
                                  props.payload as unknown as Array<{
                                    value?: number | null;
                                    color?: string;
                                    fill?: string;
                                  }>
                                }
                                label={props.label as string | undefined}
                                valueLabel={activeOverview === 'cost' ? costLabel : requestsLabel}
                                formatValue={(v) =>
                                  activeOverview === 'cost'
                                    ? `${currencySymbol}${parseFloat(v.toFixed(6))}`
                                    : Math.round(v).toLocaleString()
                                }
                              />
                            )}
                          />
                          <Bar
                            dataKey={activeOverview}
                            fill={activeOverview === 'cost' ? 'var(--chart-2)' : 'var(--chart-1)'}
                            radius={4}
                            maxBarSize={36}
                            className="cursor-pointer"
                            onClick={(row) => {
                              const date = barDate(row);
                              if (!date) return;
                              setActiveDate((prev) => (prev === date ? '' : date));
                            }}
                          >
                            {highlightedDate
                              ? overviewSeries.map((d) => (
                                  <Cell
                                    key={d.date}
                                    fill={
                                      activeOverview === 'cost' ? 'var(--chart-2)' : 'var(--chart-1)'
                                    }
                                    fillOpacity={d.date !== highlightedDate ? 0.25 : 1}
                                  />
                                ))
                              : null}
                          </Bar>
                        </BarChart>
                      </ResponsiveContainer>
                    </div>
                  </Spin>
                </div>
              </div>
            )}

            {(hiddenModelCount > 0 || allModels.length > DEFAULT_CARD_LIMIT) && !trimmedKeyword && (
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-muted-foreground">
                <span>
                  {hiddenModelCount > 0
                    ? t('dashboard.site_models_summary_with_tail', {
                        total: totalSiteModels,
                        shown: visibleModels.length,
                        rest: hiddenModelCount,
                        cost: `${currencySymbol}${parseFloat(hiddenModelCost.toFixed(6))}`,
                        defaultValue: `全站共 ${totalSiteModels} 个模型 · 当前展示成本前 ${visibleModels.length} 个（其余 ${hiddenModelCount} 个模型合计 ${currencySymbol}${parseFloat(hiddenModelCost.toFixed(6))}，已计入上方全站汇总）`,
                      })
                    : t('dashboard.site_models_summary_all', {
                        total: totalSiteModels,
                        defaultValue: `已展示全部 ${totalSiteModels} 个模型（点击卡片可单独对比所选模型趋势）`,
                      })}
                </span>
                {allModels.length > DEFAULT_CARD_LIMIT && (
                  <Button
                    type="link"
                    size="small"
                    style={{ padding: 0, height: 'auto', fontSize: 12 }}
                    onClick={() => setShowAllModels((prev) => !prev)}
                  >
                    {showAllModels
                      ? t('dashboard.collapse_top_models', {
                          limit: DEFAULT_CARD_LIMIT,
                          defaultValue: `收起至前 ${DEFAULT_CARD_LIMIT} 个`,
                        })
                      : t('dashboard.expand_more_models', {
                          count: allModels.length,
                          defaultValue: `展开全部 ${allModels.length} 个模型`,
                        })}
                  </Button>
                )}
              </div>
            )}

            {visibleModels.length > 0 ? (
              <div
                className={`grid gap-3 ${
                  allModels.length === 1
                    ? 'grid-cols-1'
                    : allModels.length === 2
                      ? 'grid-cols-1 sm:grid-cols-2'
                      : allModels.length === 3
                        ? 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3'
                        : allModels.length === 4
                          ? 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-4'
                          : 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-5'
                }`}
              >
                {visibleModels.map((m, index) => {
                  const origIndex = rankIndexMap.get(m.model) ?? index;
                  return (
                    <ModelTrendCard
                      key={m.model}
                      model={m.model}
                      totalCost={m.total_cost}
                      count={m.count}
                      rank={origIndex + 1}
                      fill={CHART_COLORS[origIndex % CHART_COLORS.length]}
                      series={seriesByModel[m.model] ?? EMPTY_SERIES}
                      currencySymbol={currencySymbol}
                      costLabel={costLabel}
                      isSelected={selectedModelSet.has(m.model)}
                      highlightedDate={highlightedDate}
                      onToggle={toggleModel}
                    />
                  );
                })}
              </div>
            ) : (
              <div className="flex min-h-[200px] items-center justify-center rounded-xl border border-dashed border-border text-sm text-muted-foreground">
                {allModels.length === 0
                  ? t('dashboard.no_data', '暂无数据')
                  : t('common.no_matching_models', '未找到匹配的模型')}
              </div>
            )}
          </>
        ) : (
          <div className="flex min-h-[360px] items-center justify-center rounded-xl border border-border bg-[#fafafa] text-muted-foreground dark:bg-[#141414]">
            {loading ? <Spin size="large" /> : t('dashboard.no_data')}
          </div>
        )}
      </div>
    </ErrorBoundary>
  );
};

export default ModelDistribution30d;
