/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  App, Button, Card, Col, DatePicker, Form, Input, InputNumber, Radio, Row, Space, Table, Tag, Tooltip, Typography,
} from 'antd';
import { ArrowLeftOutlined, CopyOutlined, DownloadOutlined } from '@ant-design/icons';
import { useLocation, useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import dayjs from 'dayjs';
import { adminRequest as request } from '../../utils/request';
import useSettingsStore from '../../store/settings';
import { copyToClipboard as copyToClipboardUtil } from '../../utils/clipboard';
import ClassificationFilter from '../../components/Models/ClassificationFilter';
import { unclassifiedChip } from '../../utils/classificationParams';
import type { ClassificationCount, ModelModel, ModelProvider, ModelType } from '../../types';
import { resolveModelCacheReadVoucherFloor, resolveModelVoucherFloor } from '../Models/discountSchedule';

const { Text } = Typography;

interface GenerateResponse {
  success: boolean;
  count: number;
  codes: string[];
  activity_id?: string;
  description?: string;
  remark?: string;
}

type ModelRow = Pick<
  ModelModel,
  | 'id'
  | 'mid'
  | 'name'
  | 'model_id'
  | 'remark'
  | 'provider_id'
  | 'type_id'
  | 'sort_order'
  | 'site_discount'
  | 'site_discount_enabled'
  | 'voucher_site_discount'
  | 'voucher_site_discount_enabled'
  | 'cache_read_site_discount'
  | 'cache_read_site_discount_enabled'
  | 'cache_read_voucher_site_discount'
  | 'cache_read_voucher_site_discount_enabled'
  | 'global_discount'
  | 'global_discount_enabled'
>;

function formatZhe(d: number | null | undefined, t: (key: string, opts?: any) => string) {
  const num = Number(d);
  if (!Number.isFinite(num) || num <= 0 || num >= 1) {
    return t('redemptions.gen_original_price');
  }
  const zhe = Number((num * 10).toFixed(2));
  return t('redemptions.gen_zhe_format', { zhe, pct: Number((num * 100).toFixed(1)), raw: Number(num.toFixed(3)) });
}

const MODEL_PAGE_SIZE = 20;

function modelProviderKey(model: ModelRow) {
  if (model.provider_id == null || model.provider_id === 0) return 0;
  return model.provider_id;
}

function sortModels(list: ModelRow[], providerOrder: ClassificationCount[]) {
  const rank = new Map<number, number>();
  providerOrder.forEach((item, index) => {
    if (item.id != null) rank.set(item.id, index);
  });
  return [...list].sort((a, b) => {
    const providerDiff = (rank.get(modelProviderKey(a)) ?? 9999) - (rank.get(modelProviderKey(b)) ?? 9999);
    if (providerDiff !== 0) return providerDiff;
    const sortDiff = (b.sort_order ?? 0) - (a.sort_order ?? 0);
    if (sortDiff !== 0) return sortDiff;
    return b.id - a.id;
  });
}

function matchClass(value: number | null | undefined, selected: number | null) {
  if (selected == null) return true;
  if (selected === 0) return value == null || value === 0;
  return value === selected;
}

function classChips(
  scope: ModelRow[],
  catalog: Array<{ id: number; name: string; name_en?: string; logo?: string; sort_order?: number }>,
  pick: (model: ModelRow) => number | null | undefined,
): ClassificationCount[] {
  const counts = new Map<number, number>();
  let unclassified = 0;
  scope.forEach((model) => {
    const id = pick(model);
    if (id == null || id === 0) unclassified += 1;
    else counts.set(id, (counts.get(id) || 0) + 1);
  });
  const byId = new Map(catalog.map((item) => [item.id, item]));
  const chips = Array.from(counts.entries())
    .map(([id, count]) => {
      const item = byId.get(id);
      return {
        id,
        name: item?.name || String(id),
        name_en: item?.name_en,
        logo: item?.logo,
        count,
        sort: item?.sort_order ?? 0,
      };
    })
    .sort((a, b) => b.sort - a.sort || a.name.localeCompare(b.name, 'zh'));
  if (unclassified > 0) chips.push({ ...unclassifiedChip(unclassified), logo: undefined, sort: -1 });
  return chips.map(({ sort: _sort, ...chip }) => chip);
}

const formInitial = {
  quota: 10,
  gift_quota: 0,
  worth_quota: 0 as number | null,
  voucher_discount: 1,
  model_discounts: {} as Record<string, number>,
  count: 3,
  effective_immediately: true,
  permanent: true,
  max_uses_limit: { unlimited: false, count: 1 },
  activity_limit: { unlimited: false, count: 1 },
  code_type: 'balance',
  grant_permanent: true,
  valid_days: 30,
  eligibility_enabled: false,
  condition_match: 0,
  cond_min_balance_on: false,
  cond_min_balance: 10,
  cond_month_spend_on: false,
  cond_month_spend: 10,
  cond_total_spend_on: false,
  cond_total_spend: 10,
  cond_month_recharge_on: false,
  cond_month_recharge: 10,
  cond_total_recharge_on: false,
  cond_total_recharge: 10,
  count_model_scope: 'all' as 'all' | 'selected',
  total_unlimited: false,
  model_counts: {} as Record<string, number>,
  allowed_models: [] as string[],
  description: '',
  remark: '',
};

function ModelPicker({
  value,
  onChange,
  models,
  providers,
  types,
  loading,
  voucherDiscount,
  modelDiscounts,
  onModelDiscountsChange,
  hideDiscounts,
  countMode,
  totalUnlimited,
  modelCounts,
  onModelCountsChange,
}: {
  value?: string[];
  onChange?: (next: string[]) => void;
  models: ModelRow[];
  providers: ModelProvider[];
  types: ModelType[];
  loading: boolean;
  voucherDiscount?: number;
  modelDiscounts?: Record<string, number>;
  onModelDiscountsChange?: (next: Record<string, number>) => void;
  hideDiscounts?: boolean;
  countMode?: boolean;
  totalUnlimited?: boolean;
  modelCounts?: Record<string, number>;
  onModelCountsChange?: (next: Record<string, number>) => void;
}) {
  const { t } = useTranslation();
  const [keyword, setKeyword] = useState('');
  const [selectedProvider, setSelectedProvider] = useState<number | null>(null);
  const [selectedType, setSelectedType] = useState<number | null>(null);
  const selected = value || [];
  const providerChips = useMemo(
    () => classChips(
      models.filter((model) => matchClass(model.type_id, selectedType)),
      providers,
      (model) => model.provider_id,
    ),
    [models, providers, selectedType],
  );
  const typeChips = useMemo(
    () => classChips(
      models.filter((model) => matchClass(model.provider_id, selectedProvider)),
      types,
      (model) => model.type_id,
    ),
    [models, types, selectedProvider],
  );

  useEffect(() => {
    if (selectedProvider != null && !providerChips.some((item) => item.id === selectedProvider)) {
      setSelectedProvider(null);
    }
  }, [providerChips, selectedProvider]);

  useEffect(() => {
    if (selectedType != null && !typeChips.some((item) => item.id === selectedType)) {
      setSelectedType(null);
    }
  }, [typeChips, selectedType]);

  const q = keyword.trim().toLowerCase();
  const sorted = useMemo(() => sortModels(models.filter((model) => {
    if (!matchClass(model.provider_id, selectedProvider) || !matchClass(model.type_id, selectedType)) return false;
    if (!q) return true;
    return [model.mid, model.name, model.model_id, model.remark || '', String(model.id)]
      .some((part) => part.toLowerCase().includes(q));
  }), providerChips), [models, q, selectedProvider, selectedType, providerChips]);
  const filterKey = `${selectedProvider ?? ''}|${selectedType ?? ''}|${q}`;
  const [visibleCount, setVisibleCount] = useState(MODEL_PAGE_SIZE);
  const [appliedFilter, setAppliedFilter] = useState(filterKey);
  const totalRef = useRef(sorted.length);
  const loadLock = useRef(false);
  if (filterKey !== appliedFilter) {
    setAppliedFilter(filterKey);
    setVisibleCount(MODEL_PAGE_SIZE);
    loadLock.current = false;
  }
  totalRef.current = sorted.length;

  const shown = sorted.slice(0, visibleCount);
  const hasMore = shown.length < sorted.length;

  useEffect(() => {
    loadLock.current = false;
  }, [visibleCount]);

  const onListScroll = (event: React.UIEvent<HTMLDivElement>) => {
    if (!hasMore || loadLock.current) return;
    const root = event.currentTarget;
    if (root.scrollTop + root.clientHeight < root.scrollHeight - 24) return;
    loadLock.current = true;
    setVisibleCount((count) => Math.min(totalRef.current, count + MODEL_PAGE_SIZE));
  };
  const modelKey = (model: ModelRow) => model.mid;
  const selectedMids = useMemo(() => {
    if (!selected.length) return [] as string[];
    if (!models.length) return selected;
    const midSet = new Set(models.map((model) => modelKey(model)));
    const out: string[] = [];
    selected.forEach((raw) => {
      const key = String(raw).trim();
      if (!key) return;
      const resolved = midSet.has(key)
        ? key
        : (models.find((model) => model.model_id === key)?.mid || key);
      if (!out.includes(resolved)) out.push(resolved);
    });
    return out;
  }, [models, selected]);
  useEffect(() => {
    if (!models.length || !selected.length) return;
    if (selectedMids.length !== selected.length || selectedMids.some((mid, idx) => mid !== selected[idx])) {
      onChange?.(selectedMids);
    }
  }, [models, onChange, selected, selectedMids]);
  useEffect(() => {
    if (!models.length || !modelCounts) return;
    const keys = Object.keys(modelCounts);
    if (!keys.length) return;
    const midSet = new Set(models.map((m) => modelKey(m)));
    let changed = false;
    const next: Record<string, number> = {};
    keys.forEach((rawKey) => {
      const val = modelCounts[rawKey];
      const resolved = midSet.has(rawKey)
        ? rawKey
        : (models.find((m) => m.model_id === rawKey)?.mid || rawKey);
      if (resolved !== rawKey) changed = true;
      next[resolved] = val;
    });
    if (changed) {
      onModelCountsChange?.(next);
    }
  }, [models, modelCounts, onModelCountsChange]);
  const selectedMidSet = useMemo(() => new Set(selectedMids), [selectedMids]);
  const picked = useMemo(
    () => models.filter((model) => selectedMidSet.has(modelKey(model))),
    [models, selectedMidSet],
  );

  const applySelection = (nextMids: string[]) => {
    onChange?.(nextMids);
    const allowed = new Set(nextMids);
    if (modelCounts && Object.keys(modelCounts).some((k) => !allowed.has(k))) {
      const nextCounts: Record<string, number> = {};
      Object.entries(modelCounts).forEach(([k, v]) => {
        if (allowed.has(k)) nextCounts[k] = v;
      });
      onModelCountsChange?.(nextCounts);
    }
  };

  const syncSelection = (keys: Array<string | number>) => {
    const keySet = new Set(keys.map((key) => String(key)));
    const visibleMids = new Set(shown.map((model) => modelKey(model)));
    const next = new Set<string>();
    models.forEach((model) => {
      const key = modelKey(model);
      if (!visibleMids.has(key)) {
        if (selectedMidSet.has(key)) next.add(key);
        return;
      }
      if (keySet.has(key)) next.add(key);
    });
    applySelection(Array.from(next));
  };

  const updateModelDiscount = (mid: string, val: number | null) => {
    const next = { ...(modelDiscounts || {}) };
    if (val === null || val === undefined || !Number.isFinite(Number(val)) || Number(val) <= 0) {
      delete next[mid];
    } else {
      next[mid] = Math.min(1, Math.max(0.0001, Number(val)));
    }
    onModelDiscountsChange?.(next);
  };

  const updateModelCount = (mid: string, val: number | null) => {
    const next = { ...(modelCounts || {}) };
    if (val === null || val === undefined || !Number.isFinite(Number(val)) || Math.trunc(Number(val)) < 1) {
      delete next[mid];
    } else {
      next[mid] = Math.min(1000000, Math.max(1, Math.trunc(Number(val))));
    }
    onModelCountsChange?.(next);
  };

  const renderModelPricingMeta = (model: ModelRow, overrideVal?: number) => {
    const hasGlobal = model.global_discount_enabled === 1 && model.global_discount != null && model.global_discount > 0 && model.global_discount < 1;
    const globalD = hasGlobal ? Number(model.global_discount) : null;
    const floorD = resolveModelVoucherFloor(model);
    const isChatModel = types.some((tp) => tp.id === model.type_id && tp.name?.includes('聊天'));
    const cacheFloorD = isChatModel ? resolveModelCacheReadVoucherFloor(model) : null;
    const hasDistinctCacheFloor = floorD != null && cacheFloorD != null && Math.abs(cacheFloorD - floorD) > 1e-6;
    const baseCouponD =
      overrideVal != null && overrideVal > 0 && overrideVal <= 1
        ? overrideVal
        : voucherDiscount != null && voucherDiscount > 0 && voucherDiscount <= 1
          ? Number(voucherDiscount)
          : 1;
    const usesModelPrice = globalD != null && baseCouponD > globalD;
    const preFloorD = usesModelPrice ? globalD : baseCouponD;
    const hitsFloor = floorD != null && preFloorD < floorD;
    const finalD = hitsFloor ? Math.min(1, floorD) : preFloorD;

    return (
      <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 4, fontSize: 11, lineHeight: 1.2 }}>
        {globalD != null ? (
          <Tag color="blue" style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '16px' }}>
            {t('redemptions.gen_model_price_tag', { price: formatZhe(globalD, t) })}
          </Tag>
        ) : (
          <Text type="secondary" style={{ fontSize: 11 }}>{t('redemptions.gen_model_base_price')}</Text>
        )}
        {floorD != null && (
          hasDistinctCacheFloor ? (
            <Tooltip
              title={t('redemptions.gen_cache_read_floor_tip', {
                price: formatZhe(cacheFloorD, t),
                defaultValue: `若该聊天模型计费含缓存读取项，缓存读取卡券限价将按 ${formatZhe(cacheFloorD, t)} 独立保底`,
              })}
            >
              <Tag color="orange" style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '16px', cursor: 'help' }}>
                {t('redemptions.gen_floor_price_tag', { price: formatZhe(floorD, t) })}
              </Tag>
            </Tooltip>
          ) : (
            <Tag color="orange" style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '16px' }}>
              {t('redemptions.gen_floor_price_tag', { price: formatZhe(floorD, t) })}
            </Tag>
          )
        )}
        {baseCouponD < 1 && (
          <Tooltip
            title={
              hitsFloor
                ? t('redemptions.gen_tooltip_hits_floor', { coupon: formatZhe(baseCouponD, t), final: formatZhe(finalD, t) })
                : usesModelPrice
                  ? t('redemptions.gen_tooltip_uses_model', { coupon: formatZhe(baseCouponD, t), final: formatZhe(finalD, t) })
                  : t('redemptions.gen_tooltip_uses_coupon', { final: formatZhe(finalD, t) })
            }
          >
            <Tag color={hitsFloor ? 'volcano' : usesModelPrice ? 'cyan' : 'green'} style={{ margin: 0, padding: '0 4px', fontSize: 10, lineHeight: '16px', cursor: 'help' }}>
              {hitsFloor
                ? t('redemptions.gen_tag_floor_clamp', { price: formatZhe(finalD, t) })
                : usesModelPrice
                  ? t('redemptions.gen_tag_by_model', { price: formatZhe(finalD, t) })
                  : t('redemptions.gen_tag_effective', { price: formatZhe(finalD, t) })}
            </Tag>
          </Tooltip>
        )}
      </div>
    );
  };

  return (
    <div>
      <div className="redemption-model-filter">
        <ClassificationFilter
          providers={providerChips}
          types={typeChips}
          selectedProvider={selectedProvider}
          selectedType={selectedType}
          onProviderChange={setSelectedProvider}
          onTypeChange={setSelectedType}
        />
      </div>
      <div style={{ display: 'flex', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap', marginBottom: 8 }}>
        <Input.Search
          allowClear
          size="small"
          value={keyword}
          onChange={(e) => setKeyword(e.target.value)}
          placeholder={t('redemptions.gen_search_model_placeholder')}
          style={{ width: 320, maxWidth: '100%' }}
        />
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Text type="secondary" style={{ fontSize: 12 }}>{t('redemptions.gen_selected_count', { count: picked.length })}</Text>
          {picked.length > 0 && (
            <Button type="link" size="small" onClick={() => applySelection([])} style={{ padding: 0, height: 22 }}>
              {t('redemptions.gen_clear')}
            </Button>
          )}
        </div>
      </div>
      {picked.length > 0 && (
        <div
          style={{
            marginBottom: 8,
            maxHeight: 184,
            overflow: 'auto',
            border: '1px solid var(--ant-color-border-secondary)',
            borderRadius: 6,
          }}
        >
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: countMode
                ? '64px minmax(0, 1.1fr) minmax(0, 1.3fr) minmax(0, 0.9fr) 168px 36px'
                : hideDiscounts
                  ? '64px minmax(0, 1.2fr) minmax(0, 1.4fr) minmax(0, 1fr) 36px'
                  : '64px minmax(0, 1.1fr) minmax(0, 1.2fr) minmax(0, 0.9fr) minmax(0, 1.3fr) 136px 36px',
              gap: 8,
              alignItems: 'center',
              padding: '4px 8px',
              lineHeight: '16px',
              fontSize: 11,
              fontWeight: 600,
              color: 'var(--ant-color-text-secondary)',
              background: 'var(--ant-color-fill-quaternary)',
              borderBottom: '1px solid var(--ant-color-border-secondary)',
              position: 'sticky',
              top: 0,
              zIndex: 1,
            }}
          >
            <span>{t('redemptions.gen_col_mid')}</span>
            <span>{t('redemptions.gen_col_model_name')}</span>
            <span>{t('redemptions.gen_col_model_id')}</span>
            <span>{t('redemptions.gen_col_model_remark')}</span>
            {countMode && (
              <span>
                {totalUnlimited
                  ? t('redemptions.gen_col_model_count_req', { defaultValue: '独立调用次数 (必填)' })
                  : t('redemptions.gen_col_model_count_opt', { defaultValue: '独立调用次数 (选填)' })}
              </span>
            )}
            {!hideDiscounts && <span>{t('redemptions.gen_col_discount_floor')}</span>}
            {!hideDiscounts && <span>{t('redemptions.gen_exclusive_discount_placeholder')}</span>}
            <span />
          </div>
          {picked.map((model) => {
            const key = modelKey(model);
            const overrideVal = modelDiscounts?.[key];
            const overrideCount = modelCounts?.[key] ?? modelCounts?.[model.model_id];
            const rawFloor = resolveModelVoucherFloor(model);
            const floorD = rawFloor != null ? Math.min(1, rawFloor) : null;
            const belowFloor = overrideVal != null && floorD != null && overrideVal + 1e-9 < floorD;
            return (
              <div
                key={key}
                style={{
                  display: 'grid',
                  gridTemplateColumns: countMode
                    ? '64px minmax(0, 1.1fr) minmax(0, 1.3fr) minmax(0, 0.9fr) 168px 36px'
                    : hideDiscounts
                      ? '64px minmax(0, 1.2fr) minmax(0, 1.4fr) minmax(0, 1fr) 36px'
                      : '64px minmax(0, 1.1fr) minmax(0, 1.2fr) minmax(0, 0.9fr) minmax(0, 1.3fr) 136px 36px',
                  gap: 8,
                  alignItems: 'center',
                  padding: '3px 8px',
                  lineHeight: '18px',
                  fontSize: 12,
                  borderBottom: '1px solid var(--ant-color-border-secondary)',
                }}
              >
                <Text code style={{ fontSize: 11 }}>{model.mid || '-'}</Text>
                <span className="rg-model-full">{model.name || '-'}</span>
                <span className="rg-model-full" style={{ fontFamily: 'monospace' }}>{model.model_id}</span>
                <span className="rg-model-full" style={{ color: 'var(--ant-color-text-secondary)' }}>
                  {model.remark?.trim() || t('redemptions.no_remark')}
                </span>
                {countMode && (
                  <InputNumber
                    size="small"
                    min={1}
                    max={1000000}
                    step={1}
                    precision={0}
                    value={overrideCount ?? null}
                    status={totalUnlimited && (!overrideCount || overrideCount < 1) ? 'warning' : undefined}
                    onChange={(val) => updateModelCount(key, val)}
                    suffix={t('redemptions.times_unit')}
                    placeholder={
                      totalUnlimited
                        ? t('redemptions.gen_model_count_required_placeholder', { defaultValue: '必填独立次数' })
                        : t('redemptions.gen_model_count_optional_placeholder', { defaultValue: '留空共用总次数' })
                    }
                    style={{ width: '100%' }}
                  />
                )}
                {!hideDiscounts && renderModelPricingMeta(model, overrideVal)}
                {!hideDiscounts && (
                  <InputNumber
                    size="small"
                    min={floorD ?? 0.001}
                    max={1}
                    step={0.05}
                    precision={3}
                    status={belowFloor ? 'error' : undefined}
                    value={overrideVal ?? null}
                    onChange={(val) => updateModelDiscount(key, val)}
                    onBlur={() => {
                      if (belowFloor && floorD != null) {
                        updateModelDiscount(key, floorD);
                      }
                    }}
                    placeholder={
                      voucherDiscount && voucherDiscount < 1
                        ? t('redemptions.gen_default_discount_placeholder', {
                          val: floorD != null ? Math.max(voucherDiscount, floorD) : voucherDiscount,
                        })
                        : floorD != null
                          ? t('redemptions.gen_exclusive_floor_placeholder', { floor: floorD })
                          : t('redemptions.gen_exclusive_discount_placeholder')
                    }
                    style={{ width: '100%' }}
                  />
                )}
                <Button
                  type="link"
                  size="small"
                  style={{ padding: 0, height: 22 }}
                  onClick={() => applySelection(selectedMids.filter((mid) => mid !== key))}
                >
                  {t('redemptions.gen_remove')}
                </Button>
              </div>
            );
          })}
        </div>
      )}
      <div className="redemption-model-scroll" onScroll={onListScroll}>
      <Table<ModelRow>
        className="redemption-model-table"
        size="small"
        rowKey={(model) => modelKey(model)}
        loading={loading}
        dataSource={shown}
        pagination={false}
        rowSelection={{
          selectedRowKeys: shown.filter((model) => selectedMidSet.has(modelKey(model))).map((model) => modelKey(model)),
          preserveSelectedRowKeys: true,
          onChange: (keys) => syncSelection(keys as (string | number)[]),
        }}
        columns={[
          {
            title: t('redemptions.gen_col_mid'),
            dataIndex: 'mid',
            width: 110,
            render: (mid: string) => <Text code>{mid || '-'}</Text>,
          },
          {
            title: t('redemptions.gen_col_model_name'),
            dataIndex: 'name',
            render: (name: string) => <span className="rg-model-full">{name || '-'}</span>,
          },
          {
            title: t('redemptions.gen_col_model_id'),
            dataIndex: 'model_id',
            render: (modelId: string) => (
              <span className="rg-model-full" style={{ fontFamily: 'monospace' }}>{modelId}</span>
            ),
          },
          ...(countMode
            ? [
              {
                title: t('redemptions.gen_col_model_count', { defaultValue: '独立调用次数' }),
                key: 'count_limit_input',
                width: 168,
                render: (_: unknown, model: ModelRow) => {
                  const key = modelKey(model);
                  const isSelected = selectedMidSet.has(key);
                  const curCount = modelCounts?.[key] ?? modelCounts?.[model.model_id];
                  return (
                    <div onClick={(e) => e.stopPropagation()}>
                      <InputNumber
                        size="small"
                        min={1}
                        max={1000000}
                        step={1}
                        precision={0}
                        suffix={t('redemptions.times_unit')}
                        value={curCount ?? null}
                        status={isSelected && totalUnlimited && (!curCount || curCount < 1) ? 'warning' : undefined}
                        onChange={(val) => {
                          if (val != null && Number.isFinite(Number(val)) && Math.trunc(Number(val)) >= 1) {
                            const cleanVal = Math.min(1000000, Math.max(1, Math.trunc(Number(val))));
                            if (!selectedMidSet.has(key)) {
                              onChange?.([...selectedMids, key]);
                            }
                            const nextCounts = { ...(modelCounts || {}) };
                            delete nextCounts[model.model_id];
                            nextCounts[key] = cleanVal;
                            onModelCountsChange?.(nextCounts);
                          } else {
                            updateModelCount(key, null);
                          }
                        }}
                        placeholder={
                          !isSelected
                            ? t('redemptions.gen_model_count_auto_select_placeholder', { defaultValue: '填次数自动勾选' })
                            : totalUnlimited
                              ? t('redemptions.gen_model_count_required_placeholder', { defaultValue: '必填独立次数' })
                              : t('redemptions.gen_model_count_optional_placeholder', { defaultValue: '留空共用总次数' })
                        }
                        style={{ width: '100%' }}
                      />
                    </div>
                  );
                },
              },
            ]
            : []),
          ...(hideDiscounts
            ? []
            : [
              {
                title: t('redemptions.gen_col_discount_floor'),
                key: 'pricing_meta',
                width: 210,
                render: (_: unknown, model: ModelRow) => renderModelPricingMeta(model, modelDiscounts?.[modelKey(model)]),
              },
            ]),
          {
            title: t('redemptions.gen_col_model_remark'),
            dataIndex: 'remark',
            width: 96,
            ellipsis: true,
            render: (remark?: string | null) => remark?.trim()
              ? <span>{remark.trim()}</span>
              : <Text type="secondary">{t('redemptions.no_remark')}</Text>,
          },
        ]}
      />
      </div>
      <div style={{ marginTop: 4, fontSize: 12, lineHeight: '18px', color: 'var(--ant-color-text-secondary)' }}>
        {sorted.length === 0
          ? t('redemptions.gen_no_matching_models')
          : hasMore
            ? t('redemptions.gen_loaded_scroll_more', { shown: shown.length, total: sorted.length })
            : t('redemptions.gen_total_models', { total: sorted.length })}
      </div>
    </div>
  );
}

