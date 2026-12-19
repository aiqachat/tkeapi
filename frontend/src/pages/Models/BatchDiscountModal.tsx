/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Button, InputNumber, Modal, Segmented, Tag, Typography } from 'antd';
import { useTranslation } from 'react-i18next';
import { type ModelModel } from '../../types';
import { discountScheduleOn, limitedDiscountOn } from './discountSchedule';
import { formatRate } from '../../utils/timeMultipliers';

const { Text } = Typography;

type DiscountActionMode = 'keep' | 'on' | 'off';
type CacheReadActionMode = 'keep' | 'follow' | 'custom';

interface BatchDiscountModalProps {
  open: boolean;
  isLight: boolean;
  loading: boolean;
  selectedModels: ModelModel[];
  /** 判断模型是否属于「聊天模型且含缓存读取计费项」 */
  isCacheReadModel?: (model: ModelModel) => boolean;
  onCancel: () => void;
  onSubmit: (payload: Record<string, number>) => Promise<void>;
}

/** 若所选模型启用项的倍率全部一致则预填该值，否则回退 1.0 */
function resolveCommonRate(
  models: ModelModel[],
  enabledKey: 'site_discount_enabled' | 'global_discount_enabled',
  rateKey: 'site_discount' | 'global_discount' | 'cache_read_site_discount' | 'cache_read_global_discount',
): number {
  const rates = models
    .filter((m) => m[enabledKey] === 1)
    .map((m) => Number(m[rateKey] ?? 1))
    .filter((v) => Number.isFinite(v) && v > 0);
  if (rates.length === 0) return 1.0;
  const first = rates[0];
  return rates.every((v) => Math.abs(v - first) < 1e-6) ? first : 1.0;
}

function parseOptionalPositiveRate(raw: number | null): { valid: boolean; value: number } {
  if (raw == null) return { valid: true, value: 1.0 };
  const num = Number(raw);
  return { valid: Number.isFinite(num) && num > 0, value: num };
}

