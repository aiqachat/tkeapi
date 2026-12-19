import React, { useState, useEffect, useMemo, useCallback, useRef, useDeferredValue } from 'react';
import { Input, Tooltip, Empty, Button } from 'antd';
import {
  SearchOutlined,
  UnorderedListOutlined,
  AppstoreOutlined,
  ReloadOutlined,
  StarOutlined,
  StarFilled,
  SwapOutlined,
  CalendarOutlined,
  CaretUpOutlined,
  CaretDownOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { DiscountSparkline, SparklineGradients, useQuotePolarity, sparklineColors } from './DiscountSparkline';
import { fetchMarketplaceLiveQuotes, liveQuoteTrend } from './liveQuoteTrend';
import { formatApiDateTime, parseApiTimeAsUtc } from '../../../utils/timedisplay';
import { marketplaceQuoteGroupResolver } from './marketplaceModelRoutes';
import type { PriceHistoryConfig } from './priceHistoryConfig';

interface LiveQuotesPageProps {
  config: PriceHistoryConfig;
  models: any[];
  groupedModels: any[];
  isLight: boolean;
  isXs: boolean;
  c: any;
  gridMaxWidth: number;
  gridTemplateColumns: string;
  gridGap: number;
  scrollRootRef?: React.RefObject<HTMLElement | null>;
  lobeIconSrc: (
    logo?: string | null,
    providerLogo?: string | null,
    fallbackName?: string | null,
  ) => string;
  handleLobeIconError: (e: React.SyntheticEvent<HTMLImageElement>) => void;
  getLogoFilter: (logoName: string | undefined, isLight: boolean, resolvedSrc?: string) => string;
  displayClassName: (name?: string, nameEn?: string, fallback?: string) => string;
  formatDiscountBadgeText: (discount: number) => string;
  renderCopyButton: (modelId: string) => React.ReactNode;
  onSelectModel: (model: any) => void;
  onViewAllModels: () => void;
  previewLevelId?: number | null;
}

type BoardTabKey = 'movers' | 'all_board' | 'drops' | 'calendar' | 'watchlist';
type SortField = 'time' | 'discount' | 'delta';
type SortOrder = 'asc' | 'desc';

const WATCHLIST_STORAGE_KEY = 'mp_live_quotes_watchlist_v1';
const LIVE_QUOTES_BATCH = 40;
const MONO_FONT =
  'ui-monospace, SFMono-Regular, "SF Pro Display", Menlo, Monaco, Consolas, monospace';

function calcDeltaPct(prev: number, curr: number): number {
  if (Math.abs(curr - prev) <= 1e-6) return 0;
  if (prev <= 1e-6) return curr > 1e-6 ? 100 : 0;
  return ((curr - prev) / prev) * 100;
}

function parseTimestampMs(raw?: string | null): number {
  if (!raw) return 0;
  const d = parseApiTimeAsUtc(raw);
  if (!d) return 0;
  const t = d.valueOf();
  return Number.isFinite(t) ? t : 0;
}

interface QuoteBoardRow {
  rowKey: string;
  watchKey: string;
  modelNumericId: number;
  variant: any | null;
  groupModel: any | null;
  displayName: string;
  callModelId: string;
  providerLabel: string;
  rawTypeName: string;
  typeLabel: string;
  prevDisc: number;
  currDisc: number;
  liveDisc: number;
  userExclusiveDisc: number | null;
  deltaPct: number;
  changeDirection: 'down' | 'up' | 'steady';
  sparkPoints: number[];
  changeCount: number;
  changedAt: string | null;
  changedAtMs: number;
}

const LiveQuotesPage: React.FC<LiveQuotesPageProps> = ({
  config,
  models,
  groupedModels,
  isLight,
  isXs,
  c,
  gridMaxWidth,
  gridTemplateColumns,
  gridGap,
  scrollRootRef,
  lobeIconSrc,
  handleLobeIconError,
  getLogoFilter,
  displayClassName,
  formatDiscountBadgeText,
  renderCopyButton,
  onSelectModel,
  onViewAllModels,
  previewLevelId,
}) => {
  const { t: tp } = useTranslation('model_marketplace');
  const [loading, setLoading] = useState<boolean>(true);
  const [refreshing, setRefreshing] = useState<boolean>(false);
  const [items, setItems] = useState<any[]>([]);
  const [sparklinesMap, setSparklinesMap] = useState<Record<string, number[]>>({});
  const [lastCheckAt, setLastCheckAt] = useState<string | null>(null);

  const [boardTab, setBoardTab] = useState<BoardTabKey>('movers');
  const [keyword, setKeyword] = useState<string>('');
  const deferredKeyword = useDeferredValue(keyword);
  const [selectedTypeKey, setSelectedTypeKey] = useState<string | null>(null);
  const [sortField, setSortField] = useState<SortField>('time');
  const [sortOrder, setSortOrder] = useState<SortOrder>('desc');
  const [visibleCount, setVisibleCount] = useState<number>(LIVE_QUOTES_BATCH);
  const loadMoreRef = useRef<HTMLDivElement>(null);

  const [viewMode, setViewMode] = useState<'list' | 'card'>(
    config.live_quotes_default_view === 'card' ? 'card' : 'list',
  );
  const [userToggledView, setUserToggledView] = useState<boolean>(false);

  const [watchlist, setWatchlist] = useState<string[]>(() => {
    try {
      const saved = localStorage.getItem(WATCHLIST_STORAGE_KEY);
      const parsed = saved ? JSON.parse(saved) : [];
      return Array.isArray(parsed) ? parsed.map(String) : [];
    } catch {
      return [];
    }
  });

  const [polarity, togglePolarity] = useQuotePolarity();

  useEffect(() => {
    if (!userToggledView) {
      setViewMode(config.live_quotes_default_view === 'card' ? 'card' : 'list');
    }
  }, [config.live_quotes_default_view, userToggledView]);

  const watchlistSet = useMemo(() => new Set(watchlist), [watchlist]);

  const toggleWatch = useCallback((watchKey: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setWatchlist((prev) => {
      const exists = prev.includes(watchKey);
      const next = exists ? prev.filter((k) => k !== watchKey) : [watchKey, ...prev];
      try {
        localStorage.setItem(WATCHLIST_STORAGE_KEY, JSON.stringify(next));
      } catch {
        /* ignore storage quota */
      }
      return next;
    });
  }, []);

  const fetchLiveQuotes = useCallback(
    async (manual = false) => {
      try {
        if (manual) {
          setRefreshing(true);
        } else {
          setLoading(true);
        }
        const res = await fetchMarketplaceLiveQuotes(undefined, previewLevelId, config.live_quotes_limit);
        setItems(res.items);
        setSparklinesMap(res.sparklines);
        setLastCheckAt(res.last_check_at);
      } catch (e) {
        console.error('加载实时报价数据失败', e);
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [
      config.live_quotes_days,
      config.live_quotes_limit,
      config.live_quotes_change_scope,
      config.live_quotes_dedup_model,
      previewLevelId,
    ],
  );

  useEffect(() => {
    fetchLiveQuotes(false);
  }, [fetchLiveQuotes]);

  const colors = sparklineColors(isLight, polarity);
  const { down: downColor, up: upColor } = colors;
  const downPillBg = polarity === 'benefit' ? '#0ecb81' : '#f6465d';
  const upPillBg = polarity === 'benefit' ? '#f6465d' : '#0ecb81';
  const steadyPillBg = isLight ? '#e2e8f0' : 'rgba(255,255,255,0.08)';
  const steadyPillText = isLight ? '#475569' : 'rgba(255,255,255,0.68)';

  const formatZheMain = useCallback(
    (mult: number): string => {
      if (mult <= 0) return tp('free', '免费');
      if (Math.abs(mult - 1) <= 1e-6) return tp('discount_axis_full', '10折');
      return formatDiscountBadgeText(mult);
    },
    [tp, formatDiscountBadgeText],
  );

  const formatRelativeAge = useCallback(
    (iso?: string | null): string => {
      if (!iso) return tp('live_quotes_steady_tag', '企稳');
      const ts = parseTimestampMs(iso);
      if (!ts) return '-';
      const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
      if (diffSec < 3600) {
        const mins = Math.max(1, Math.floor(diffSec / 60));
        return tp('live_quotes_ago_mins', '{{n}}分钟前', { n: mins });
      }
      if (diffSec < 86400) {
        const hrs = Math.floor(diffSec / 3600);
        return tp('live_quotes_ago_hours', '{{n}}小时前', { n: hrs });
      }
      const days = Math.floor(diffSec / 86400);
      if (days <= 30) {
        return tp('live_quotes_ago_days', '{{n}}天前', { n: days });
      }
      return formatApiDateTime(iso, 'MM-DD');
    },
    [tp],
  );

  const formatDeltaPillText = useCallback(
    (row: QuoteBoardRow): string => {
      if (row.changeDirection === 'steady') return '0.00%';
      if (row.currDisc <= 0) return `-100%`;
      const absVal = Math.abs(row.deltaPct);
      const decimals = absVal >= 100 ? 1 : 2;
      const sign = row.deltaPct > 0 ? '+' : '-';
      return `${sign}${absVal.toFixed(decimals)}%`;
    },
    [],
  );

  const modelIndex = useMemo(() => {
    const byId = new Map<number, any>();
    const byMid = new Map<string, any>();
    const byKey = new Map<string, any>();
    for (const m of models) {
      const numId = Number(m.id);
      if (Number.isFinite(numId) && numId > 0) byId.set(numId, m);
      if (m.mid) byMid.set(String(m.mid).toLowerCase(), m);
      if (m.model_id) {
        const k = String(m.model_id).toLowerCase();
        if (!byKey.has(k)) byKey.set(k, m);
      }
    }
    return { byId, byMid, byKey, resolveGroup: marketplaceQuoteGroupResolver(groupedModels) };
  }, [models, groupedModels]);

  // 解析全部历史变动事件（供「异动行情」「降幅红利」「调价日历」共用）
  const eventRows = useMemo<QuoteBoardRow[]>(() => {
    const countByModel = new Map<string, number>();
    for (const it of items) {
      const k = it.model_id ? String(it.model_id) : String(it.mid || it.model_key || '');
      countByModel.set(k, (countByModel.get(k) || 0) + 1);
    }

    return items.map((item, idx) => {
      const numModelId = Number(item.model_id) || 0;
      const variant =
        (numModelId > 0 ? modelIndex.byId.get(numModelId) : undefined) ||
        (item.mid ? modelIndex.byMid.get(String(item.mid).toLowerCase()) : undefined) ||
        (item.model_key ? modelIndex.byKey.get(String(item.model_key).toLowerCase()) : undefined) ||
        null;

      const groupModel = modelIndex.resolveGroup(variant, item);

      const sparkFromApi = numModelId > 0 ? sparklinesMap[String(numModelId)] : undefined;
      const { prevDisc, currDisc, sparkPoints, changeDirection } = liveQuoteTrend(sparkFromApi, item);
      const liveDisc =
        variant &&
        Number(variant.global_discount_enabled) === 1 &&
        variant.global_discount !== undefined &&
        variant.global_discount !== null &&
        Number.isFinite(Number(variant.global_discount))
          ? Math.max(0, Number(variant.global_discount))
          : variant
            ? 1
            : currDisc;

      const userExclusiveDisc =
        variant &&
        variant.user_model_discount !== undefined &&
        variant.user_model_discount !== null &&
        Number.isFinite(Number(variant.user_model_discount)) &&
        Number(variant.user_model_discount) > 0
          ? Number(variant.user_model_discount)
          : variant &&
              variant.site_floor_discount !== undefined &&
              variant.site_floor_discount !== null &&
              Number.isFinite(Number(variant.site_floor_discount)) &&
              Number(variant.site_floor_discount) >= 0 &&
              Math.abs(Number(variant.site_floor_discount) - 1) > 1e-6
            ? Number(variant.site_floor_discount)
            : null;

      const deltaPct = calcDeltaPct(prevDisc, currDisc);
      const displayName =
        variant?.name ||
        item.model_name ||
        variant?.original_id ||
        item.original_id ||
        item.model_key ||
        '-';
      const callModelId = variant?.model_id || item.model_key || item.original_id || '';
      const providerLabel = displayClassName(
        variant?.provider_name || item.provider_name,
        variant?.provider_name_en,
        variant?.provider_name || item.provider_name || '',
      );
      const rawTypeName = variant?.type_name || item.type_name || '';
      const typeLabel = displayClassName(rawTypeName, variant?.type_name_en, rawTypeName);

      const changeCount =
        Array.isArray(sparkFromApi) && sparkFromApi.length >= 2
          ? sparkFromApi.length - 1
          : countByModel.get(numModelId ? String(numModelId) : callModelId) || 1;

      const resolvedMid = variant?.mid || item.mid || '';
      const watchKey =
        numModelId > 0
          ? `id:${numModelId}`
          : resolvedMid
            ? `mid:${String(resolvedMid).toLowerCase()}`
            : `key:${callModelId || displayName}`;

      return {
        rowKey: `ev-${item.id || idx}`,
        watchKey,
        modelNumericId: numModelId,
        variant,
        groupModel,
        displayName,
        callModelId,
        providerLabel,
        rawTypeName,
        typeLabel,
        prevDisc,
        currDisc,
        liveDisc,
        userExclusiveDisc,
        deltaPct,
        changeDirection,
        sparkPoints,
        changeCount,
        changedAt: item.created_at || null,
        changedAtMs: parseTimestampMs(item.created_at),
      };
    });
  }, [items, modelIndex, sparklinesMap, displayClassName]);

  // 按模型合并最新异动（供盘口去重与全站大盘叠加异动状态）
  const latestMoverByModelKey = useMemo(() => {
    const map = new Map<string, QuoteBoardRow>();
    for (const row of eventRows) {
      if (!map.has(row.watchKey)) {
        map.set(row.watchKey, row);
      }
    }
    return map;
  }, [eventRows]);

  // 单模型构建盘口行辅助函数（按需惰性调用，避免几千个模型在非全站盘口 Tab 下提前分配对象）
  const buildMarketRowFromModel = useCallback(
    (m: any, idx: number): QuoteBoardRow => {
      const numId = Number(m.id) || 0;
      const watchKey =
        numId > 0
          ? `id:${numId}`
          : m.mid
            ? `mid:${String(m.mid).toLowerCase()}`
            : `key:${m.model_id || m.name || idx}`;
      const mover = latestMoverByModelKey.get(watchKey);
      if (mover) {
        return {
          ...mover,
          rowKey: `mk-${watchKey}`,
        };
      }
      const groupModel = modelIndex.resolveGroup(m);
      const liveDisc =
        Number(m.global_discount_enabled) === 1 &&
        m.global_discount !== undefined &&
        m.global_discount !== null &&
        Number.isFinite(Number(m.global_discount))
          ? Math.max(0, Number(m.global_discount))
          : 1;
      const userExclusiveDisc =
        m.user_model_discount !== undefined &&
        m.user_model_discount !== null &&
        Number.isFinite(Number(m.user_model_discount)) &&
        Number(m.user_model_discount) > 0
          ? Number(m.user_model_discount)
          : m.site_floor_discount !== undefined &&
              m.site_floor_discount !== null &&
              Number.isFinite(Number(m.site_floor_discount)) &&
              Number(m.site_floor_discount) >= 0 &&
              Math.abs(Number(m.site_floor_discount) - 1) > 1e-6
            ? Number(m.site_floor_discount)
            : null;
      const sparkFromApi = numId > 0 ? sparklinesMap[String(numId)] : undefined;
      const { prevDisc, sparkPoints, changeDirection } = liveQuoteTrend(sparkFromApi, liveDisc);
      const deltaPct = calcDeltaPct(prevDisc, liveDisc);

      return {
        rowKey: `mk-${watchKey}`,
        watchKey,
        modelNumericId: numId,
        variant: m,
        groupModel,
        displayName: m.name || m.original_id || m.model_id || '-',
        callModelId: m.model_id || m.original_id || '',
        providerLabel: displayClassName(m.provider_name, m.provider_name_en, m.provider_name || ''),
        rawTypeName: m.type_name || '',
        typeLabel: displayClassName(m.type_name, m.type_name_en, m.type_name || ''),
        prevDisc,
        currDisc: liveDisc,
        liveDisc,
        userExclusiveDisc,
        deltaPct,
        changeDirection,
        sparkPoints,
        changeCount:
          sparkPoints.length >= 2 && changeDirection !== 'steady' ? sparkPoints.length - 1 : 0,
        changedAt: null,
        changedAtMs: 0,
      };
    },
    [latestMoverByModelKey, modelIndex, sparklinesMap, displayClassName],
  );

  // 全站大盘行（仅在用户切换到「全站盘口」Tab 时惰性构建，几千模型下首屏零额外分配）
  const allMarketRows = useMemo<QuoteBoardRow[]>(() => {
    if (boardTab !== 'all_board') return [];
    return models.map((m, idx) => buildMarketRowFromModel(m, idx));
  }, [boardTab, models, buildMarketRowFromModel]);

  // 异动报价榜默认数据源
  const moverBoardRows = useMemo<QuoteBoardRow[]>(() => {
    if (config.live_quotes_dedup_model) {
      return Array.from(latestMoverByModelKey.values());
    }
    return eventRows;
  }, [config.live_quotes_dedup_model, latestMoverByModelKey, eventRows]);

  const dropsRows = useMemo<QuoteBoardRow[]>(() => {
    return Array.from(latestMoverByModelKey.values()).filter((r) => r.changeDirection === 'down');
  }, [latestMoverByModelKey]);

  // 自选列表 O(W) 哈希直查构建，不遍历几千个全量模型
  const watchlistRows = useMemo<QuoteBoardRow[]>(() => {
    const out: QuoteBoardRow[] = [];
    for (let i = 0; i < watchlist.length; i += 1) {
      const wk = watchlist[i];
      const mover = latestMoverByModelKey.get(wk);
      if (mover) {
        out.push(mover);
        continue;
      }
      if (wk.startsWith('id:')) {
        const idNum = Number(wk.slice(3));
        const m = Number.isFinite(idNum) ? modelIndex.byId.get(idNum) : undefined;
        if (m) out.push(buildMarketRowFromModel(m, i));
      } else if (wk.startsWith('key:')) {
        const rawKey = wk.slice(4).toLowerCase();
        const m = modelIndex.byKey.get(rawKey);
        if (m) out.push(buildMarketRowFromModel(m, i));
      }
    }
    return out;
  }, [watchlist, latestMoverByModelKey, modelIndex, buildMarketRowFromModel]);

  // 全场折扣指数与统计概览（零中间数组/对象分配，单次数值循环 O(N) 极速汇总）
  const marketStats = useMemo(() => {
    let downCount = 0;
    let upCount = 0;
    for (let i = 0; i < eventRows.length; i += 1) {
      const dir = eventRows[i].changeDirection;
      if (dir === 'down') downCount += 1;
      else if (dir === 'up') upCount += 1;
    }

    const totalModels = models.length;
    let sumDisc = 0;
    let discountedModelsCount = 0;
    let minLiveDisc: number | null = null;
    for (let i = 0; i < totalModels; i += 1) {
      const m = models[i];
      const d =
        Number(m.global_discount_enabled) === 1 &&
        m.global_discount !== undefined &&
        m.global_discount !== null &&
        Number.isFinite(Number(m.global_discount))
          ? Math.max(0, Number(m.global_discount))
          : 1;
      sumDisc += d;
      if (d < 1 - 1e-6) discountedModelsCount += 1;
      if (minLiveDisc === null || d < minLiveDisc) minLiveDisc = d;
    }
    const avgDisc = totalModels > 0 ? sumDisc / totalModels : 1;

    return {
      avgDisc,
      minLiveDisc,
      downCount,
      upCount,
      discountedModelsCount,
      totalModels,
      moverCount: moverBoardRows.length,
    };
  }, [eventRows, models, moverBoardRows.length]);

  const activeSourceRows = useMemo<QuoteBoardRow[]>(() => {
    switch (boardTab) {
      case 'all_board':
        return allMarketRows;
      case 'drops':
        return dropsRows;
      case 'watchlist':
        return watchlistRows;
      case 'calendar':
        return eventRows;
      case 'movers':
      default:
        return moverBoardRows;
    }
  }, [boardTab, allMarketRows, dropsRows, watchlistRows, eventRows, moverBoardRows]);

  const typeOptions = useMemo(() => {
    const map = new Map<string, { key: string; label: string; count: number }>();
    for (const entry of activeSourceRows) {
      if (!entry.rawTypeName) continue;
      const existing = map.get(entry.rawTypeName);
      if (existing) {
        existing.count += 1;
      } else {
        map.set(entry.rawTypeName, {
          key: entry.rawTypeName,
          label: entry.typeLabel || entry.rawTypeName,
          count: 1,
        });
      }
    }
    return Array.from(map.values());
  }, [activeSourceRows]);

  const filteredAndSortedRows = useMemo<QuoteBoardRow[]>(() => {
    const kw = deferredKeyword.trim().toLowerCase();
    const filtered = activeSourceRows.filter((entry) => {
      if (selectedTypeKey && entry.rawTypeName !== selectedTypeKey) {
        return false;
      }
      if (kw) {
        const matchName = entry.displayName.toLowerCase().includes(kw);
        const matchId = entry.callModelId.toLowerCase().includes(kw);
        const matchProvider = entry.providerLabel.toLowerCase().includes(kw);
        const matchType = entry.typeLabel.toLowerCase().includes(kw);
        if (!matchName && !matchId && !matchProvider && !matchType) return false;
      }
      return true;
    });

    if (boardTab === 'calendar') {
      return [...filtered].sort((a, b) => b.changedAtMs - a.changedAtMs);
    }

    const effectiveField: SortField =
      boardTab === 'drops' && sortField === 'time' ? 'delta' : sortField;
    const effectiveOrder: SortOrder =
      boardTab === 'drops' && sortField === 'time' ? 'asc' : sortOrder;

    return [...filtered].sort((a, b) => {
      let cmp = 0;
      if (effectiveField === 'discount') {
        cmp = a.currDisc - b.currDisc;
      } else if (effectiveField === 'delta') {
        cmp = a.deltaPct - b.deltaPct;
      } else {
        cmp = a.changedAtMs - b.changedAtMs;
      }
      if (Math.abs(cmp) > 1e-9) {
        return effectiveOrder === 'asc' ? cmp : -cmp;
      }
      return b.changedAtMs - a.changedAtMs || a.currDisc - b.currDisc;
    });
  }, [activeSourceRows, selectedTypeKey, deferredKeyword, boardTab, sortField, sortOrder]);

  // 切换筛选/排序/Tab 时重置分批渲染条数，保证千级模型秒切零卡顿
  useEffect(() => {
    setVisibleCount(LIVE_QUOTES_BATCH);
    if (scrollRootRef?.current) {
      scrollRootRef.current.scrollTop = 0;
    }
  }, [boardTab, selectedTypeKey, deferredKeyword, sortField, sortOrder, viewMode, scrollRootRef]);

  const visibleRows = useMemo(
    () => filteredAndSortedRows.slice(0, visibleCount),
    [filteredAndSortedRows, visibleCount],
  );
  const hasMoreRows = visibleCount < filteredAndSortedRows.length;

  useEffect(() => {
    const target = loadMoreRef.current;
    if (!target || !hasMoreRows || loading) return undefined;
    const root = scrollRootRef?.current || null;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((entry) => entry.isIntersecting)) return;
        setVisibleCount((prev) => Math.min(prev + LIVE_QUOTES_BATCH, filteredAndSortedRows.length));
      },
      { root, rootMargin: '360px' },
    );
    observer.observe(target);
    return () => observer.disconnect();
  }, [hasMoreRows, filteredAndSortedRows.length, loading, scrollRootRef, viewMode, boardTab]);

  // 按自然日聚合（仅对当前已分批加载的 visibleRows 聚合渲染，提取时区角标至日期头避免每行重复挤占宽度）
  const calendarGroups = useMemo(() => {
    if (boardTab !== 'calendar') return [];
    const groups: Array<{
      dateKey: string;
      tzLabel: string;
      downCount: number;
      upCount: number;
      rows: QuoteBoardRow[];
    }> = [];
    const map = new Map<string, (typeof groups)[number]>();
    for (const row of visibleRows) {
      const rawDate = row.changedAt
        ? formatApiDateTime(row.changedAt, 'YYYY-MM-DD')
        : tp('live_quotes_steady_tag', '企稳');
      const dateKey = rawDate.replace(/\s*\([^)]*\)\s*$/, '');
      const rawTimeWithTz = row.changedAt ? formatApiDateTime(row.changedAt, 'HH:mm') : '';
      const tzMatch = rawTimeWithTz.match(/\(([^)]+)\)\s*$/);
      const tzLabel = tzMatch ? tzMatch[1] : '';

      let grp = map.get(dateKey);
      if (!grp) {
        grp = { dateKey, tzLabel, downCount: 0, upCount: 0, rows: [] };
        map.set(dateKey, grp);
        groups.push(grp);
      }
      if (!grp.tzLabel && tzLabel) grp.tzLabel = tzLabel;
      if (row.changeDirection === 'down') grp.downCount += 1;
      else if (row.changeDirection === 'up') grp.upCount += 1;
      grp.rows.push(row);
    }
    return groups;
  }, [boardTab, visibleRows, tp]);

  const handleSortClick = (field: SortField) => {
    if (sortField === field) {
      setSortOrder((prev) => (prev === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortField(field);
      setSortOrder(field === 'time' ? 'desc' : 'asc');
    }
  };

  const renderSortIcon = (field: SortField) => {
    const active = sortField === field;
    return (
      <span
        style={{
          display: 'inline-flex',
          flexDirection: 'column',
          marginLeft: 3,
          lineHeight: 0.75,
          verticalAlign: 'middle',
        }}
      >
        <CaretUpOutlined
          style={{
            fontSize: 8.5,
            color: active && sortOrder === 'asc' ? c.text1 : c.textMuted,
          }}
        />
        <CaretDownOutlined
          style={{
            fontSize: 8.5,
            marginTop: -2,
            color: active && sortOrder === 'desc' ? c.text1 : c.textMuted,
          }}
        />
      </span>
    );
  };

  const getRowPillStyle = (row: QuoteBoardRow): React.CSSProperties => {
    if (row.changeDirection === 'down') {
      return { background: downPillBg, color: '#ffffff' };
    }
    if (row.changeDirection === 'up') {
      return { background: upPillBg, color: '#ffffff' };
    }
    return { background: steadyPillBg, color: steadyPillText };
  };

  // 近 72 小时内发生变动的行给予微弱氛围渐变流光（复刻参考图 1 盘口异动高亮行质感）
  const getAmbientRowBg = (row: QuoteBoardRow): string => {
    if (!row.changedAtMs) return 'transparent';
    const ageHours = (Date.now() - row.changedAtMs) / 3_600_000;
    if (ageHours > 72 || row.changeDirection === 'steady') return 'transparent';
    const rgb =
      row.changeDirection === 'down'
        ? polarity === 'benefit'
          ? '14, 203, 129'
          : '246, 70, 93'
        : polarity === 'benefit'
          ? '246, 70, 93'
          : '14, 203, 129';
    const alpha = isLight ? 0.055 : 0.085;
    return `linear-gradient(90deg, transparent 28%, rgba(${rgb}, ${alpha}) 100%)`;
  };

  const windowLabel =
    config.live_quotes_days > 0
      ? tp('live_quotes_window_days', '近 {{days}} 天', { days: config.live_quotes_days })
      : tp('live_quotes_window_all', '全部历史');

  const isDownOnlyScope = config.live_quotes_change_scope === 'down_only';
  const hasActiveFilter = Boolean(keyword.trim() || selectedTypeKey);

  const marketTabs: Array<{ key: BoardTabKey; label: React.ReactNode; count?: number }> = [
    {
      key: 'movers',
      label: tp('live_quotes_tab_movers', '异动报价'),
      count: marketStats.moverCount,
    },
    {
      key: 'all_board',
      label: tp('live_quotes_tab_all_board', '全站模型'),
      count: marketStats.totalModels,
    },
    {
      key: 'drops',
      label: tp('live_quotes_tab_drops', '降幅红利'),
      count: dropsRows.length,
    },
    {
      key: 'calendar',
      label: (
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
          <CalendarOutlined style={{ fontSize: 12 }} />
          {tp('live_quotes_tab_calendar', '调价日历')}
        </span>
      ),
      count: eventRows.length,
    },
    {
      key: 'watchlist',
      label: (
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
          <StarFilled style={{ fontSize: 12, color: '#f59e0b' }} />
          {tp('live_quotes_tab_watchlist', '自选')}
        </span>
      ),
      count: watchlistRows.length,
    },
  ];

  const loadMoreFooter = hasMoreRows ? (
    <div
      ref={loadMoreRef}
      style={{
        padding: '14px 16px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 10,
        fontSize: 12,
        color: c.text3,
      }}
    >
      <span style={{ fontFamily: MONO_FONT, fontVariantNumeric: 'tabular-nums' }}>
        {tp('items_count', '展示 {{count}} 项', { count: visibleRows.length })} /{' '}
        {filteredAndSortedRows.length}
      </span>
      <button
        type="button"
        onClick={() =>
          setVisibleCount((prev) => Math.min(prev + LIVE_QUOTES_BATCH, filteredAndSortedRows.length))
        }
        style={{
          border: `1px solid ${c.sortBorder}`,
          background: 'transparent',
          color: c.text2,
          borderRadius: 6,
          padding: '2px 10px',
          fontSize: 12,
          cursor: 'pointer',
        }}
      >
        {tp('more', '更多')}
      </button>
    </div>
  ) : null;

  return (
    <div style={{ width: '100%', maxWidth: gridMaxWidth, marginLeft: 'auto', marginRight: 'auto' }}>
      <SparklineGradients colors={colors} />

      <style>{`
        @keyframes lq-pulse-dot {
          0%, 100% { transform: scale(1); opacity: 0.95; }
          50% { transform: scale(1.45); opacity: 0.35; }
        }
        .lq-board-row {
          content-visibility: auto;
          contain-intrinsic-size: auto 62px;
          transition: background-color 0.16s ease, transform 0.16s ease;
        }
        .lq-board-row:hover {
          background-color: ${isLight ? 'rgba(0,0,0,0.028)' : 'rgba(255,255,255,0.045)'} !important;
        }
        .lq-hide-scrollbar::-webkit-scrollbar {
          display: none;
        }
      `}</style>

      {/* 顶部算力折扣指数大盘中枢（上下分层结构：上层全宽指数与关键指标 + 下层全宽自适应领航异动卡，杜绝窄屏挤压重叠） */}
      <div
        style={{
          borderRadius: 12,
          padding: isXs ? '14px 14px' : '18px 22px',
          marginBottom: 16,
          background: isLight
            ? 'linear-gradient(135deg, #ffffff 0%, #f8fafc 100%)'
            : 'linear-gradient(135deg, #141519 0%, #0d0e12 100%)',
          border: `1px solid ${c.cardBorder}`,
          boxShadow: isLight
            ? '0 6px 24px rgba(15, 23, 42, 0.04)'
            : '0 8px 28px rgba(0, 0, 0, 0.42)',
          display: 'flex',
          flexDirection: 'column',
          gap: 14,
          overflow: 'hidden',
        }}
      >
        {/* 上层：左侧实时均值折扣指数 + 右侧分栏关键行情指标 */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: isXs ? 12 : 20,
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: 5, minWidth: 0 }}>
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
              <span
                style={{
                  position: 'relative',
                  display: 'inline-flex',
                  width: 8,
                  height: 8,
                  flexShrink: 0,
                }}
              >
                <span
                  style={{
                    position: 'absolute',
                    inset: 0,
                    borderRadius: '50%',
                    background: '#0ecb81',
                    animation: 'lq-pulse-dot 2.2s ease-in-out infinite',
                  }}
                />
                <span
                  style={{
                    position: 'relative',
                    width: 8,
                    height: 8,
                    borderRadius: '50%',
                    background: '#0ecb81',
                  }}
                />
              </span>
              <span
                style={{
                  fontSize: 12,
                  fontWeight: 600,
                  color: c.text3,
                  letterSpacing: '0.3px',
                }}
              >
                {tp('live_quotes_index_title', '全场算力均值折扣指数')}
              </span>
              <span
                style={{
                  fontSize: 11,
                  padding: '0 7px',
                  lineHeight: '18px',
                  borderRadius: 999,
                  color: c.text2,
                  background: isLight ? 'rgba(0,0,0,0.045)' : 'rgba(255,255,255,0.07)',
                }}
              >
                {windowLabel}
              </span>
            </div>

            <div style={{ display: 'inline-flex', alignItems: 'baseline', gap: 8, flexWrap: 'wrap' }}>
              <span
                style={{
                  fontSize: isXs ? 28 : 34,
                  fontWeight: 700,
                  color: c.text1,
                  fontFamily: MONO_FONT,
                  fontVariantNumeric: 'tabular-nums',
                  letterSpacing: '-1px',
                  lineHeight: 1.08,
                }}
              >
                {loading ? '--' : (marketStats.avgDisc * 10).toFixed(2)}
              </span>
              <span style={{ fontSize: 14, fontWeight: 600, color: c.text2 }}>
                {tp('discount_suffix', '折')}
              </span>
              <span
                style={{
                  fontSize: 12.5,
                  color: c.text3,
                  fontFamily: MONO_FONT,
                  fontVariantNumeric: 'tabular-nums',
                }}
              >
                ({loading ? '-' : `${marketStats.avgDisc.toFixed(4)}x`})
              </span>
            </div>
          </div>

          {/* 右侧结构化指标组 */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              flexWrap: 'wrap',
              gap: isXs ? '10px 16px' : '10px 22px',
            }}
          >
            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 11.5, color: c.text3 }}>
                {tp('live_quotes_sort_time', '异动')}
              </span>
              <div
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 10,
                  fontFamily: MONO_FONT,
                  fontVariantNumeric: 'tabular-nums',
                  fontSize: 13.5,
                  fontWeight: 700,
                  lineHeight: '20px',
                }}
              >
                <span style={{ color: downColor }}>↓{marketStats.downCount}</span>
                {!isDownOnlyScope && <span style={{ color: upColor }}>↑{marketStats.upCount}</span>}
              </div>
            </div>

            {!isXs && <div style={{ width: 1, height: 26, background: c.cardBorder }} />}

            {marketStats.minLiveDisc !== null && !loading && (
              <>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                  <span style={{ fontSize: 11.5, color: c.text3 }}>
                    {tp('live_quotes_stat_best_discount', '最高优惠力度')}
                  </span>
                  <div>
                    <span
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        fontSize: 12,
                        fontWeight: 700,
                        fontFamily: MONO_FONT,
                        lineHeight: '20px',
                        padding: '0 8px',
                        borderRadius: 5,
                        background: downPillBg,
                        color: '#ffffff',
                      }}
                    >
                      {formatZheMain(marketStats.minLiveDisc)}
                    </span>
                  </div>
                </div>
                {!isXs && <div style={{ width: 1, height: 26, background: c.cardBorder }} />}
              </>
            )}

            <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
              <span style={{ fontSize: 11.5, color: c.text3 }}>
                {tp('live_quotes_discounted_ratio', '特惠模型 {{discounted}} / {{total}} 个', {
                  discounted: marketStats.discountedModelsCount,
                  total: marketStats.totalModels,
                })}
              </span>
              <span
                style={{
                  fontSize: 12.5,
                  fontWeight: 500,
                  color: c.text2,
                  lineHeight: '20px',
                  whiteSpace: 'nowrap',
                }}
              >
                {lastCheckAt
                  ? `${tp('live_quotes_last_check', '最近巡检')}: ${formatRelativeAge(lastCheckAt)}`
                  : '-'}
              </span>
            </div>
          </div>
        </div>
      </div>

      {/* 一级行情导航栏（复刻参考图 2 顶部底线 Tab + 搜索与工具图标） */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 10,
          borderBottom: `1px solid ${c.cardBorder}`,
          marginBottom: 12,
        }}
      >
        <div
          className="lq-hide-scrollbar"
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: isXs ? 14 : 22,
            overflowX: 'auto',
            maxWidth: '100%',
          }}
        >
          {marketTabs.map((tab) => {
            const active = boardTab === tab.key;
            return (
              <button
                key={tab.key}
                type="button"
                onClick={() => setBoardTab(tab.key)}
                style={{
                  position: 'relative',
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 5,
                  padding: '10px 2px 11px',
                  border: 'none',
                  background: 'transparent',
                  fontSize: isXs ? 13.5 : 14.5,
                  fontWeight: active ? 600 : 500,
                  color: active ? c.text1 : c.text3,
                  cursor: 'pointer',
                  whiteSpace: 'nowrap',
                  transition: 'color 0.18s ease',
                }}
              >
                {tab.label}
                {tab.count !== undefined && (
                  <span
                    style={{
                      fontSize: 11,
                      fontFamily: MONO_FONT,
                      fontVariantNumeric: 'tabular-nums',
                      color: active ? c.text2 : c.textMuted,
                    }}
                  >
                    {tab.count}
                  </span>
                )}
                {active && (
                  <span
                    style={{
                      position: 'absolute',
                      left: '15%',
                      right: '15%',
                      bottom: 0,
                      height: 2.5,
                      borderRadius: 2,
                      background: isLight ? '#18181b' : '#facc15',
                    }}
                  />
                )}
              </button>
            );
          })}
        </div>

        {/* 右侧：搜索框 + 盘口配色切换 + 列表/卡片切换 + 刷新（对应参考图 1 工具栏图标） */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            paddingBottom: isXs ? 8 : 6,
            flex: isXs ? '1 1 100%' : '0 0 auto',
          }}
        >
          <div className="mp-search" style={{ flex: isXs ? 1 : undefined, width: isXs ? undefined : 230 }}>
            <Input
              size="small"
              placeholder={tp('search_placeholder', '搜索模型名称、ID或描述...')}
              prefix={<SearchOutlined style={{ color: c.text3, marginRight: 6 }} />}
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              allowClear
              style={{ height: 32, borderRadius: 6 }}
            />
          </div>

          <Tooltip
            title={
              polarity === 'benefit'
                ? tp('live_quotes_polarity_benefit', '当前：绿降红涨（折扣下调标绿，点击切换盘口红跌绿涨）')
                : tp('live_quotes_polarity_ticker', '当前：红跌绿涨（经典盘口色，点击切换省钱绿）')
            }
            placement="top"
          >
            <button
              type="button"
              onClick={togglePolarity}
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 3,
                height: 32,
                padding: '0 8px',
                borderRadius: 6,
                border: `1px solid ${c.sortBorder}`,
                background: 'transparent',
                color: c.text2,
                cursor: 'pointer',
                fontSize: 12,
                flexShrink: 0,
              }}
            >
              <span style={{ width: 6, height: 6, borderRadius: '50%', background: downPillBg }} />
              <SwapOutlined style={{ fontSize: 11, color: c.text3 }} />
              <span style={{ width: 6, height: 6, borderRadius: '50%', background: upPillBg }} />
            </button>
          </Tooltip>

          {boardTab !== 'calendar' && (
            <>
              <Tooltip title={tp('list_layout', '列表布局')} placement="top">
                <button
                  type="button"
                  onClick={() => {
                    setUserToggledView(true);
                    setViewMode('list');
                  }}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    width: 32,
                    height: 32,
                    borderRadius: 6,
                    border: `1px solid ${viewMode === 'list' ? c.activeBorder : c.sortBorder}`,
                    background: viewMode === 'list' ? c.activeBg : 'transparent',
                    color: viewMode === 'list' ? c.active : c.text3,
                    cursor: 'pointer',
                    fontSize: 14,
                    flexShrink: 0,
                  }}
                >
                  <UnorderedListOutlined />
                </button>
              </Tooltip>
              <Tooltip title={tp('grid_layout', '网格布局')} placement="top">
                <button
                  type="button"
                  onClick={() => {
                    setUserToggledView(true);
                    setViewMode('card');
                  }}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    width: 32,
                    height: 32,
                    borderRadius: 6,
                    border: `1px solid ${viewMode === 'card' ? c.activeBorder : c.sortBorder}`,
                    background: viewMode === 'card' ? c.activeBg : 'transparent',
                    color: viewMode === 'card' ? c.active : c.text3,
                    cursor: 'pointer',
                    fontSize: 14,
                    flexShrink: 0,
                  }}
                >
                  <AppstoreOutlined />
                </button>
              </Tooltip>
            </>
          )}

          <Tooltip title={tp('live_quotes_refresh', '刷新报价变动')} placement="top">
            <button
              type="button"
              onClick={() => fetchLiveQuotes(true)}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                width: 32,
                height: 32,
                borderRadius: 6,
                border: `1px solid ${c.sortBorder}`,
                background: 'transparent',
                color: c.text3,
                cursor: 'pointer',
                fontSize: 13.5,
                flexShrink: 0,
              }}
            >
              <ReloadOutlined spin={refreshing} />
            </button>
          </Tooltip>
        </div>
      </div>

      {/* 二级分类胶囊横条（复刻参考图 2 全部 / BSC / Ethereum / Solana 筛选胶囊栏） */}
      {typeOptions.length > 1 && (
        <div
          className="lq-hide-scrollbar"
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            overflowX: 'auto',
            paddingBottom: 4,
            marginBottom: 10,
          }}
        >
          <button
            type="button"
            onClick={() => setSelectedTypeKey(null)}
            style={{
              padding: '4px 11px',
              borderRadius: 6,
              fontSize: 12.5,
              fontWeight: selectedTypeKey === null ? 600 : 400,
              border: 'none',
              background:
                selectedTypeKey === null
                  ? isLight
                    ? 'rgba(0,0,0,0.075)'
                    : 'rgba(255,255,255,0.11)'
                  : 'transparent',
              color: selectedTypeKey === null ? c.text1 : c.text3,
              cursor: 'pointer',
              whiteSpace: 'nowrap',
            }}
          >
            {tp('filter_all', '全部')}
          </button>
          {typeOptions.map((t) => {
            const active = selectedTypeKey === t.key;
            return (
              <button
                key={t.key}
                type="button"
                onClick={() => setSelectedTypeKey(active ? null : t.key)}
                style={{
                  padding: '4px 11px',
                  borderRadius: 6,
                  fontSize: 12.5,
                  fontWeight: active ? 600 : 400,
                  border: 'none',
                  background: active
                    ? isLight
                      ? 'rgba(0,0,0,0.075)'
                      : 'rgba(255,255,255,0.11)'
                    : 'transparent',
                  color: active ? c.text1 : c.text3,
                  cursor: 'pointer',
                  whiteSpace: 'nowrap',
                }}
              >
                {t.label}
              </button>
            );
          })}
        </div>
      )}

      {/* 主体行情展示区 */}
      {loading ? (
        <div
          style={{
            border: `1px solid ${c.cardBorder}`,
            borderRadius: 10,
            background: c.cardBg,
            overflow: 'hidden',
          }}
        >
          {[0, 1, 2, 3, 4, 5].map((idx) => (
            <div
              key={idx}
              style={{
                padding: '14px 16px',
                borderBottom: idx === 5 ? 'none' : `1px solid ${c.cardBorder}`,
                display: 'flex',
                alignItems: 'center',
                gap: 14,
              }}
            >
              <div className="mp-skel" style={{ width: 38, height: 38, borderRadius: '50%', flexShrink: 0 }} />
              <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 7 }}>
                <div className="mp-skel" style={{ width: '36%', height: 14, borderRadius: 4 }} />
                <div className="mp-skel" style={{ width: '24%', height: 11, borderRadius: 4 }} />
              </div>
              {!isXs && <div className="mp-skel" style={{ width: 108, height: 28, borderRadius: 4 }} />}
              <div className="mp-skel" style={{ width: 72, height: 28, borderRadius: 4 }} />
              <div className="mp-skel" style={{ width: 84, height: 32, borderRadius: 6 }} />
            </div>
          ))}
        </div>
      ) : filteredAndSortedRows.length === 0 ? (
        <div
          style={{
            border: `1px solid ${c.cardBorder}`,
            borderRadius: 10,
            padding: '48px 20px',
            background: c.cardBg,
            textAlign: 'center',
          }}
        >
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={
              <div style={{ display: 'flex', flexDirection: 'column', gap: 6, alignItems: 'center' }}>
                <span style={{ color: c.text2, fontSize: 14, fontWeight: 500 }}>
                  {boardTab === 'watchlist' && watchlist.length === 0
                    ? tp('live_quotes_watchlist_empty', '您尚未添加自选关注模型')
                    : hasActiveFilter
                      ? tp('no_matching_models', '没有找到匹配的模型')
                      : tp('live_quotes_empty', '当前时间范围内暂无模型价格变动记录')}
                </span>
                <span style={{ color: c.text3, fontSize: 12.5 }}>
                  {boardTab === 'watchlist' && watchlist.length === 0
                    ? tp('live_quotes_watchlist_hint', '点击任意模型行左侧星标 ★ 即可加入自选盯盘')
                    : hasActiveFilter
                      ? tp('adjust_filters_hint', '尝试调整筛选条件或搜索关键词')
                      : tp('live_quotes_empty_hint', '当前所有上架模型均维持稳定折扣，您可切换至「全站模型」查看全部模型实时折扣')}
                </span>
              </div>
            }
          >
            {hasActiveFilter ? (
              <Button
                onClick={() => {
                  setKeyword('');
                  setSelectedTypeKey(null);
                }}
              >
                {tp('clear_all_filters', '清除所有筛选')}
              </Button>
            ) : boardTab !== 'all_board' && models.length > 0 ? (
              <Button type="primary" onClick={() => setBoardTab('all_board')}>
                {tp('live_quotes_view_all_board', '查看全站模型')}
              </Button>
            ) : (
              <Button type="primary" onClick={onViewAllModels}>
                {tp('view_all_models', '查看全部模型')}
              </Button>
            )}
          </Empty>
        </div>
      ) : boardTab === 'calendar' ? (
        /* ── 调价日历流视图（三列对齐防挤压布局：时区收敛至日期头，移动端与桌面端均零换行重叠） ── */
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          {calendarGroups.map((group) => (
            <div
              key={group.dateKey}
              style={{
                border: `1px solid ${c.cardBorder}`,
                borderRadius: 10,
                background: c.cardBg,
                overflow: 'hidden',
                boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.02)' : '0 6px 24px rgba(0,0,0,0.34)',
              }}
            >
              {/* 日期分组顶栏 */}
              <div
                style={{
                  padding: isXs ? '9px 12px' : '10px 18px',
                  background: isLight ? '#fafafa' : 'rgba(255,255,255,0.025)',
                  borderBottom: `1px solid ${c.cardBorder}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  fontSize: 12.5,
                }}
              >
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                  <CalendarOutlined style={{ color: c.text3, fontSize: 12.5 }} />
                  <span
                    style={{
                      fontWeight: 600,
                      color: c.text1,
                      fontFamily: MONO_FONT,
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    {group.dateKey}
                  </span>
                  {group.tzLabel && (
                    <span
                      style={{
                        fontSize: 10.5,
                        padding: '0 5px',
                        lineHeight: '16px',
                        borderRadius: 4,
                        color: c.text3,
                        background: isLight ? 'rgba(0,0,0,0.045)' : 'rgba(255,255,255,0.06)',
                        fontFamily: MONO_FONT,
                      }}
                    >
                      {group.tzLabel}
                    </span>
                  )}
                </div>

                <div
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 8,
                    fontSize: 11.5,
                    color: c.text3,
                    flexShrink: 0,
                  }}
                >
                  {group.downCount > 0 && (
                    <span
                      style={{
                        color: downColor,
                        fontWeight: 600,
                        fontFamily: MONO_FONT,
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      ↓{group.downCount}
                    </span>
                  )}
                  {!isDownOnlyScope && group.upCount > 0 && (
                    <span
                      style={{
                        color: upColor,
                        fontWeight: 600,
                        fontFamily: MONO_FONT,
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      ↑{group.upCount}
                    </span>
                  )}
                  <span>
                    {tp('price_history_records_count', '共 {{count}} 条记录', {
                      count: group.rows.length,
                    })}
                  </span>
                </div>
              </div>

              {/* 当日调价明细行 */}
              {group.rows.map((row, rIdx) => {
                const resolvedLogo =
                  row.variant?.logo ||
                  row.groupModel?.logo ||
                  row.groupModel?.variants?.find((v: any) => v.logo)?.logo;
                const providerLogo = row.variant?.provider_logo || row.groupModel?.provider_logo;
                const iconSrc = lobeIconSrc(resolvedLogo, providerLogo, row.displayName);
                const strokeColor = colors[row.changeDirection];
                const pillStyle = getRowPillStyle(row);
                const ambientBg = getAmbientRowBg(row);
                const starred = watchlistSet.has(row.watchKey);
                const cleanTime = row.changedAt
                  ? formatApiDateTime(row.changedAt, 'HH:mm').replace(/\s*\([^)]*\)\s*$/, '')
                  : '--:--';

                return (
                  <div
                    key={row.rowKey}
                    className="lq-board-row"
                    onClick={() => {
                      if (row.groupModel || row.variant) {
                        onSelectModel(row.groupModel || row.variant);
                      }
                    }}
                    style={{
                      display: 'grid',
                      gridTemplateColumns: isXs
                        ? 'minmax(0, 1fr) 78px 74px'
                        : 'minmax(0, 1fr) 136px 92px',
                      alignItems: 'center',
                      gap: isXs ? 8 : 14,
                      padding: isXs ? '11px 12px' : '13px 18px',
                      borderBottom:
                        rIdx === group.rows.length - 1 ? 'none' : `1px solid ${c.cardBorder}`,
                      backgroundImage: ambientBg,
                      cursor: row.groupModel || row.variant ? 'pointer' : 'default',
                    }}
                  >
                    {/* 左列：星标 + 图标 + 模型名 + 时刻与代号单行截断 */}
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: isXs ? 9 : 11,
                        minWidth: 0,
                      }}
                    >
                      {!isXs && (
                        <button
                          type="button"
                          onClick={(e) => toggleWatch(row.watchKey, e)}
                          style={{
                            border: 'none',
                            background: 'transparent',
                            padding: 2,
                            cursor: 'pointer',
                            color: starred ? '#f59e0b' : c.textMuted,
                            fontSize: 14,
                            display: 'inline-flex',
                            flexShrink: 0,
                          }}
                        >
                          {starred ? <StarFilled /> : <StarOutlined />}
                        </button>
                      )}

                      <div
                        className="mp-card-logo"
                        style={{
                          width: isXs ? 34 : 38,
                          height: isXs ? 34 : 38,
                          borderRadius: '50%',
                          flexShrink: 0,
                        }}
                      >
                        <img
                          src={iconSrc}
                          alt=""
                          loading="lazy"
                          decoding="async"
                          style={{
                            width: isXs ? 20 : 23,
                            height: isXs ? 20 : 23,
                            objectFit: 'contain',
                            filter: getLogoFilter(
                              resolvedLogo || providerLogo || row.displayName,
                              isLight,
                              iconSrc,
                            ),
                          }}
                          onError={handleLobeIconError}
                        />
                      </div>

                      <div
                        style={{
                          display: 'flex',
                          flexDirection: 'column',
                          gap: 2,
                          minWidth: 0,
                          flex: 1,
                        }}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                          <span
                            style={{
                              fontSize: isXs ? 13.5 : 14.5,
                              fontWeight: 600,
                              color: c.text1,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                              lineHeight: 1.3,
                            }}
                          >
                            {row.displayName}
                          </span>
                          {!isXs && row.providerLabel && (
                            <span
                              style={{
                                fontSize: 10.5,
                                fontWeight: 500,
                                padding: '0 6px',
                                lineHeight: '16px',
                                borderRadius: 4,
                                color: c.text2,
                                background: isLight
                                  ? 'rgba(0,0,0,0.045)'
                                  : 'rgba(255,255,255,0.07)',
                                flexShrink: 0,
                              }}
                            >
                              {row.providerLabel}
                            </span>
                          )}
                        </div>

                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 5,
                            fontSize: 11.5,
                            color: c.text3,
                            minWidth: 0,
                          }}
                        >
                          <span
                            style={{
                              fontSize: 11,
                              fontFamily: MONO_FONT,
                              fontVariantNumeric: 'tabular-nums',
                              padding: '0 5px',
                              lineHeight: '16px',
                              borderRadius: 3,
                              background: isLight
                                ? 'rgba(0,0,0,0.04)'
                                : 'rgba(255,255,255,0.06)',
                              color: c.text2,
                              flexShrink: 0,
                            }}
                          >
                            {cleanTime}
                          </span>
                          {row.callModelId && (
                            <span
                              onClick={(e) => e.stopPropagation()}
                              style={{
                                display: 'inline-flex',
                                alignItems: 'center',
                                gap: 3,
                                fontFamily: MONO_FONT,
                                minWidth: 0,
                                overflow: 'hidden',
                              }}
                            >
                              <span
                                style={{
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {row.callModelId}
                              </span>
                              {!isXs && renderCopyButton(row.callModelId)}
                            </span>
                          )}
                        </div>
                      </div>
                    </div>

                    {/* 中列：调价后折扣 + 变更前折扣（双层右对齐，与主盘口保持一致） */}
                    <div
                      style={{
                        display: 'flex',
                        flexDirection: 'column',
                        alignItems: 'flex-end',
                        justifyContent: 'center',
                        fontFamily: MONO_FONT,
                        fontVariantNumeric: 'tabular-nums',
                      }}
                    >
                      <span
                        style={{
                          fontSize: isXs ? 14 : 15.5,
                          fontWeight: 700,
                          color: row.changeDirection === 'steady' ? c.text1 : strokeColor,
                          lineHeight: 1.25,
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {formatZheMain(row.currDisc)}
                      </span>
                      <span
                        style={{
                          fontSize: 11,
                          color: c.text3,
                          lineHeight: 1.35,
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {tp('live_quotes_prev_discount', '变更前{{val}}', {
                          val: formatZheMain(row.prevDisc),
                        })}
                      </span>
                    </div>

                    {/* 右列：实心涨跌幅胶囊 */}
                    <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                      <span
                        style={{
                          ...pillStyle,
                          minWidth: isXs ? 72 : 88,
                          height: isXs ? 29 : 33,
                          padding: '0 10px',
                          borderRadius: 6,
                          display: 'inline-flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontFamily: MONO_FONT,
                          fontVariantNumeric: 'tabular-nums',
                          fontSize: isXs ? 12 : 13,
                          fontWeight: 700,
                          letterSpacing: '-0.2px',
                        }}
                      >
                        {formatDeltaPillText(row)}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          ))}
          {loadMoreFooter}
        </div>
      ) : viewMode === 'list' ? (
        /* ── 核心盘口列表视图（深度还原参考图 1 迷你走势 + 参考图 2 涨跌胶囊行情榜） ── */
        <div
          style={{
            border: `1px solid ${c.cardBorder}`,
            borderRadius: 10,
            overflow: 'hidden',
            background: c.cardBg,
            boxShadow: isLight ? '0 4px 20px rgba(0,0,0,0.025)' : '0 6px 26px rgba(0,0,0,0.38)',
          }}
        >
          {/* 盘口表头栏 */}
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: isXs
                ? 'minmax(0, 1.35fr) 64px 80px 74px'
                : 'minmax(0, 1.8fr) minmax(88px, 128px) minmax(94px, 136px) 94px',
              alignItems: 'center',
              gap: isXs ? 6 : 14,
              padding: isXs ? '9px 10px' : '10px 18px',
              borderBottom: `1px solid ${c.cardBorder}`,
              background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
              fontSize: 11.5,
              fontWeight: 500,
              color: c.text3,
              userSelect: 'none',
            }}
          >
            <div
              onClick={() => handleSortClick('time')}
              style={{ cursor: 'pointer', display: 'inline-flex', alignItems: 'center' }}
            >
              <span>{tp('live_quotes_col_model', '模型 / 代号')}</span>
              <span style={{ margin: '0 3px', opacity: 0.5 }}>/</span>
              <span>{tp('live_quotes_sort_time', '异动')}</span>
              {renderSortIcon('time')}
            </div>

            <div style={{ textAlign: 'center' }}>
              {tp('live_quotes_col_sparkline', '迷你走势')}
            </div>

            <div
              onClick={() => handleSortClick('discount')}
              style={{
                textAlign: 'right',
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'flex-end',
              }}
            >
              <span>{tp('live_quotes_col_current_discount', '当前折扣')}</span>
              {renderSortIcon('discount')}
            </div>

            <div
              onClick={() => handleSortClick('delta')}
              style={{
                textAlign: 'right',
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'flex-end',
              }}
            >
              <span>{tp('live_quotes_col_delta', '涨跌幅')}</span>
              {renderSortIcon('delta')}
            </div>
          </div>

          {/* 盘口逐行报价（按 LIVE_QUOTES_BATCH=40 分批增量懒加载） */}
          <div>
            {visibleRows.map((row, idx) => {
              const resolvedLogo =
                row.variant?.logo ||
                row.groupModel?.logo ||
                row.groupModel?.variants?.find((v: any) => v.logo)?.logo;
              const providerLogo = row.variant?.provider_logo || row.groupModel?.provider_logo;
              const iconSrc = lobeIconSrc(resolvedLogo, providerLogo, row.displayName);
              const strokeColor = colors[row.changeDirection];
              const pillStyle = getRowPillStyle(row);
              const ambientBg = getAmbientRowBg(row);
              const starred = watchlistSet.has(row.watchKey);
              const isFresh24h =
                row.changedAtMs > 0 && Date.now() - row.changedAtMs < 24 * 3_600_000;

              return (
                <div
                  key={row.rowKey}
                  className="lq-board-row"
                  onClick={() => {
                    if (row.groupModel || row.variant) {
                      onSelectModel(row.groupModel || row.variant);
                    }
                  }}
                  style={{
                    display: 'grid',
                    gridTemplateColumns: isXs
                      ? 'minmax(0, 1.35fr) 64px 80px 74px'
                      : 'minmax(0, 1.8fr) minmax(88px, 128px) minmax(94px, 136px) 94px',
                    alignItems: 'center',
                    gap: isXs ? 6 : 14,
                    padding: isXs ? '11px 10px' : '13px 18px',
                    borderBottom:
                      idx === visibleRows.length - 1 && !hasMoreRows
                        ? 'none'
                        : `1px solid ${c.cardBorder}`,
                    backgroundImage: ambientBg,
                    cursor: row.groupModel || row.variant ? 'pointer' : 'default',
                  }}
                >
                  {/* 第 1 列：自选星标 + 圆形/圆角图标徽章 + 模型主名 + 代号/厂商/时间副行 */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: isXs ? 8 : 11, minWidth: 0 }}>
                    {!isXs && (
                      <button
                        type="button"
                        aria-label="star"
                        onClick={(e) => toggleWatch(row.watchKey, e)}
                        style={{
                          border: 'none',
                          background: 'transparent',
                          padding: 2,
                          cursor: 'pointer',
                          color: starred ? '#f59e0b' : c.textMuted,
                          fontSize: 14,
                          display: 'inline-flex',
                          alignItems: 'center',
                          flexShrink: 0,
                          transition: 'transform 0.15s ease, color 0.15s ease',
                        }}
                      >
                        {starred ? <StarFilled /> : <StarOutlined />}
                      </button>
                    )}

                    <div
                      className="mp-card-logo"
                      style={{
                        width: isXs ? 32 : 38,
                        height: isXs ? 32 : 38,
                        borderRadius: '50%',
                        flexShrink: 0,
                      }}
                    >
                      <img
                        src={iconSrc}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        style={{
                          width: isXs ? 20 : 23,
                          height: isXs ? 20 : 23,
                          objectFit: 'contain',
                          filter: getLogoFilter(
                            resolvedLogo || providerLogo || row.displayName,
                            isLight,
                            iconSrc,
                          ),
                        }}
                        onError={handleLobeIconError}
                      />
                    </div>

                    <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0, flex: 1 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                        <span
                          style={{
                            fontSize: isXs ? 13.5 : 14.5,
                            fontWeight: 600,
                            color: c.text1,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                            lineHeight: 1.3,
                          }}
                        >
                          {row.displayName}
                        </span>
                        {isFresh24h && (
                          <span
                            style={{
                              fontSize: 10,
                              fontWeight: 700,
                              padding: '0 5px',
                              lineHeight: '16px',
                              borderRadius: 4,
                              background: isLight ? 'rgba(245, 158, 11, 0.14)' : 'rgba(250, 204, 21, 0.16)',
                              color: isLight ? '#d97706' : '#facc15',
                              flexShrink: 0,
                            }}
                          >
                            24H
                          </span>
                        )}
                        {!isXs && row.userExclusiveDisc !== null && (
                          <span
                            style={{
                              fontSize: 10.5,
                              fontWeight: 600,
                              lineHeight: '17px',
                              padding: '0 6px',
                              borderRadius: 4,
                              background: 'linear-gradient(135deg, #059669 0%, #10b981 100%)',
                              color: '#fff',
                              flexShrink: 0,
                            }}
                          >
                            {tp('user_model_discount_badge', '专属{{label}}', {
                              label: formatDiscountBadgeText(row.userExclusiveDisc),
                            })}
                          </span>
                        )}
                      </div>

                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: 5,
                          fontSize: 11.5,
                          color: c.text3,
                          minWidth: 0,
                        }}
                      >
                        {row.providerLabel && !isXs && (
                          <span
                            style={{
                              fontSize: 10.5,
                              fontWeight: 500,
                              padding: '0 5px',
                              lineHeight: '16px',
                              borderRadius: 3,
                              background: isLight
                                ? 'rgba(0,0,0,0.05)'
                                : 'rgba(255,255,255,0.08)',
                              color: c.text2,
                              flexShrink: 0,
                            }}
                          >
                            {row.providerLabel}
                          </span>
                        )}
                        {row.callModelId && (
                          <span
                            onClick={(e) => e.stopPropagation()}
                            style={{
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 3,
                              fontFamily: MONO_FONT,
                              minWidth: 0,
                              overflow: 'hidden',
                            }}
                          >
                            <span
                              style={{
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {row.callModelId}
                            </span>
                            {!isXs && renderCopyButton(row.callModelId)}
                          </span>
                        )}
                        <span style={{ opacity: 0.45, flexShrink: 0 }}>·</span>
                        <span style={{ whiteSpace: 'nowrap', flexShrink: 0, fontSize: 11 }}>
                          {formatRelativeAge(row.changedAt)}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* 第 2 列：事件阶梯迷你走势图（参考图 1 迷你走势列） */}
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'center',
                      justifyContent: 'center',
                      color: c.text3,
                    }}
                  >
                    <DiscountSparkline
                      points={row.sparkPoints}
                      colors={colors}
                      direction={row.changeDirection}
                      width={isXs ? 62 : 114}
                      height={isXs ? 26 : 32}
                    />
                  </div>

                  {/* 第 3 列：当前最新折扣 + 前值/倍率副行（参考图 2 最新价格双层排版） */}
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      alignItems: 'flex-end',
                      justifyContent: 'center',
                      fontFamily: MONO_FONT,
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    <span
                      style={{
                        fontSize: isXs ? 14 : 15.5,
                        fontWeight: 700,
                        color: row.changeDirection === 'steady' ? c.text1 : strokeColor,
                        lineHeight: 1.25,
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {formatZheMain(row.currDisc)}
                    </span>
                    <span
                      style={{
                        fontSize: 11,
                        color: c.text3,
                        lineHeight: 1.35,
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {row.changeDirection !== 'steady'
                        ? tp('live_quotes_prev_discount', '变更前{{val}}', {
                            val: formatZheMain(row.prevDisc),
                          })
                        : `${Number(row.currDisc.toFixed(3))}x`}
                    </span>
                  </div>

                  {/* 第 4 列：高对比度实心涨跌幅胶囊（复刻参考图 2 右侧红绿胶囊） */}
                  <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                    <span
                      style={{
                        ...pillStyle,
                        minWidth: isXs ? 72 : 88,
                        height: isXs ? 29 : 33,
                        padding: '0 10px',
                        borderRadius: 6,
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        fontFamily: MONO_FONT,
                        fontVariantNumeric: 'tabular-nums',
                        fontSize: isXs ? 12 : 13,
                        fontWeight: 700,
                        letterSpacing: '-0.2px',
                      }}
                    >
                      {formatDeltaPillText(row)}
                    </span>
                  </div>
                </div>
              );
            })}
            {loadMoreFooter}
          </div>

          {/* 底部状态行情条（呼应参考图 1 底部指数条） */}
          <div
            style={{
              padding: isXs ? '8px 12px' : '9px 18px',
              borderTop: `1px solid ${c.cardBorder}`,
              background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 8,
              fontSize: 11.5,
              color: c.text3,
            }}
          >
            <span>
              {tp(
                'live_quotes_footer_note',
                '折扣行情按周期巡检与后台调价实时触发收录 · 点击任意模型可查看完整阶梯趋势图',
              )}
            </span>
            <span style={{ fontFamily: MONO_FONT, fontVariantNumeric: 'tabular-nums' }}>
              {lastCheckAt
                ? `${tp('live_quotes_last_check', '最近巡检')} ${formatApiDateTime(
                    lastCheckAt,
                    'YYYY-MM-DD HH:mm',
                  )}`
                : ''}
            </span>
          </div>
        </div>
      ) : (
        /* ── 精致行情卡片网格视图（分批增量加载 + 内嵌走势图与实心涨跌胶囊） ── */
        <>
        <div
          className="mp-grid mp-grid-reveal"
          style={{
            display: 'grid',
            gridTemplateColumns: isXs ? '1fr' : gridTemplateColumns,
            gap: gridGap,
          }}
        >
          {visibleRows.map((row) => {
            const resolvedLogo =
              row.variant?.logo ||
              row.groupModel?.logo ||
              row.groupModel?.variants?.find((v: any) => v.logo)?.logo;
            const providerLogo = row.variant?.provider_logo || row.groupModel?.provider_logo;
            const iconSrc = lobeIconSrc(resolvedLogo, providerLogo, row.displayName);
            const strokeColor = colors[row.changeDirection];
            const pillStyle = getRowPillStyle(row);
            const starred = watchlistSet.has(row.watchKey);

            return (
              <div
                key={row.rowKey}
                className="mp-card"
                onClick={() => {
                  if (row.groupModel || row.variant) {
                    onSelectModel(row.groupModel || row.variant);
                  }
                }}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 12,
                  padding: 16,
                  background: c.cardBg,
                  borderColor: c.cardBorder,
                  borderRadius: 10,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                  <div
                    className="mp-card-logo"
                    style={{ width: 40, height: 40, borderRadius: '50%', flexShrink: 0 }}
                  >
                    <img
                      src={iconSrc}
                      alt=""
                      loading="lazy"
                      decoding="async"
                      style={{
                        width: 24,
                        height: 24,
                        objectFit: 'contain',
                        filter: getLogoFilter(
                          resolvedLogo || providerLogo || row.displayName,
                          isLight,
                          iconSrc,
                        ),
                      }}
                      onError={handleLobeIconError}
                    />
                  </div>

                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                      <h3
                        style={{
                          margin: 0,
                          fontSize: 14.5,
                          fontWeight: 600,
                          color: c.text1,
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {row.displayName}
                      </h3>
                      <button
                        type="button"
                        onClick={(e) => toggleWatch(row.watchKey, e)}
                        style={{
                          border: 'none',
                          background: 'transparent',
                          padding: 2,
                          cursor: 'pointer',
                          color: starred ? '#f59e0b' : c.textMuted,
                          fontSize: 14,
                          display: 'inline-flex',
                          flexShrink: 0,
                        }}
                      >
                        {starred ? <StarFilled /> : <StarOutlined />}
                      </button>
                    </div>
                    {row.callModelId && (
                      <div
                        onClick={(e) => e.stopPropagation()}
                        style={{
                          marginTop: 2,
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 4,
                          fontSize: 11.5,
                          color: c.text3,
                          fontFamily: MONO_FONT,
                          maxWidth: '100%',
                        }}
                      >
                        <span
                          style={{
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {row.callModelId}
                        </span>
                        {renderCopyButton(row.callModelId)}
                      </div>
                    )}
                  </div>
                </div>

                {/* 核心折扣报价与微缩走势同屏展示 */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 10,
                    padding: '10px 12px',
                    borderRadius: 8,
                    background: isLight ? 'rgba(0,0,0,0.024)' : 'rgba(255,255,255,0.03)',
                    border: `1px solid ${c.cardBorder}`,
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 2,
                      fontFamily: MONO_FONT,
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    <span
                      style={{
                        fontSize: 18,
                        fontWeight: 700,
                        color: row.changeDirection === 'steady' ? c.text1 : strokeColor,
                        lineHeight: 1.2,
                      }}
                    >
                      {formatZheMain(row.currDisc)}
                    </span>
                    <span style={{ fontSize: 11, color: c.text3 }}>
                      {row.changeDirection !== 'steady'
                        ? `${formatZheMain(row.prevDisc)} → ${formatZheMain(row.currDisc)}`
                        : `${Number(row.currDisc.toFixed(3))}x`}
                    </span>
                  </div>

                  <DiscountSparkline
                    points={row.sparkPoints}
                    colors={colors}
                    direction={row.changeDirection}
                    width={92}
                    height={30}
                  />

                  <span
                    style={{
                      ...pillStyle,
                      minWidth: 74,
                      height: 29,
                      padding: '0 8px',
                      borderRadius: 6,
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontFamily: MONO_FONT,
                      fontVariantNumeric: 'tabular-nums',
                      fontSize: 12,
                      fontWeight: 700,
                    }}
                  >
                    {formatDeltaPillText(row)}
                  </span>
                </div>

                {/* 卡片底栏：品牌分类与相对调价时间 */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    fontSize: 11.5,
                    color: c.text3,
                    marginTop: 'auto',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, overflow: 'hidden' }}>
                    {row.providerLabel && <span style={{ whiteSpace: 'nowrap' }}>{row.providerLabel}</span>}
                    {row.providerLabel && row.typeLabel && <span>·</span>}
                    {row.typeLabel && (
                      <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        {row.typeLabel}
                      </span>
                    )}
                  </div>
                  <span style={{ whiteSpace: 'nowrap', fontFamily: MONO_FONT }}>
                    {formatRelativeAge(row.changedAt)}
                  </span>
                </div>
              </div>
            );
          })}
        </div>
        {loadMoreFooter}
        </>
      )}
    </div>
  );
};

export default LiveQuotesPage;