type UsageLimit = { unlimited: boolean; count: number };

function resolveUsageLimit(value: UsageLimit | undefined): number {
  if (value?.unlimited) return -1;
  const count = Math.trunc(Number(value?.count) || 1);
  return count >= 1 ? count : 1;
}

function UsageLimitInput({
  value,
  onChange,
  max,
}: {
  value?: UsageLimit;
  onChange?: (next: UsageLimit) => void;
  max: number;
}) {
  const { t } = useTranslation();
  const current: UsageLimit = value && value.count >= 1
    ? value
    : { unlimited: !!value?.unlimited, count: 1 };
  const selectCount = () => {
    if (current.unlimited) onChange?.({ unlimited: false, count: current.count });
  };
  return (
    <div className={`rg-usage${current.unlimited ? ' is-unlimited' : ' is-count'}`}>
      <div className="rg-usage-count">
        <InputNumber
          variant="borderless"
          min={1}
          max={max}
          precision={0}
          disabled={current.unlimited}
          value={current.count}
          onChange={(raw) => {
            const count = typeof raw === 'number' && raw >= 1 ? Math.min(max, Math.trunc(raw)) : 1;
            onChange?.({ unlimited: false, count });
          }}
        />
        <span className="rg-usage-unit">{t('redemptions.times_unit')}</span>
        {current.unlimited && (
          <button type="button" className="rg-usage-mask" aria-label={t('redemptions.gen_set_limit_aria')} onClick={selectCount} />
        )}
      </div>
      <button
        type="button"
        className="rg-usage-unlimit"
        aria-pressed={current.unlimited}
        onClick={() => onChange?.({ unlimited: true, count: current.count })}
      >
        {t('redemptions.unlimited')}
      </button>
    </div>
  );
}