const BatchDiscountModal: React.FC<BatchDiscountModalProps> = ({
  open,
  isLight,
  loading,
  selectedModels,
  isCacheReadModel,
  onCancel,
  onSubmit,
}) => {
  const { t } = useTranslation();
  const [siteMode, setSiteMode] = useState<DiscountActionMode>('keep');
  const [siteRate, setSiteRate] = useState<number | null>(1.0);
  const [cacheSiteMode, setCacheSiteMode] = useState<CacheReadActionMode>('keep');
  const [cacheSiteRate, setCacheSiteRate] = useState<number | null>(1.0);
  const [globalMode, setGlobalMode] = useState<DiscountActionMode>('keep');
  const [globalRate, setGlobalRate] = useState<number | null>(1.0);
  const [cacheGlobalMode, setCacheGlobalMode] = useState<CacheReadActionMode>('keep');
  const [cacheGlobalRate, setCacheGlobalRate] = useState<number | null>(1.0);
  const selectedModelsRef = useRef(selectedModels);
  selectedModelsRef.current = selectedModels;

  const cacheReadModels = useMemo(
    () => (isCacheReadModel ? selectedModels.filter((m) => isCacheReadModel(m)) : []),
    [selectedModels, isCacheReadModel],
  );
  const cacheReadChatCount = cacheReadModels.length;

  // 仅在弹窗打开瞬间初始化状态，避免父组件重渲染（如提交中/背景刷新）覆盖用户输入
  useEffect(() => {
    if (!open) return;
    const current = selectedModelsRef.current;
    const initSite = resolveCommonRate(current, 'site_discount_enabled', 'site_discount');
    const initGlobal = resolveCommonRate(current, 'global_discount_enabled', 'global_discount');
    setSiteMode('keep');
    setGlobalMode('keep');
    setSiteRate(initSite);
    setGlobalRate(initGlobal);
    setCacheSiteMode('keep');
    setCacheSiteRate(initSite);
    setCacheGlobalMode('keep');
    setCacheGlobalRate(initGlobal);
  }, [open]);

  const siteParsed = parseOptionalPositiveRate(siteRate);
  const globalParsed = parseOptionalPositiveRate(globalRate);
  const cacheSiteParsed = parseOptionalPositiveRate(cacheSiteRate);
  const cacheGlobalParsed = parseOptionalPositiveRate(cacheGlobalRate);
  const hasCacheReadTargets = cacheReadChatCount > 0;
  const applyCacheSiteCustom = hasCacheReadTargets && siteMode === 'on' && cacheSiteMode === 'custom';
  const applyCacheGlobalCustom = hasCacheReadTargets && globalMode === 'on' && cacheGlobalMode === 'custom';

  const siteInvalid = siteMode === 'on' && !siteParsed.valid;
  const globalInvalid = globalMode === 'on' && !globalParsed.valid;
  const cacheSiteInvalid = applyCacheSiteCustom && !cacheSiteParsed.valid;
  const cacheGlobalInvalid = applyCacheGlobalCustom && !cacheGlobalParsed.valid;
  const bothOnBelowFloor = siteMode === 'on' && globalMode === 'on' && siteParsed.valid && globalParsed.valid && globalParsed.value < siteParsed.value;
  const effectiveBatchCacheFloor = siteMode === 'on'
    ? (applyCacheSiteCustom ? cacheSiteParsed.value : (cacheSiteMode === 'follow' ? siteParsed.value : null))
    : null;
  const cacheBothOnBelowFloor = applyCacheGlobalCustom
    && cacheGlobalParsed.valid
    && effectiveBatchCacheFloor !== null
    && (applyCacheSiteCustom ? cacheSiteParsed.valid : siteParsed.valid)
    && cacheGlobalParsed.value < effectiveBatchCacheFloor - 1e-9;
  const nothingChanged = siteMode === 'keep' && globalMode === 'keep';

  // 预判与各模型现有配置冲突的数量，提示运营避免部分模型被后端限价规则拦截
  const conflictHints = useMemo(() => {
    let advancedScheduleConflict = 0;
    let existingGlobalBelowNewSite = 0;
    let newGlobalBelowExistingSite = 0;
    let cacheOrderConflict = 0;

    for (const m of selectedModels) {
      if (globalMode === 'off' && (limitedDiscountOn(m.discount_schedule) || discountScheduleOn(m.discount_schedule))) {
        advancedScheduleConflict += 1;
      }
      if (siteMode === 'on' && globalMode === 'keep' && siteParsed.valid) {
        const curGlobal = Number(m.global_discount ?? 1);
        if (m.global_discount_enabled === 1 && Number.isFinite(curGlobal) && curGlobal < siteParsed.value) {
          existingGlobalBelowNewSite += 1;
        }
      }
      if (globalMode === 'on' && siteMode === 'keep' && globalParsed.valid) {
        const curSite = Number(m.site_discount ?? 1);
        if (m.site_discount_enabled === 1 && Number.isFinite(curSite) && globalParsed.value < curSite) {
          newGlobalBelowExistingSite += 1;
        }
      }
      if (isCacheReadModel?.(m)) {
        const nextSiteOn = siteMode === 'on' ? true : siteMode === 'off' ? false : m.site_discount_enabled === 1;
        const nextGlobalOn = globalMode === 'on' ? true : globalMode === 'off' ? false : m.global_discount_enabled === 1;
        const nextCacheSiteOn = siteMode === 'on'
          ? (cacheSiteMode === 'custom' ? true : cacheSiteMode === 'follow' ? false : m.cache_read_site_discount_enabled === 1)
          : m.cache_read_site_discount_enabled === 1;
        const nextCacheGlobalOn = globalMode === 'on'
          ? (cacheGlobalMode === 'custom' ? true : cacheGlobalMode === 'follow' ? false : m.cache_read_global_discount_enabled === 1)
          : m.cache_read_global_discount_enabled === 1;
        if (nextSiteOn && nextGlobalOn && nextCacheGlobalOn) {
          const nextRegSite = siteMode === 'on' && siteParsed.valid ? siteParsed.value : (Number(m.site_discount) > 0 ? Number(m.site_discount) : 1.0);
          const effCacheSite = nextCacheSiteOn
            ? (applyCacheSiteCustom && cacheSiteParsed.valid
              ? cacheSiteParsed.value
              : (Number(m.cache_read_site_discount) > 0 ? Number(m.cache_read_site_discount) : nextRegSite))
            : nextRegSite;
          const nextCacheGlobal = applyCacheGlobalCustom && cacheGlobalParsed.valid
            ? cacheGlobalParsed.value
            : (Number(m.cache_read_global_discount) > 0 ? Number(m.cache_read_global_discount) : 1.0);
          if (nextCacheGlobal < effCacheSite - 1e-9) {
            cacheOrderConflict += 1;
          }
        }
      }
    }
    return {
      advancedScheduleConflict,
      existingGlobalBelowNewSite,
      newGlobalBelowExistingSite,
      cacheOrderConflict,
    };
  }, [
    selectedModels,
    isCacheReadModel,
    siteMode,
    globalMode,
    cacheSiteMode,
    cacheGlobalMode,
    siteParsed.valid,
    siteParsed.value,
    globalParsed.valid,
    globalParsed.value,
    applyCacheSiteCustom,
    cacheSiteParsed.valid,
    cacheSiteParsed.value,
    applyCacheGlobalCustom,
    cacheGlobalParsed.valid,
    cacheGlobalParsed.value,
  ]);

  const modeOptions = useMemo(() => ([
    { label: t('models.batch_discount_keep', '不修改'), value: 'keep' as const },
    { label: t('redemptions.switch_on', '开启'), value: 'on' as const },
    { label: t('redemptions.switch_off', '关闭'), value: 'off' as const },
  ]), [t]);

  const cacheSiteOptions = useMemo(() => ([
    { label: t('models.batch_discount_keep', '不修改'), value: 'keep' as const },
    { label: t('models.batch_cache_read_follow_site', '跟随限价'), value: 'follow' as const },
    { label: t('models.cache_read_custom_tag', '单独设置'), value: 'custom' as const },
  ]), [t]);

  const cacheGlobalOptions = useMemo(() => ([
    { label: t('models.batch_discount_keep', '不修改'), value: 'keep' as const },
    { label: t('models.batch_cache_read_follow_global', '跟随全站'), value: 'follow' as const },
    { label: t('models.cache_read_custom_tag', '单独设置'), value: 'custom' as const },
  ]), [t]);

  const handleConfirm = async () => {
    if (nothingChanged || siteInvalid || globalInvalid || cacheSiteInvalid || cacheGlobalInvalid || bothOnBelowFloor || cacheBothOnBelowFloor) return;

    // 高于原价（倍率 > 1）防误填二次确认，与单模型编辑页保持一致
    const overItems: string[] = [];
    if (siteMode === 'on' && siteParsed.value > 1 + 1e-9) {
      overItems.push(`${t('models.over_one_site_discount', 'API折扣限价倍率')}: ${formatRate(siteParsed.value)}`);
    }
    if (applyCacheSiteCustom && cacheSiteParsed.value > 1 + 1e-9) {
      overItems.push(`${t('models.over_one_cache_read_site_discount', '缓存读取API折扣限价倍率')}: ${formatRate(cacheSiteParsed.value)}`);
    }
    if (globalMode === 'on' && globalParsed.value > 1 + 1e-9) {
      overItems.push(`${t('models.over_one_global_discount', '全站折扣倍率')}: ${formatRate(globalParsed.value)}`);
    }
    if (applyCacheGlobalCustom && cacheGlobalParsed.value > 1 + 1e-9) {
      overItems.push(`${t('models.over_one_cache_read_global_discount', '缓存读取全站折扣倍率')}: ${formatRate(cacheGlobalParsed.value)}`);
    }
    if (overItems.length > 0) {
      const confirmed = await new Promise<boolean>((resolve) => {
        Modal.confirm({
          title: t('models.confirm_over_one_title', '确认高于原价的倍率'),
          content: (
            <div>
              <div style={{ marginBottom: 6 }}>
                {t('models.confirm_over_one_desc', '以下倍率大于 1，将按高于计费规则原价向用户收费，请确认不是误填（如 0.1 填成 10）：')}
              </div>
              {overItems.map((item) => (
                <div key={item}>· {item}</div>
              ))}
            </div>
          ),
          okText: t('models.btn_confirm_save', '确认保存'),
          cancelText: t('models.btn_back_edit', '返回修改'),
          okButtonProps: { danger: true },
          onOk: () => resolve(true),
          onCancel: () => resolve(false),
        });
      });
      if (!confirmed) return;
    }

    const payload: Record<string, number> = {};
    if (siteMode === 'on') {
      payload.site_discount_enabled = 1;
      payload.site_discount = siteParsed.value;
      if (hasCacheReadTargets && cacheSiteMode === 'follow') {
        payload.cache_read_site_discount_enabled = 0;
        payload.cache_read_site_discount = siteParsed.value;
      } else if (applyCacheSiteCustom) {
        payload.cache_read_site_discount_enabled = 1;
        payload.cache_read_site_discount = cacheSiteParsed.value;
      }
    } else if (siteMode === 'off') {
      payload.site_discount_enabled = 0;
    }
    if (globalMode === 'on') {
      payload.global_discount_enabled = 1;
      payload.global_discount = globalParsed.value;
      if (hasCacheReadTargets && cacheGlobalMode === 'follow') {
        payload.cache_read_global_discount_enabled = 0;
        payload.cache_read_global_discount = globalParsed.value;
      } else if (applyCacheGlobalCustom) {
        payload.cache_read_global_discount_enabled = 1;
        payload.cache_read_global_discount = cacheGlobalParsed.value;
      }
    } else if (globalMode === 'off') {
      payload.global_discount_enabled = 0;
    }

    await onSubmit(payload);
  };

  const canSyncSiteToGlobal = siteMode === 'on' && siteParsed.valid && (globalMode !== 'on' || globalParsed.value !== siteParsed.value);

  return (
    <Modal
      title={
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span>{t('models.batch_discount_modal_title', '批量配置限价折扣')}</span>
          <Tag color="blue" variant="filled" style={{ margin: 0, fontWeight: 500 }}>
            {t('models.batch_discount_selected_tag', {
              count: selectedModels.length,
              defaultValue: `已选 ${selectedModels.length} 个模型`,
            })}
          </Tag>
        </div>
      }
      open={open}
      onCancel={onCancel}
      onOk={handleConfirm}
      confirmLoading={loading}
      okText={t('models.batch_discount_apply', '确认应用')}
      cancelText={t('common.cancel', '取消')}
      okButtonProps={{
        disabled: nothingChanged || siteInvalid || globalInvalid || cacheSiteInvalid || cacheGlobalInvalid || bothOnBelowFloor || cacheBothOnBelowFloor || selectedModels.length === 0,
      }}
      destroyOnHidden
      centered
      width={560}
    >
      <div style={{ paddingTop: 6 }}>
        <Text type="secondary" style={{ fontSize: 12, display: 'block', marginBottom: 12 }}>
          {t('models.batch_discount_hint', '仅更新已选择「开启」或「关闭」的配置项，选择「不修改」将保留每个模型原有的限价与折扣设置。')}
        </Text>

        <div style={{
          borderRadius: 8,
          border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)',
          background: isLight ? '#fff' : 'rgba(255,255,255,0.02)',
          overflow: 'hidden',
        }}>
          {/* 1. API 折扣限价 */}
          <div style={{
            padding: '12px 14px',
            borderBottom: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.06)',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
              <div style={{ flex: 1, minWidth: 160 }}>
                <div style={{ fontSize: 13.5, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>
                  {t('models.api_site_discount_title', 'API折扣限价')}
                </div>
                <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                  {t('models.api_site_discount_desc', '常规调用最低保底倍率')}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                {siteMode === 'on' && (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>
                      {t('forward_rules.res_col_mul', '倍率')}
                    </span>
                    <InputNumber
                      style={{ width: 96 }}
                      precision={3}
                      step={0.1}
                      min={0}
                      placeholder="1.000"
                      value={siteRate}
                      onChange={(val) => setSiteRate(val)}
                    />
                  </div>
                )}
                <Segmented
                  size="small"
                  options={modeOptions}
                  value={siteMode}
                  onChange={(val) => setSiteMode(val as DiscountActionMode)}
                />
              </div>
            </div>

            {siteInvalid && (
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 6 }}>
                {t('models.err_api_floor_positive_short', 'API折扣限价倍率必须大于 0（免费请在下方高级设置中配置）')}
              </div>
            )}
            {hasCacheReadTargets && siteMode === 'on' && (
              <div style={{
                marginTop: 8,
                paddingTop: 8,
                borderTop: isLight ? '1px dashed #ececee' : '1px dashed rgba(255,255,255,0.08)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                flexWrap: 'wrap',
              }}>
                <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>
                  {t('models.batch_cache_read_site_label', {
                    count: cacheReadChatCount,
                    defaultValue: `缓存读取 API 限价（${cacheReadChatCount} 个聊天模型）`,
                  })}
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  {cacheSiteMode === 'custom' && (
                    <InputNumber
                      size="small"
                      style={{ width: 88 }}
                      precision={3}
                      step={0.1}
                      min={0}
                      placeholder={siteParsed.value.toFixed(3)}
                      value={cacheSiteRate}
                      onChange={(val) => setCacheSiteRate(val)}
                    />
                  )}
                  <Segmented
                    size="small"
                    options={cacheSiteOptions}
                    value={cacheSiteMode}
                    onChange={(val) => {
                      const next = val as CacheReadActionMode;
                      setCacheSiteMode(next);
                      if (next === 'custom' && siteParsed.valid) {
                        setCacheSiteRate(siteParsed.value);
                      }
                    }}
                  />
                </div>
              </div>
            )}
            {cacheSiteInvalid && (
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 4 }}>
                {t('models.err_cache_read_api_floor_positive', '缓存读取 API 折扣限价倍率必须大于 0')}
              </div>
            )}
            {canSyncSiteToGlobal && (
              <div style={{ marginTop: 6 }}>
                <Button
                  type="link"
                  size="small"
                  style={{ padding: 0, height: 'auto', fontSize: 12 }}
                  onClick={() => {
                    setGlobalMode('on');
                    setGlobalRate(siteParsed.value);
                  }}
                >
                  {t('models.batch_sync_global_btn', {
                    val: formatRate(siteParsed.value),
                    defaultValue: `👉 同步将「全站折扣」设为 ${formatRate(siteParsed.value)}`,
                  })}
                </Button>
              </div>
            )}
            {conflictHints.existingGlobalBelowNewSite > 0 && (
              <div style={{ fontSize: 11.5, color: '#fa8c16', marginTop: 6 }}>
                {t('models.batch_warn_global_below_new_site', {
                  count: conflictHints.existingGlobalBelowNewSite,
                  rate: formatRate(siteParsed.value),
                  defaultValue: `提示：其中 ${conflictHints.existingGlobalBelowNewSite} 个模型当前全站折扣低于 ${formatRate(siteParsed.value)}，单独保存时将被跳过，建议同步调整全站折扣`,
                })}
              </div>
            )}
          </div>

          {/* 2. 全站限价折扣 */}
          <div style={{ padding: '12px 14px' }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, flexWrap: 'wrap' }}>
              <div style={{ flex: 1, minWidth: 160 }}>
                <div style={{ fontSize: 13.5, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>
                  {t('models.global_discount_title', '全站折扣')}
                </div>
                <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                  {t('models.global_discount_desc', '全站统一折扣，受 API 限价保底')}
                </div>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                {globalMode === 'on' && (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                    <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>
                      {t('forward_rules.res_col_mul', '倍率')}
                    </span>
                    <InputNumber
                      style={{ width: 96 }}
                      precision={3}
                      step={0.1}
                      min={0}
                      placeholder="1.000"
                      value={globalRate}
                      onChange={(val) => setGlobalRate(val)}
                    />
                  </div>
                )}
                <Segmented
                  size="small"
                  options={modeOptions}
                  value={globalMode}
                  onChange={(val) => setGlobalMode(val as DiscountActionMode)}
                />
              </div>
            </div>

            {globalInvalid && (
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 6 }}>
                {t('models.err_global_positive_short', '全站折扣倍率必须大于 0（免费请在下方高级设置中配置）')}
              </div>
            )}
            {hasCacheReadTargets && globalMode === 'on' && (
              <div style={{
                marginTop: 8,
                paddingTop: 8,
                borderTop: isLight ? '1px dashed #ececee' : '1px dashed rgba(255,255,255,0.08)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                flexWrap: 'wrap',
              }}>
                <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>
                  {t('models.batch_cache_read_global_label', {
                    count: cacheReadChatCount,
                    defaultValue: `缓存读取全站折扣（${cacheReadChatCount} 个聊天模型）`,
                  })}
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  {cacheGlobalMode === 'custom' && (
                    <InputNumber
                      size="small"
                      style={{ width: 88 }}
                      precision={3}
                      step={0.1}
                      min={0}
                      placeholder={globalParsed.value.toFixed(3)}
                      value={cacheGlobalRate}
                      onChange={(val) => setCacheGlobalRate(val)}
                    />
                  )}
                  <Segmented
                    size="small"
                    options={cacheGlobalOptions}
                    value={cacheGlobalMode}
                    onChange={(val) => {
                      const next = val as CacheReadActionMode;
                      setCacheGlobalMode(next);
                      if (next === 'custom' && globalParsed.valid) {
                        setCacheGlobalRate(globalParsed.value);
                      }
                    }}
                  />
                </div>
              </div>
            )}
            {cacheGlobalInvalid && (
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 4 }}>
                {t('models.err_cache_read_global_positive', '缓存读取全站折扣倍率必须大于 0')}
              </div>
            )}
            {cacheBothOnBelowFloor && effectiveBatchCacheFloor !== null && (
              <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 4 }}>
                {t('models.err_cache_read_global_below_floor', {
                  global: formatRate(cacheGlobalParsed.value),
                  floor: formatRate(effectiveBatchCacheFloor),
                  defaultValue: `缓存读取全站折扣 ${formatRate(cacheGlobalParsed.value)} 低于生效缓存读取限价 ${formatRate(effectiveBatchCacheFloor)}`,
                })}
              </div>
            )}
            {bothOnBelowFloor && (
              <div style={{ marginTop: 6 }}>
                <div style={{ fontSize: 11.5, color: '#ff4d4f', marginBottom: 2 }}>
                  {t('models.err_global_below_floor_inline', {
                    global: formatRate(globalParsed.value),
                    floor: formatRate(siteParsed.value),
                    defaultValue: `全站折扣 ${formatRate(globalParsed.value)} 低于API折扣限价 ${formatRate(siteParsed.value)}，设置后将被限价覆盖`,
                  })}
                </div>
                <Button
                  type="link"
                  size="small"
                  style={{ padding: 0, height: 'auto', fontSize: 12 }}
                  onClick={() => setSiteRate(globalParsed.value)}
                >
                  {t('models.sync_site_discount_btn', {
                    val: formatRate(globalParsed.value),
                    defaultValue: `👉 点击将「API折扣限价」同步设为 ${formatRate(globalParsed.value)}`,
                  })}
                </Button>
              </div>
            )}
            {conflictHints.newGlobalBelowExistingSite > 0 && (
              <div style={{ marginTop: 6 }}>
                <div style={{ fontSize: 11.5, color: '#fa8c16', marginBottom: 2 }}>
                  {t('models.batch_warn_new_global_below_site', {
                    count: conflictHints.newGlobalBelowExistingSite,
                    rate: formatRate(globalParsed.value),
                    defaultValue: `提示：其中 ${conflictHints.newGlobalBelowExistingSite} 个模型当前 API 限价高于 ${formatRate(globalParsed.value)}，单独保存时将被跳过`,
                  })}
                </div>
                <Button
                  type="link"
                  size="small"
                  style={{ padding: 0, height: 'auto', fontSize: 12 }}
                  onClick={() => {
                    setSiteMode('on');
                    setSiteRate(globalParsed.value);
                  }}
                >
                  {t('models.sync_site_discount_btn', {
                    val: formatRate(globalParsed.value),
                    defaultValue: `👉 点击将「API折扣限价」同步设为 ${formatRate(globalParsed.value)}`,
                  })}
                </Button>
              </div>
            )}
            {conflictHints.cacheOrderConflict > 0 && (
              <div style={{ fontSize: 11.5, color: '#fa8c16', marginTop: 6 }}>
                {t('models.batch_warn_cache_read_order_conflict', {
                  count: conflictHints.cacheOrderConflict,
                  defaultValue: `提示：其中 ${conflictHints.cacheOrderConflict} 个聊天模型的缓存读取全站折扣将低于缓存读取 API 限价，建议勾选上方同步设置缓存读取倍率`,
                })}
              </div>
            )}
            {conflictHints.advancedScheduleConflict > 0 && (
              <div style={{ fontSize: 11.5, color: '#fa8c16', marginTop: 6 }}>
                {t('models.batch_warn_schedule_conflict', {
                  count: conflictHints.advancedScheduleConflict,
                  defaultValue: `提示：其中 ${conflictHints.advancedScheduleConflict} 个模型已启用限时或分时段折扣，关闭全站折扣时将被跳过`,
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </Modal>
  );
};

export default BatchDiscountModal;