interface QuickTimePreset {
  label: string;
  days: number;
  hours: number;
}

function QuickTimeInput({
  value,
  onChange,
  baseTime,
  presets,
  durationLabel,
  disabledDate,
  placeholder,
}: {
  value?: dayjs.Dayjs | null;
  onChange?: (next: dayjs.Dayjs | null) => void;
  baseTime?: dayjs.Dayjs | null;
  presets: QuickTimePreset[];
  durationLabel: string;
  disabledDate?: (current: dayjs.Dayjs) => boolean;
  placeholder?: string;
}) {
  const { t } = useTranslation();
  const [days, setDays] = useState<number | null>(null);
  const [hours, setHours] = useState<number | null>(null);

  useEffect(() => {
    if (!value || !value.isValid()) {
      setDays(null);
      setHours(null);
      return;
    }
    const base = (baseTime && baseTime.isValid() ? baseTime : dayjs()).second(0).millisecond(0);
    const diffMinutes = value.diff(base, 'minute');
    if (diffMinutes >= 0) {
      const d = Math.floor(diffMinutes / 1440);
      const h = Math.round((diffMinutes % 1440) / 60);
      setDays(d);
      setHours(h);
    } else {
      setDays(null);
      setHours(null);
    }
  }, [value, baseTime]);

  const handleDurationChange = (nextD: number | null, nextH: number | null) => {
    setDays(nextD);
    setHours(nextH);
    const d = Math.max(0, Number(nextD ?? 0));
    const h = Math.max(0, Number(nextH ?? 0));
    if (d === 0 && h === 0) {
      onChange?.(null);
      return;
    }
    const base = (baseTime && baseTime.isValid() ? baseTime : dayjs()).second(0).millisecond(0);
    const nextVal = base.add(d, 'day').add(h, 'hour');
    onChange?.(nextVal);
  };

  const handlePickerChange = (date: dayjs.Dayjs | null) => {
    onChange?.(date);
    if (!date || !date.isValid()) {
      setDays(null);
      setHours(null);
      return;
    }
    const base = (baseTime && baseTime.isValid() ? baseTime : dayjs()).second(0).millisecond(0);
    const diffMinutes = date.diff(base, 'minute');
    if (diffMinutes >= 0) {
      const d = Math.floor(diffMinutes / 1440);
      const h = Math.round((diffMinutes % 1440) / 60);
      setDays(d);
      setHours(h);
    } else {
      setDays(null);
      setHours(null);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 6, width: '100%' }}>
      <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
        <Text type="secondary" style={{ fontSize: 12 }}>{durationLabel}</Text>
        <InputNumber
          size="small"
          min={0}
          precision={0}
          value={days ?? undefined}
          onChange={(v) => handleDurationChange(v, hours)}
          placeholder="0"
          style={{ width: 62 }}
        />
        <Text style={{ fontSize: 12 }}>{t('redemptions.gen_day_unit')}</Text>
        <InputNumber
          size="small"
          min={0}
          precision={0}
          value={hours ?? undefined}
          onChange={(v) => handleDurationChange(days, v)}
          placeholder="0"
          style={{ width: 62 }}
        />
        <Text style={{ fontSize: 12 }}>{t('redemptions.gen_hour_unit')}</Text>
        <Space size={4} wrap style={{ marginLeft: 4 }}>
          {presets.map((preset) => {
            const isMatch = (days ?? 0) === preset.days && (hours ?? 0) === preset.hours && (days !== null || hours !== null);
            return (
              <Button
                key={preset.label}
                size="small"
                type={isMatch ? 'primary' : 'default'}
                onClick={() => handleDurationChange(preset.days, preset.hours)}
                style={{ fontSize: 12, padding: '0 8px', height: 24, borderRadius: 4 }}
              >
                {preset.label}
              </Button>
            );
          })}
        </Space>
      </div>
      <DatePicker
        showTime={{ format: 'HH:mm' }}
        style={{ width: '100%' }}
        format="YYYY-MM-DD HH:mm"
        disabledDate={disabledDate}
        value={value}
        onChange={handlePickerChange}
        placeholder={placeholder}
      />
    </div>
  );
}

function GrantDurationInput({
  value,
  onChange,
}: {
  value?: number;
  onChange?: (days: number) => void;
}) {
  const { t } = useTranslation();
  const days = typeof value === 'number' && value >= 1 ? Math.trunc(value) : 30;
  const presets = [
    { label: t('redemptions.gen_preset_1d'), days: 1 },
    { label: t('redemptions.gen_preset_7d'), days: 7 },
    { label: t('redemptions.gen_preset_30d'), days: 30 },
    { label: t('redemptions.gen_preset_60d'), days: 60 },
    { label: t('redemptions.gen_preset_180d'), days: 180 },
  ];
  const setDays = (next: number) => {
    const days = Math.min(36500, Math.max(1, Math.trunc(next) || 1));
    onChange?.(days);
  };
  return (
    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 8 }}>
      <InputNumber
        min={1}
        max={36500}
        precision={0}
        value={days}
        onChange={(raw) => setDays(typeof raw === 'number' ? raw : 1)}
        style={{ width: 120 }}
      />
      <span>{t('redemptions.gen_day_unit')}</span>
      {presets.map((preset) => (
        <Button
          key={preset.days}
          size="small"
          type={days === preset.days ? 'primary' : 'default'}
          onClick={() => setDays(preset.days)}
        >
          {preset.label}
        </Button>
      ))}
    </div>
  );
}

function GateAmount({
  enabled,
  onToggle,
  amount,
  onAmount,
  currencySymbol,
}: {
  enabled: boolean;
  onToggle: (on: boolean) => void;
  amount?: number | null;
  onAmount: (amount: number | null) => void;
  currencySymbol: string;
}) {
  const { t } = useTranslation();
  return (
    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 8 }}>
      <Button size="small" type={enabled ? 'default' : 'primary'} onClick={() => onToggle(false)}>
        {t('redemptions.gen_gate_off')}
      </Button>
      <Button
        size="small"
        type={enabled ? 'primary' : 'default'}
        onClick={() => {
          onToggle(true);
          if (typeof amount !== 'number' || !(amount > 0)) {
            onAmount(10);
          }
        }}
      >
        {t('redemptions.gen_gate_require')}
      </Button>
      {enabled && (
        <>
          <InputNumber
            min={0.01}
            precision={2}
            value={amount ?? undefined}
            onChange={(raw) => onAmount(typeof raw === 'number' ? raw : null)}
            onBlur={() => {
              if (typeof amount !== 'number' || !(amount > 0)) {
                onAmount(0.01);
              }
            }}
            style={{ width: 140 }}
          />
          <span>{currencySymbol}</span>
        </>
      )}
    </div>
  );
}

function TwoChoiceButtons<T extends string | boolean | number>({
  value,
  onChange,
  options,
}: {
  value?: T;
  onChange?: (val: T) => void;
  options: Array<{ label: string; value: T }>;
}) {
  const activeValue = value !== undefined ? value : options[0]?.value;
  return (
    <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
      {options.map((opt) => (
        <Button
          key={String(opt.value)}
          type={activeValue === opt.value ? 'primary' : 'default'}
          onClick={() => onChange?.(opt.value)}
        >
          {opt.label}
        </Button>
      ))}
    </div>
  );
}

const RedemptionGenerate: React.FC = () => {
  const { t } = useTranslation();
  const { message: msgApi } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const { settings } = useSettingsStore();
  const listUrl = location.pathname.replace(/\/new\/?$/, '') || '/';
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const [form] = Form.useForm();
  const [submitting, setSubmitting] = useState(false);
  const [models, setModels] = useState<ModelRow[]>([]);
  const [providers, setProviders] = useState<ModelProvider[]>([]);
  const [modelTypes, setModelTypes] = useState<ModelType[]>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [generated, setGenerated] = useState<GenerateResponse | null>(null);

  const permanent = Form.useWatch('permanent', form);
  const grantPermanent = Form.useWatch('grant_permanent', form);
  const effectiveImmediately = Form.useWatch('effective_immediately', form);
  const startsAt = Form.useWatch('starts_at', form);
  const codeType = Form.useWatch('code_type', form);
  const countModelScope = Form.useWatch('count_model_scope', form);
  const totalUnlimited = Form.useWatch('total_unlimited', form);
  const modelCounts = Form.useWatch('model_counts', form);
  const allowedModels = Form.useWatch('allowed_models', form);
  const voucherDiscount = Form.useWatch('voucher_discount', form);
  const modelDiscounts = Form.useWatch('model_discounts', form);

  const quotaWatch = Form.useWatch('quota', form);

  const unlimitedCountSum = useMemo(() => {
    if (codeType !== 'model_voucher_count' || countModelScope !== 'selected') return 0;
    const list = Array.isArray(allowedModels) ? allowedModels : [];
    const map = modelCounts || {};
    return list.reduce((sum, key) => {
      const k = String(key).trim();
      const m = models.find((item) => item.mid === k || item.model_id === k);
      const c = Math.trunc(Number(map[k] ?? map[m?.model_id || ''] ?? 0));
      return sum + (c > 0 ? c : 0);
    }, 0);
  }, [codeType, countModelScope, allowedModels, modelCounts, models]);

  const baseForExpiry = useMemo(() => {
    if (effectiveImmediately === false && startsAt && dayjs(startsAt).isValid()) {
      return dayjs(startsAt);
    }
    return dayjs();
  }, [effectiveImmediately, startsAt]);

  const commonTimePresets = useMemo(() => [
    { label: t('redemptions.gen_preset_12h'), days: 0, hours: 12 },
    { label: t('redemptions.gen_preset_1d'), days: 1, hours: 0 },
    { label: t('redemptions.gen_preset_7d'), days: 7, hours: 0 },
    { label: t('redemptions.gen_preset_30d'), days: 30, hours: 0 },
    { label: t('redemptions.gen_preset_60d'), days: 60, hours: 0 },
    { label: t('redemptions.gen_preset_180d'), days: 180, hours: 0 },
  ], [t]);

  useEffect(() => {
    let cancelled = false;
    const loadModels = async () => {
      setModelsLoading(true);
      try {
        const [resp, providerResp, typeResp] = await Promise.all([
          request.get('/models') as unknown as Promise<{ data?: ModelRow[] }>,
          request.get('/model-providers') as unknown as Promise<ModelProvider[] | { data?: ModelProvider[] }>,
          request.get('/model-types') as unknown as Promise<ModelType[] | { data?: ModelType[] }>,
        ]);
        if (cancelled) return;
        const seen = new Set<string>();
        setModels((resp?.data || []).filter((model) => {
          const mid = (model.mid || '').trim();
          if (!mid || seen.has(mid)) return false;
          seen.add(mid);
          return true;
        }));
        const providerList = Array.isArray(providerResp) ? providerResp : (providerResp?.data || []);
        const typeList = Array.isArray(typeResp) ? typeResp : (typeResp?.data || []);
        setProviders(providerList);
        setModelTypes(typeList);
      } catch (e) {
        console.error(e);
        if (!cancelled) setModels([]);
      } finally {
        if (!cancelled) setModelsLoading(false);
      }
    };
    loadModels();
    return () => {
      cancelled = true;
    };
  }, []);

  const copyToClipboard = async (text: string) => {
    const ok = await copyToClipboardUtil(text);
    if (ok) {
      msgApi.success(t('common.copied'));
    } else {
      msgApi.error(t('redemptions.copy_failed_manual'));
    }
  };

  const downloadCodes = (activityId: string | undefined, codes: string[], slogan?: string) => {
    const header = slogan?.trim() ? `${slogan.trim()}\n\n` : '';
    const blob = new Blob([`${header}${codes.join('\n')}\n`], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `redemption-${activityId || 'codes'}.txt`;
    link.click();
    URL.revokeObjectURL(url);
  };

  const handleCreate = async (rawValues: typeof formInitial & {
    name?: string;
    starts_at?: dayjs.Dayjs;
    expires_at?: dayjs.Dayjs;
  }) => {
    const values = { ...formInitial, ...form.getFieldsValue(true), ...rawValues };
    if (!values.permanent && values.expires_at) {
      const end = dayjs(values.expires_at);
      if (!end.isAfter(dayjs())) {
        msgApi.error(t('redemptions.gen_err_expiry_future'));
        return;
      }
      if (values.effective_immediately === false && values.starts_at && !dayjs(values.starts_at).isBefore(end)) {
        msgApi.error(t('redemptions.gen_err_start_before_expiry'));
        return;
      }
    }
    const gateAmount = (on: boolean, amount: number) => {
      if (!values.eligibility_enabled || !on) return 0;
      const num = Number(amount);
      return Number.isFinite(num) && num > 0 ? num : 0.01;
    };
    if (values.eligibility_enabled) {
      const picked = [
        values.cond_min_balance_on,
        values.cond_month_spend_on,
        values.cond_total_spend_on,
        values.cond_month_recharge_on,
        values.cond_total_recharge_on,
      ].filter(Boolean).length;
      if (picked === 0) {
        msgApi.error(t('redemptions.gen_err_pick_one_condition'));
        return;
      }
    }
    const grantDays = Math.trunc(Number(values.valid_days) || 0);
    if ((values.code_type === 'model_voucher' || values.code_type === 'model_voucher_count' || values.code_type === 'playground_space') && values.grant_permanent === false) {
      if (grantDays < 1 || grantDays > 36500) {
        msgApi.error(t('redemptions.gen_err_grant_days'));
        return;
      }
    }
    const isBalanceCode = values.code_type !== 'model_voucher' && values.code_type !== 'model_voucher_count' && values.code_type !== 'playground_space';
    const isVoucherCode = values.code_type === 'model_voucher';
    const isVoucherCountCode = values.code_type === 'model_voucher_count';
    const countSelectedMode = isVoucherCountCode && values.count_model_scope === 'selected';
    let countTotalUnlimited = countSelectedMode && !!values.total_unlimited;
    let sysQuota = isVoucherCountCode ? Math.trunc(Number(values.quota || 0)) : Number(values.quota || 0);
    const giftQuota = isBalanceCode ? Number(values.gift_quota || 0) : 0;
    if (isBalanceCode && sysQuota <= 0 && giftQuota <= 0) {
      msgApi.error(t('redemptions.gen_err_sys_or_gift_positive'));
      return;
    }
    const cleanedModelCounts: Record<string, number> = {};
    if (countSelectedMode) {
      const selectedModels: string[] = Array.isArray(values.allowed_models)
        ? values.allowed_models.map((item: unknown) => String(item).trim()).filter(Boolean)
        : [];
      const selectedSet = new Set(selectedModels);
      if (values.model_counts) {
        for (const [k, v] of Object.entries(values.model_counts)) {
          const key = String(k).trim();
          const num = Math.trunc(Number(v));
          if (key && selectedSet.has(key) && Number.isFinite(num) && num >= 1 && num <= 1_000_000) {
            cleanedModelCounts[key] = num;
          }
        }
      }
      if (
        !countTotalUnlimited &&
        selectedModels.length > 0 &&
        Object.keys(cleanedModelCounts).length === selectedModels.length &&
        sysQuota <= 0
      ) {
        countTotalUnlimited = true;
      }
      if (countTotalUnlimited) {
        for (const key of selectedModels) {
          const c = cleanedModelCounts[key];
          if (!c || c < 1) {
            const m = models.find((item) => item.mid === key || item.model_id === key);
            msgApi.error(
              t('redemptions.gen_err_model_count_required_each', {
                model: m?.name || m?.model_id || key,
                defaultValue: `已开启不限总调用次数，请为模型「${m?.name || m?.model_id || key}」设置独立调用次数（≥ 1 次）`,
              }),
            );
            return;
          }
        }
        sysQuota = Object.values(cleanedModelCounts).reduce((sum, c) => sum + c, 0);
      } else {
        if (sysQuota < 1 || sysQuota > 1_000_000) {
          msgApi.error(t('redemptions.gen_err_voucher_count_range'));
          return;
        }
        for (const [key, c] of Object.entries(cleanedModelCounts)) {
          if (c > sysQuota) {
            const m = models.find((item) => item.mid === key || item.model_id === key);
            msgApi.error(
              t('redemptions.gen_err_model_count_exceeds_total', {
                model: m?.name || m?.model_id || key,
                count: c,
                total: sysQuota,
                defaultValue: `模型「${m?.name || m?.model_id || key}」独立调用次数（${c} 次）大于当前总调用次数（${sysQuota} 次）；若不需要总次数限制，请切换为「不限总调用次数（按各模型独立次数）」`,
              }),
            );
            return;
          }
        }
        if (selectedModels.length > 0 && Object.keys(cleanedModelCounts).length === selectedModels.length) {
          const sumCounts = Object.values(cleanedModelCounts).reduce((sum, c) => sum + c, 0);
          if (sumCounts < sysQuota) {
            msgApi.error(
              t('redemptions.gen_err_model_count_sum_below_total', {
                sum: sumCounts,
                total: sysQuota,
                defaultValue: `所有已选模型均设置了独立次数上限，合计（${sumCounts} 次）小于当前总调用次数（${sysQuota} 次）；若不需要总次数限制，请切换为「不限总调用次数（按各模型独立次数）」`,
              }),
            );
            return;
          }
        }
      }
    } else if (isVoucherCountCode && (sysQuota < 1 || sysQuota > 1_000_000)) {
      msgApi.error(t('redemptions.gen_err_voucher_count_range'));
      return;
    }
    const rawWorth = Number(values.worth_quota || 0);
    const worthQuota = isVoucherCode && Number.isFinite(rawWorth) && rawWorth > 0 ? rawWorth : 0;
    const rawVoucherDiscount = Number(values.voucher_discount);
    const resolvedVoucherDiscount =
      isVoucherCode && Number.isFinite(rawVoucherDiscount) && rawVoucherDiscount > 0 && rawVoucherDiscount <= 1
        ? rawVoucherDiscount
        : 1;
    const cleanedModelDiscounts: Record<string, number> = {};
    if (isVoucherCode && values.model_discounts) {
      const selectedSet = new Set(Array.isArray(values.allowed_models) ? values.allowed_models : []);
      for (const [k, v] of Object.entries(values.model_discounts)) {
        const key = String(k).trim();
        const num = Number(v);
        if (key && selectedSet.has(key) && Number.isFinite(num) && num > 0 && num <= 1) {
          const m = models.find((item) => item.mid === key || item.model_id === key);
          const rawFloor = m ? resolveModelVoucherFloor(m) : null;
          if (m && rawFloor != null) {
            const floor = Math.min(1, rawFloor);
            if (num + 1e-9 < floor) {
              msgApi.error(
                t('redemptions.gen_err_discount_below_floor', {
                  model: m.name || m.model_id || key,
                  discount: formatZhe(num, t),
                  floor: formatZhe(floor, t),
                }),
              );
              return;
            }
          }
          cleanedModelDiscounts[key] = num;
        }
      }
    }
    const maxUses = resolveUsageLimit(values.max_uses_limit);
    const activityLimit = resolveUsageLimit(values.activity_limit);
    const allowMultiple = maxUses !== 1;
    const payload = {
      name: values.name?.trim(),
      description: values.description?.trim() || '',
      remark: values.remark?.trim() || '',
      count: values.count,
      quota: sysQuota,
      gift_quota: giftQuota,
      worth_quota: worthQuota,
      voucher_discount: resolvedVoucherDiscount,
      model_discounts: cleanedModelDiscounts,
      total_unlimited: countTotalUnlimited ? 1 : 0,
      model_counts: cleanedModelCounts,
      permanent: !!values.permanent,
      expires_at: values.permanent
        ? null
        : (values.expires_at ? dayjs(values.expires_at).toISOString() : null),
      effective_immediately: values.effective_immediately !== false,
      starts_at: values.effective_immediately === false && values.starts_at
        ? dayjs(values.starts_at).toISOString()
        : null,
      allow_multiple: allowMultiple,
      max_uses: maxUses,
      per_user_limit: allowMultiple ? -1 : 1,
      per_user_activity_limit: activityLimit,
      code_type: values.code_type === 'model_voucher'
        ? 'model_voucher'
        : values.code_type === 'model_voucher_count'
          ? 'model_voucher_count'
          : values.code_type === 'playground_space'
            ? 'playground_space'
            : 'balance',
      allowed_models: values.code_type === 'model_voucher'
        ? (Array.isArray(values.allowed_models) ? values.allowed_models : [])
        : values.code_type === 'model_voucher_count'
          ? (values.count_model_scope === 'selected' && Array.isArray(values.allowed_models) ? values.allowed_models : [])
          : [],
      valid_days: values.code_type === 'model_voucher' || values.code_type === 'model_voucher_count' || values.code_type === 'playground_space'
        ? (values.grant_permanent !== false ? 0 : Math.trunc(Number(values.valid_days) || 0))
        : 0,
      condition_match: values.eligibility_enabled && values.condition_match === 1 ? 1 : 0,
      cond_min_balance: gateAmount(values.cond_min_balance_on, values.cond_min_balance),
      cond_month_spend: gateAmount(values.cond_month_spend_on, values.cond_month_spend),
      cond_total_spend: gateAmount(values.cond_total_spend_on, values.cond_total_spend),
      cond_month_recharge: gateAmount(values.cond_month_recharge_on, values.cond_month_recharge),
      cond_total_recharge: gateAmount(values.cond_total_recharge_on, values.cond_total_recharge),
    };
    setSubmitting(true);
    try {
      const resp = await (request.post('/redemptions', payload) as unknown as Promise<GenerateResponse>);
      if (resp.success) {
        msgApi.success(t('common.success'));
        setGenerated({
          ...resp,
          description: resp.description ?? payload.description,
          remark: resp.remark ?? payload.remark,
        });
      }
    } catch (e) {
      console.error(e);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <Card variant="borderless" className="redemption-generate" styles={{ body: { padding: 12 } }}>
      <div className="rg-page-head">
        <Button size="small" icon={<ArrowLeftOutlined />} onClick={() => navigate(listUrl)} />
        <div>
          <div className="rg-page-title">{t('redemptions.add')}</div>
          <div className="rg-page-desc">
            {t('redemptions.gen_page_desc')}
          </div>
        </div>
      </div>

      {generated ? (
        <section className="rg-section">
          <div className="rg-section-head">
            <div className="rg-section-title">{t('redemptions.codes_generated')}</div>
            <div className="rg-page-desc">
              {t('redemptions.gen_result_summary', { id: generated.activity_id || '-', count: generated.codes.length })}
              {generated.remark?.trim()
                ? t('redemptions.gen_result_remark', { remark: generated.remark.trim() })
                : ''}
            </div>
          </div>
          <div className="rg-section-body">
            {generated.description?.trim() && (
              <div
                style={{
                  padding: '8px 12px',
                  borderRadius: 6,
                  background: 'var(--ant-color-fill-quaternary)',
                  border: '1px solid var(--ant-color-border-secondary)',
                  fontSize: 12,
                  lineHeight: 1.5,
                }}
              >
                <Text type="secondary" style={{ fontSize: 12, marginRight: 6 }}>
                  {t('redemptions.gen_slogan_label')}
                </Text>
                <Text style={{ fontSize: 12, whiteSpace: 'pre-wrap' }}>{generated.description.trim()}</Text>
              </div>
            )}
            <div className="rg-actions" style={{ marginBottom: 8 }}>
              <Button size="small" icon={<CopyOutlined />} onClick={() => copyToClipboard(generated.codes.join('\n'))}>
                {t('redemptions.gen_copy_all_codes')}
              </Button>
              {generated.description?.trim() && (
                <Button
                  size="small"
                  icon={<CopyOutlined />}
                  onClick={() => copyToClipboard(`${generated.description!.trim()}\n${generated.codes.join('\n')}`)}
                >
                  {t('redemptions.gen_copy_with_slogan')}
                </Button>
              )}
              <Button size="small" icon={<DownloadOutlined />} onClick={() => downloadCodes(generated.activity_id, generated.codes, generated.description)}>
                {t('redemptions.gen_download_all')}
              </Button>
              <Button size="small" onClick={() => { setGenerated(null); form.resetFields(); }}>
                {t('redemptions.gen_generate_more')}
              </Button>
              <Button size="small" type="primary" onClick={() => navigate(listUrl)}>
                {t('redemptions.back_to_list')}
              </Button>
            </div>
            <div className="rg-code-list">
              {generated.codes.map((code) => (
                <div key={code} className="rg-code-row">
                  <Text style={{ fontFamily: 'monospace', fontSize: 13 }}>{code}</Text>
                  <Space size={4}>
                    {generated.description?.trim() && (
                      <Button
                        type="text"
                        size="small"
                        onClick={() => copyToClipboard(`${generated.description!.trim()}\n${t('redemptions.code_prefix')}${code}`)}
                      >
                        {t('redemptions.gen_copy_row_with_slogan')}
                      </Button>
                    )}
                    <Button type="text" size="small" icon={<CopyOutlined />} onClick={() => copyToClipboard(code)} />
                  </Space>
                </div>
              ))}
            </div>
          </div>
        </section>
      ) : (
        <Form
          form={form}
          layout="vertical"
          initialValues={formInitial}
          onFinish={handleCreate}
          className="rg-stack"
        >
          <section className="rg-section">
            <div className="rg-section-head">
              <div className="rg-section-title">{t('redemptions.gen_section_activity')}</div>
            </div>
            <div className="rg-section-body">
              <Form.Item
                name="name"
                label={t('redemptions.name')}
                rules={[{ required: true, message: t('redemptions.gen_err_name_required') }]}
              >
                <Input placeholder={t('redemptions.gen_name_placeholder')} />
              </Form.Item>
              <Form.Item
                name="description"
                label={t('redemptions.gen_slogan_field_label')}
                extra={t('redemptions.gen_slogan_field_extra')}
              >
                <Input.TextArea
                  rows={2}
                  maxLength={500}
                  showCount
                  placeholder={t('redemptions.gen_slogan_placeholder')}
                />
              </Form.Item>
              <Form.Item
                name="remark"
                label={t('redemptions.gen_remark_field_label')}
                extra={t('redemptions.gen_remark_field_extra')}
              >
                <Input
                  maxLength={500}
                  placeholder={t('redemptions.gen_remark_placeholder')}
                />
              </Form.Item>
              <Form.Item
                name="code_type"
                label={t('redemptions.gen_code_type_label')}
                rules={[{ required: true }]}
                extra={
                  codeType === 'model_voucher'
                    ? t('redemptions.gen_code_type_extra_voucher')
                    : codeType === 'model_voucher_count'
                      ? t('redemptions.gen_code_type_extra_voucher_count')
                      : codeType === 'playground_space'
                        ? t('redemptions.gen_code_type_extra_space')
                        : t('redemptions.gen_code_type_extra_balance')
                }
              >
                <TwoChoiceButtons
                  options={[
                    { label: t('redemptions.gen_code_type_balance'), value: 'balance' },
                    { label: t('redemptions.gen_code_type_voucher'), value: 'model_voucher' },
                    { label: t('redemptions.gen_code_type_voucher_count'), value: 'model_voucher_count' },
                    { label: t('redemptions.gen_code_type_space'), value: 'playground_space' },
                  ]}
                />
              </Form.Item>
            </div>
          </section>

          {codeType === 'model_voucher_count' && (
            <section className="rg-section">
              <div className="rg-section-head">
                <div className="rg-section-title">{t('redemptions.gen_section_models_count')}</div>
                <div className="rg-page-desc">
                  {t('redemptions.gen_section_models_count_desc')}
                </div>
              </div>
              <div className="rg-section-body">
                <Form.Item name="count_model_scope" hidden>
                  <Input />
                </Form.Item>
                <Form.Item name="total_unlimited" hidden>
                  <Input />
                </Form.Item>
                <Form.Item
                  label={t('redemptions.gen_count_model_scope_label')}
                  extra={
                    countModelScope !== 'selected'
                      ? t('redemptions.gen_count_mode_all_extra', {
                        defaultValue: '全站所有模型共用单张卡总调用次数。如需为不同模型分别设置独立调用次数（如模型A设20次、模型B设30次），请点击右侧按钮。',
                      })
                      : totalUnlimited
                        ? t('redemptions.gen_count_limit_mode_unlimited_extra', {
                          defaultValue: '当前不限总调用次数：无需填写总次数，直接在下方表格「独立调用次数」列为各模型分别输入次数（如模型A设20次、模型B设30次）即可自动勾选并生效。',
                        })
                        : t('redemptions.gen_count_limit_mode_total_extra', {
                          defaultValue: '当前限制总调用次数：在下方设置单张卡总调用次数；已选模型可留空共用总次数，也可为部分或全部模型单独设置调用次数上限。',
                        })
                  }
                >
                  <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap' }}>
                    <Button
                      type={countModelScope !== 'selected' ? 'primary' : 'default'}
                      onClick={() => {
                        form.setFieldsValue({
                          count_model_scope: 'all',
                          total_unlimited: false,
                        });
                      }}
                    >
                      {t('redemptions.gen_count_model_scope_all')}
                    </Button>
                    <Button
                      type={countModelScope === 'selected' && !!totalUnlimited ? 'primary' : 'default'}
                      onClick={() => {
                        form.setFieldsValue({
                          count_model_scope: 'selected',
                          total_unlimited: true,
                        });
                      }}
                    >
                      {t('redemptions.gen_count_mode_selected_unlimited', {
                        defaultValue: '指定模型 · 不限总调用次数（按各模型分别设置独立次数）',
                      })}
                    </Button>
                    <Button
                      type={countModelScope === 'selected' && !totalUnlimited ? 'primary' : 'default'}
                      onClick={() => {
                        form.setFieldsValue({
                          count_model_scope: 'selected',
                          total_unlimited: false,
                        });
                      }}
                    >
                      {t('redemptions.gen_count_mode_selected_total', {
                        defaultValue: '指定模型 · 限制总调用次数（模型可共用或设独立上限）',
                      })}
                    </Button>
                  </div>
                </Form.Item>
                {countModelScope === 'selected' && (
                  <>
                    {!!totalUnlimited && Array.isArray(allowedModels) && allowedModels.length > 0 && (
                      <div
                        style={{
                          padding: '8px 10px',
                          marginBottom: 8,
                          borderRadius: 6,
                          background: 'var(--ant-color-fill-quaternary)',
                          border: '1px solid var(--ant-color-border-secondary)',
                          display: 'flex',
                          alignItems: 'center',
                          gap: 6,
                          flexWrap: 'wrap',
                          fontSize: 12,
                        }}
                      >
                        <Text strong style={{ fontSize: 12 }}>
                          {t('redemptions.gen_configured_independent_counts', {
                            defaultValue: '已配置各模型独立次数（无总次数限制）：',
                          })}
                        </Text>
                        {allowedModels.map((rawKey: string) => {
                          const key = String(rawKey).trim();
                          const m = models.find((item) => item.mid === key || item.model_id === key);
                          const label = m?.model_id || m?.name || key;
                          const cnt = Math.trunc(Number(modelCounts?.[key] ?? modelCounts?.[m?.model_id || ''] ?? 0));
                          return (
                            <Tag key={key} color={cnt >= 1 ? 'cyan' : 'warning'} style={{ margin: 0 }}>
                              {label}: {cnt >= 1 ? `${cnt} ${t('redemptions.times_unit')}` : t('redemptions.gen_model_count_required_placeholder', { defaultValue: '待填写次数' })}
                            </Tag>
                          );
                        })}
                      </div>
                    )}
                    {!totalUnlimited &&
                      Array.isArray(allowedModels) &&
                      allowedModels.length > 0 &&
                      allowedModels.every((rawKey: string) => {
                        const key = String(rawKey).trim();
                        const m = models.find((item) => item.mid === key || item.model_id === key);
                        return Math.trunc(Number(modelCounts?.[key] ?? modelCounts?.[m?.model_id || ''] ?? 0)) >= 1;
                      }) && (
                        <div
                          style={{
                            padding: '8px 10px',
                            marginBottom: 8,
                            borderRadius: 6,
                            background: 'var(--ant-color-warning-bg)',
                            border: '1px solid var(--ant-color-warning-border)',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 8,
                            flexWrap: 'wrap',
                            fontSize: 12,
                          }}
                        >
                          <span>
                            {t('redemptions.gen_all_models_count_set_hint', {
                              count: allowedModels.length,
                              sum: unlimitedCountSum,
                              defaultValue: `已为全部 ${allowedModels.length} 个所选模型设置独立调用次数（合计 ${unlimitedCountSum} 次）。若不需要总次数限制，可一键切换：`,
                            })}
                          </span>
                          <Space size={6}>
                            <Button
                              size="small"
                              type="primary"
                              onClick={() => form.setFieldValue('total_unlimited', true)}
                            >
                              {t('redemptions.gen_switch_to_total_unlimited', '切换为「不限总调用次数（按各模型独立次数）」')}
                            </Button>
                            {Number(quotaWatch) !== unlimitedCountSum && (
                              <Button
                                size="small"
                                onClick={() => form.setFieldValue('quota', unlimitedCountSum)}
                              >
                                {t('redemptions.gen_set_total_count_to', {
                                  sum: unlimitedCountSum,
                                  defaultValue: `将总次数设为 ${unlimitedCountSum} 次`,
                                })}
                              </Button>
                            )}
                          </Space>
                        </div>
                      )}
                    <Form.Item name="model_counts" hidden>
                      <Input />
                    </Form.Item>
                    <Form.Item
                      name="allowed_models"
                      rules={[{
                        validator: async (_, value) => {
                          if (Array.isArray(value) && value.length > 0) return;
                          throw new Error(t('redemptions.gen_err_select_one_model'));
                        },
                      }]}
                    >
                      <ModelPicker
                        models={models}
                        providers={providers}
                        types={modelTypes}
                        loading={modelsLoading}
                        hideDiscounts
                        countMode
                        totalUnlimited={!!totalUnlimited}
                        modelCounts={modelCounts}
                        onModelCountsChange={(next) => form.setFieldValue('model_counts', next)}
                      />
                    </Form.Item>
                  </>
                )}
              </div>
            </section>
          )}

          {codeType === 'model_voucher' && (
            <section className="rg-section">
              <div className="rg-section-head">
                <div className="rg-section-title">{t('redemptions.gen_section_models')}</div>
                <div className="rg-page-desc">
                  {t('redemptions.gen_section_models_desc')}
                </div>
              </div>
              <div className="rg-section-body">
                <div
                  style={{
                    padding: '8px 10px',
                    marginBottom: 8,
                    borderRadius: 6,
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                  }}
                >
                  <Row gutter={12} align="middle">
                    <Col xs={24} sm={8}>
                      <Form.Item
                        name="voucher_discount"
                        label={t('redemptions.gen_voucher_discount_label')}
                        extra={t('redemptions.gen_voucher_discount_extra')}
                        style={{ marginBottom: 0 }}
                      >
                        <InputNumber
                          min={0.001}
                          max={1}
                          step={0.05}
                          precision={3}
                          style={{ width: '100%' }}
                          placeholder={t('redemptions.gen_voucher_discount_placeholder')}
                        />
                      </Form.Item>
                    </Col>
                    <Col xs={24} sm={16}>
                      <div style={{ fontSize: 12, lineHeight: 1.5, color: 'var(--ant-color-text-secondary)' }}>
                        <div>
                          <Text strong style={{ fontSize: 12 }}>
                            {t('redemptions.gen_discount_rule_title')}{' '}
                          </Text>
                          {t('redemptions.gen_discount_rule_body_prefix')}{' '}
                          <Text strong style={{ fontSize: 12, margin: '0 4px' }}>
                            {formatZhe(voucherDiscount, t)}
                          </Text>
                          {t('redemptions.gen_discount_rule_body_suffix')}
                        </div>
                        <div>
                          {t('redemptions.gen_discount_rule_floor_note')}
                        </div>
                      </div>
                    </Col>
                  </Row>
                </div>

                <Form.Item name="model_discounts" hidden>
                  <Input />
                </Form.Item>

                <Form.Item
                  name="allowed_models"
                  rules={[{
                    validator: async (_, value) => {
                      if (Array.isArray(value) && value.length > 0) return;
                      throw new Error(t('redemptions.gen_err_select_one_model'));
                    },
                  }]}
                >
                  <ModelPicker
                    models={models}
                    providers={providers}
                    types={modelTypes}
                    loading={modelsLoading}
                    voucherDiscount={voucherDiscount}
                    modelDiscounts={modelDiscounts}
                    onModelDiscountsChange={(next) => form.setFieldValue('model_discounts', next)}
                  />
                </Form.Item>
              </div>
            </section>
          )}

          <section className="rg-section">
            <div className="rg-section-head">
              <div className="rg-section-title">{t('redemptions.gen_section_value_qty')}</div>
            </div>
            <div className="rg-section-body">
              {codeType === 'model_voucher' ? (
                <Row gutter={12}>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      name="quota"
                      label={t('redemptions.gen_voucher_quota_label', { symbol: currencySymbol })}
                      rules={[
                        { required: true, message: t('redemptions.gen_err_quota_required') },
                        {
                          validator: async (_, value) => {
                            if (!(Number(value) > 0)) {
                              throw new Error(t('redemptions.gen_err_quota_positive'));
                            }
                          },
                        },
                      ]}
                      extra={t('redemptions.gen_voucher_quota_extra')}
                      style={{ marginBottom: 0 }}
                    >
                      <InputNumber min={0.01} style={{ width: '100%' }} />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      name="worth_quota"
                      label={t('redemptions.gen_worth_quota_label', { symbol: currencySymbol })}
                      extra={t('redemptions.gen_worth_quota_extra')}
                      style={{ marginBottom: 0 }}
                    >
                      <InputNumber min={0} style={{ width: '100%' }} placeholder={t('redemptions.gen_worth_quota_placeholder')} />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item name="count" label={t('redemptions.gen_count_label')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                      <InputNumber min={1} max={100} style={{ width: '100%' }} />
                    </Form.Item>
                  </Col>
                </Row>
              ) : codeType === 'model_voucher_count' ? (
                <Row gutter={12}>
                  <Col span={12}>
                    {countModelScope === 'selected' && totalUnlimited ? (
                      <Form.Item
                        label={t('redemptions.gen_voucher_count_auto_sum_label', { defaultValue: '单张次数券计次规则（不限总调用次数 · 按各模型独立计次）' })}
                        extra={t('redemptions.gen_voucher_count_auto_sum_extra', { defaultValue: '当前已选择「不限总调用次数」，无需设置总次数限制，各所选模型按上方独立填写的调用次数各自抵扣。' })}
                        style={{ marginBottom: 0 }}
                      >
                        <div
                          style={{
                            minHeight: 32,
                            padding: '4px 10px',
                            borderRadius: 6,
                            background: 'var(--ant-color-fill-quaternary)',
                            border: '1px solid var(--ant-color-border-secondary)',
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 8,
                            flexWrap: 'wrap',
                            fontSize: 12,
                          }}
                        >
                          <Text strong style={{ fontSize: 12 }}>
                            {t('redemptions.total_unlimited_tag', { defaultValue: '不限总次数' })} · {t('redemptions.gen_per_model_count_suffix', '按各模型独立计次')}
                          </Text>
                          <Tag color="cyan" style={{ margin: 0 }}>
                            {Array.isArray(allowedModels) && allowedModels.length > 0
                              ? t('redemptions.gen_selected_models_sum_summary', {
                                  count: allowedModels.length,
                                  sum: unlimitedCountSum,
                                  defaultValue: `已选 ${allowedModels.length} 个模型 · 各模型合计 ${unlimitedCountSum} 次`,
                                })
                              : t('redemptions.gen_select_models_and_fill_counts_hint', '请在上方选择模型并填写独立次数')}
                          </Tag>
                        </div>
                      </Form.Item>
                    ) : (
                      <Form.Item
                        name="quota"
                        label={t('redemptions.gen_voucher_count_quota_label')}
                        rules={[
                          {
                            validator: async (_, value) => {
                              if (
                                form.getFieldValue('count_model_scope') === 'selected' &&
                                form.getFieldValue('total_unlimited')
                              ) {
                                return;
                              }
                              const mids: string[] = form.getFieldValue('allowed_models') || [];
                              const map: Record<string, number> = form.getFieldValue('model_counts') || {};
                              const allConfigured =
                                form.getFieldValue('count_model_scope') === 'selected' &&
                                mids.length > 0 &&
                                mids.every((k) => Number(map[k]) >= 1);
                              if ((value === null || value === undefined || value === '') && allConfigured) {
                                return;
                              }
                              const num = Number(value);
                              if (!Number.isInteger(num) || num < 1 || num > 1000000) {
                                throw new Error(t('redemptions.gen_err_voucher_count_range'));
                              }
                            },
                          },
                        ]}
                        extra={t('redemptions.gen_voucher_count_quota_extra')}
                        style={{ marginBottom: 0 }}
                      >
                        <InputNumber
                          min={1}
                          max={1000000}
                          precision={0}
                          style={{ width: '100%' }}
                        />
                      </Form.Item>
                    )}
                  </Col>
                  <Col span={12}>
                    <Form.Item name="count" label={t('redemptions.gen_count_label')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                      <InputNumber min={1} max={100} style={{ width: '100%' }} />
                    </Form.Item>
                  </Col>
                </Row>
              ) : codeType === 'playground_space' ? (
                <Row gutter={12}>
                  <Col span={12}>
                    <Form.Item
                      name="quota"
                      label={t('redemptions.gen_space_mb_label')}
                      rules={[
                        { required: true, message: t('redemptions.gen_err_space_required') },
                        {
                          validator: async (_, value) => {
                            const num = Number(value);
                            if (!Number.isInteger(num) || num < 1 || num > 1048576) {
                              throw new Error(t('redemptions.gen_err_space_range'));
                            }
                          },
                        },
                      ]}
                      extra={t('redemptions.gen_space_mb_extra')}
                      style={{ marginBottom: 0 }}
                    >
                      <InputNumber
                        min={1}
                        max={1048576}
                        precision={0}
                        style={{ width: '100%' }}
                      />
                    </Form.Item>
                  </Col>
                  <Col span={12}>
                    <Form.Item name="count" label={t('redemptions.gen_count_label')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                      <InputNumber min={1} max={100} style={{ width: '100%' }} />
                    </Form.Item>
                  </Col>
                </Row>
              ) : (
                <Row gutter={12}>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      name="quota"
                      dependencies={['gift_quota']}
                      label={t('redemptions.gen_sys_balance_label', { symbol: currencySymbol })}
                      rules={[
                        {
                          validator: async (_, value) => {
                            const sysVal = Number(value || 0);
                            const giftVal = Number(form.getFieldValue('gift_quota') || 0);
                            if (sysVal < 0) {
                              throw new Error(t('redemptions.gen_err_sys_negative'));
                            }
                            if (sysVal <= 0 && giftVal <= 0) {
                              throw new Error(t('redemptions.gen_err_sys_or_gift_positive'));
                            }
                          },
                        },
                      ]}
                      extra={t('redemptions.gen_sys_balance_extra')}
                      style={{ marginBottom: 0 }}
                    >
                      <InputNumber min={0} step={1} style={{ width: '100%' }} placeholder="0" />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item
                      name="gift_quota"
                      dependencies={['quota']}
                      label={t('redemptions.gen_gift_balance_label', { symbol: currencySymbol })}
                      rules={[
                        {
                          validator: async (_, value) => {
                            const giftVal = Number(value || 0);
                            const sysVal = Number(form.getFieldValue('quota') || 0);
                            if (giftVal < 0) {
                              throw new Error(t('redemptions.gen_err_gift_negative'));
                            }
                            if (sysVal <= 0 && giftVal <= 0) {
                              throw new Error(t('redemptions.gen_err_sys_or_gift_positive'));
                            }
                          },
                        },
                      ]}
                      extra={t('redemptions.gen_gift_balance_extra')}
                      style={{ marginBottom: 0 }}
                    >
                      <InputNumber min={0} step={1} style={{ width: '100%' }} placeholder="0" />
                    </Form.Item>
                  </Col>
                  <Col xs={24} sm={8}>
                    <Form.Item name="count" label={t('redemptions.gen_count_label')} rules={[{ required: true }]} style={{ marginBottom: 0 }}>
                      <InputNumber min={1} max={100} style={{ width: '100%' }} />
                    </Form.Item>
                  </Col>
                </Row>
              )}
            </div>
          </section>

          <section className="rg-section">
            <div className="rg-section-head">
              <div className="rg-section-title">{t('redemptions.gen_section_schedule')}</div>
            </div>
            <div className="rg-section-body">
              <Form.Item name="effective_immediately" label={t('redemptions.gen_starts_label')} rules={[{ required: true }]}>
                <TwoChoiceButtons
                  options={[
                    { label: t('redemptions.gen_starts_immediate'), value: true },
                    { label: t('redemptions.gen_starts_scheduled'), value: false },
                  ]}
                />
              </Form.Item>
              {effectiveImmediately === false && (
                <Form.Item
                  name="starts_at"
                  label={t('redemptions.gen_starts_at_label')}
                  rules={[{ required: true, message: t('redemptions.gen_err_starts_at_required') }]}
                  extra={t('redemptions.gen_starts_at_extra')}
                >
                  <QuickTimeInput
                    baseTime={dayjs()}
                    presets={commonTimePresets}
                    durationLabel={t('redemptions.gen_quick_input_label')}
                    disabledDate={(current) => !!current && current < dayjs().startOf('day')}
                    placeholder={t('redemptions.gen_starts_at_placeholder')}
                  />
                </Form.Item>
              )}
              <Form.Item
                name="permanent"
                label={t('redemptions.gen_code_validity_label')}
                extra={codeType === 'model_voucher' || codeType === 'model_voucher_count'
                  ? t('redemptions.gen_code_validity_extra_voucher')
                  : codeType === 'playground_space'
                    ? t('redemptions.gen_code_validity_extra_space')
                    : undefined}
                rules={[{ required: true }]}
              >
                <TwoChoiceButtons
                  options={[
                    { label: t('redemptions.permanent'), value: true },
                    { label: t('redemptions.gen_set_expiry_time'), value: false },
                  ]}
                />
              </Form.Item>
              {permanent === false && (
                <Form.Item
                  name="expires_at"
                  label={t('redemptions.gen_expires_at_label')}
                  rules={[{ required: true, message: t('redemptions.gen_err_expires_at_required') }]}
                  extra={t('redemptions.gen_expires_at_extra')}
                >
                  <QuickTimeInput
                    baseTime={baseForExpiry}
                    presets={commonTimePresets}
                    durationLabel={t('redemptions.gen_quick_input_label')}
                    disabledDate={(current) => !!current && current < baseForExpiry.startOf('day')}
                    placeholder={t('redemptions.gen_expires_at_placeholder')}
                  />
                </Form.Item>
              )}
            </div>
          </section>

          {(codeType === 'model_voucher' || codeType === 'model_voucher_count' || codeType === 'playground_space') && (
            <section className="rg-section">
              <div className="rg-section-head">
                <div className="rg-section-title">
                  {codeType === 'playground_space'
                    ? t('redemptions.storage_validity_after_redeem')
                    : t('redemptions.voucher_validity_after_redeem')}
                </div>
              </div>
              <div className="rg-section-body">
                <Form.Item
                  name="grant_permanent"
                  label={codeType === 'playground_space'
                    ? t('redemptions.storage_validity_after_redeem')
                    : t('redemptions.voucher_validity_after_redeem')}
                  extra={codeType === 'playground_space'
                    ? t('redemptions.gen_grant_validity_extra_space')
                    : t('redemptions.gen_grant_validity_extra_voucher')}
                  rules={[{ required: true }]}
                >
                  <TwoChoiceButtons
                    options={[
                      { label: t('redemptions.gen_keep_permanently'), value: true },
                      { label: t('redemptions.gen_set_length'), value: false },
                    ]}
                  />
                </Form.Item>
                {grantPermanent === false && (
                  <Form.Item
                    name="valid_days"
                    label={t('redemptions.gen_valid_days_label')}
                    rules={[{ required: true, message: t('redemptions.gen_err_grant_days') }]}
                  >
                    <GrantDurationInput />
                  </Form.Item>
                )}
              </div>
            </section>
          )}

          <section className="rg-section">
            <div className="rg-section-head">
              <div className="rg-section-title">{t('redemptions.gen_section_rules')}</div>
            </div>
            <div className="rg-section-body">
              <Form.Item
                name="max_uses_limit"
                label={t('redemptions.gen_max_uses_label')}
                extra={t('redemptions.gen_max_uses_extra')}
              >
                <UsageLimitInput max={100000} />
              </Form.Item>
              <Form.Item
                name="activity_limit"
                label={t('redemptions.gen_activity_limit_label')}
                extra={t('redemptions.gen_activity_limit_extra')}
              >
                <UsageLimitInput max={10000} />
              </Form.Item>
            </div>
          </section>

          <section className="rg-section">
            <div className="rg-section-head">
              <div className="rg-section-title">{t('redemptions.gen_section_eligibility')}</div>
              <div className="rg-page-desc">
                {t('redemptions.gen_section_eligibility_desc')}
              </div>
            </div>
            <div className="rg-section-body">
              <Form.Item noStyle shouldUpdate>
                {() => {
                  const enabled = !!form.getFieldValue('eligibility_enabled');
                  const rows: Array<{ on: string; amount: string; label: string }> = [
                    { on: 'cond_min_balance_on', amount: 'cond_min_balance', label: t('redemptions.cond_min_balance') },
                    { on: 'cond_month_spend_on', amount: 'cond_month_spend', label: t('redemptions.cond_month_spend') },
                    { on: 'cond_total_spend_on', amount: 'cond_total_spend', label: t('redemptions.cond_total_spend') },
                    { on: 'cond_month_recharge_on', amount: 'cond_month_recharge', label: t('redemptions.cond_month_recharge') },
                    { on: 'cond_total_recharge_on', amount: 'cond_total_recharge', label: t('redemptions.cond_total_recharge') },
                  ];
                  return (
                    <>
                      <Form.Item name="eligibility_enabled" label={t('redemptions.gen_restriction_label')} rules={[{ required: true }]}>
                        <TwoChoiceButtons
                          options={[
                            { label: t('redemptions.gen_no_restriction'), value: false },
                            { label: t('redemptions.gen_set_conditions'), value: true },
                          ]}
                        />
                      </Form.Item>
                      {rows.map((row) => (
                        <React.Fragment key={`${row.on}_hidden`}>
                          <Form.Item name={row.on} hidden>
                            <Input />
                          </Form.Item>
                          <Form.Item name={row.amount} hidden>
                            <InputNumber />
                          </Form.Item>
                        </React.Fragment>
                      ))}
                      {enabled && (
                        <>
                          <Form.Item name="condition_match" label={t('redemptions.gen_condition_match_label')} rules={[{ required: true }]}>
                            <TwoChoiceButtons
                              options={[
                                { label: t('redemptions.cond_match_all'), value: 0 },
                                { label: t('redemptions.cond_match_any'), value: 1 },
                              ]}
                            />
                          </Form.Item>
                          {rows.map((row) => (
                            <Form.Item key={row.on} label={row.label}>
                              <GateAmount
                                enabled={!!form.getFieldValue(row.on)}
                                onToggle={(on) => form.setFieldValue(row.on, on)}
                                amount={form.getFieldValue(row.amount)}
                                onAmount={(amount) => form.setFieldValue(row.amount, amount)}
                                currencySymbol={currencySymbol}
                              />
                            </Form.Item>
                          ))}
                        </>
                      )}
                    </>
                  );
                }}
              </Form.Item>
            </div>
          </section>

          <div className="rg-footer">
            <Button size="small" onClick={() => navigate(listUrl)}>{t('common.cancel')}</Button>
            <Button size="small" type="primary" loading={submitting} onClick={() => form.submit()}>
              {t('redemptions.add')}
            </Button>
          </div>
        </Form>
      )}
      <style>{`
        .redemption-generate .rg-page-head {
          display: flex;
          align-items: flex-start;
          gap: 8px;
          margin-bottom: 10px;
        }
        .redemption-generate .rg-page-title {
          font-size: 16px;
          font-weight: 600;
          line-height: 22px;
        }
        .redemption-generate .rg-page-desc {
          margin-top: 2px;
          font-size: 12px;
          line-height: 1.4;
          color: var(--ant-color-text-secondary);
        }
        .redemption-generate .rg-stack {
          display: flex;
          flex-direction: column;
          gap: 8px;
        }
        .redemption-generate .rg-stack-tight {
          display: flex;
          flex-direction: column;
          gap: 6px;
        }
        .redemption-generate .rg-section {
          border: 1px solid var(--ant-color-border-secondary);
          border-radius: 8px;
          background: var(--ant-color-bg-container);
        }
        .redemption-generate .rg-section-head {
          padding: 8px 12px 0;
        }
        .redemption-generate .rg-section-title {
          font-size: 13px;
          font-weight: 600;
          line-height: 18px;
        }
        .redemption-generate .rg-section-body {
          padding: 8px 12px 10px;
        }
        .redemption-generate .rg-label {
          margin-bottom: 6px;
          font-size: 13px;
          line-height: 18px;
        }
        .redemption-generate .ant-form-item {
          margin-bottom: 8px;
        }
        .redemption-generate .rg-section-body > .ant-form-item:last-child {
          margin-bottom: 0;
        }
        .redemption-generate .ant-form-item .ant-form-item-label {
          padding-bottom: 2px;
        }
        .redemption-generate .ant-form-item .ant-form-item-label > label {
          font-size: 13px;
          height: auto;
        }
        .redemption-generate .ant-form-item .ant-form-item-extra {
          margin-top: 2px;
          min-height: 0;
          font-size: 12px;
        }
        .redemption-generate .ant-input,
        .redemption-generate .ant-input-number,
        .redemption-generate .ant-picker {
          width: 100%;
          border-radius: 6px;
        }
        .redemption-generate .ant-input:focus,
        .redemption-generate .ant-input-focused,
        .redemption-generate .ant-input-number-focused,
        .redemption-generate .ant-picker-focused {
          box-shadow: 0 0 0 2px var(--ant-color-fill-secondary);
        }
        .redemption-generate .rg-footer {
          position: sticky;
          bottom: 0;
          z-index: 2;
          display: flex;
          justify-content: flex-end;
          gap: 8px;
          padding: 8px 0 0;
          background: var(--ant-color-bg-container);
        }
        .redemption-generate .rg-actions {
          display: flex;
          flex-wrap: wrap;
          gap: 6px;
        }
        .redemption-generate .rg-usage {
          display: inline-flex;
          align-items: stretch;
          max-width: 100%;
          border: 1px solid var(--ant-color-border-secondary);
          border-radius: 6px;
          overflow: hidden;
        }
        .redemption-generate .rg-usage-count {
          position: relative;
          display: flex;
          align-items: center;
          gap: 2px;
          min-width: 0;
          padding-right: 8px;
        }
        .redemption-generate .rg-usage.is-count .rg-usage-count {
          background: var(--ant-color-fill-quaternary);
        }
        .redemption-generate .rg-usage.is-unlimited .rg-usage-count {
          opacity: 0.4;
        }
        .redemption-generate .rg-usage .ant-input-number {
          width: 96px;
          background: transparent;
          box-shadow: none;
        }
        .redemption-generate .rg-usage-mask {
          position: absolute;
          inset: 0;
          border: 0;
          padding: 0;
          background: transparent;
          cursor: pointer;
        }
        .redemption-generate .rg-usage .ant-input-number-focused,
        .redemption-generate .rg-usage .ant-input-number:focus-within {
          box-shadow: none;
        }
        .redemption-generate .rg-usage-unit {
          font-size: 13px;
          line-height: 32px;
          white-space: nowrap;
        }
        .redemption-generate .rg-usage-unlimit {
          border: 0;
          border-left: 1px solid var(--ant-color-border-secondary);
          background: transparent;
          padding: 0 14px;
          font: inherit;
          font-size: 13px;
          line-height: 32px;
          color: inherit;
          cursor: pointer;
        }
        .redemption-generate .rg-usage.is-unlimited .rg-usage-unlimit {
          background: var(--ant-color-fill-quaternary);
          font-weight: 600;
        }
        .redemption-generate .rg-code-list {
          border: 1px solid var(--ant-color-border-secondary);
          border-radius: 6px;
          overflow: hidden;
        }
        .redemption-generate .rg-code-row {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          padding: 2px 8px 2px 10px;
          border-bottom: 1px solid var(--ant-color-border-secondary);
        }
        .redemption-generate .rg-code-row:last-child {
          border-bottom: 0;
        }
        .redemption-model-filter > div {
          margin-bottom: 6px !important;
          padding: 6px 8px !important;
          border-radius: 6px !important;
        }
        .redemption-model-filter > div > div {
          align-items: flex-start !important;
        }
        .redemption-model-filter > div > div:not(:last-child) {
          margin-bottom: 4px !important;
        }
        .redemption-model-filter > div > div > .ant-typography {
          width: 72px !important;
          flex-shrink: 0;
          font-size: 12px !important;
          line-height: 22px !important;
          padding-top: 0 !important;
          white-space: nowrap !important;
        }
        .redemption-model-filter > div > div > div {
          gap: 4px 6px !important;
        }
        .redemption-model-filter > div > div > div > div {
          width: auto !important;
          height: auto !important;
          max-width: none !important;
          padding: 1px 8px !important;
          border-radius: 12px !important;
          font-size: 12px !important;
          line-height: 20px !important;
          gap: 4px !important;
        }
        .redemption-model-filter > div > div > div > div > div {
          width: auto !important;
          height: auto !important;
          max-width: none !important;
          flex-shrink: 0;
        }
        .redemption-model-filter > div > div > div > div > div:last-child {
          flex-shrink: 1;
          width: auto !important;
          height: auto !important;
        }
        .redemption-model-filter > div > div > div > div img,
        .redemption-model-filter > div > div > div > div svg {
          width: 14px !important;
          height: 14px !important;
          flex-shrink: 0;
        }
        .redemption-model-filter > div > div > div > div span {
          font-size: 11px !important;
        }
        .redemption-model-scroll {
          max-height: 320px;
          overflow: auto;
        }
        .redemption-model-scroll .ant-table-thead > tr > th {
          position: sticky;
          top: 0;
          z-index: 2;
          background: var(--ant-color-bg-container);
        }
        .redemption-model-table .ant-table-cell {
          padding: 3px 8px !important;
          font-size: 12px;
          line-height: 16px;
        }
        .redemption-model-table .rg-model-full,
        .rg-model-full {
          display: block;
          font-size: 12px;
          line-height: 16px;
          white-space: normal;
          overflow-wrap: anywhere;
          word-break: break-word;
        }
        .redemption-model-table .ant-table-cell:last-child {
          width: 96px;
          max-width: 96px;
        }
        .redemption-model-table .ant-table-pagination {
          margin: 8px 0 0 !important;
        }
      `}</style>
    </Card>
  );
};

export default RedemptionGenerate;
