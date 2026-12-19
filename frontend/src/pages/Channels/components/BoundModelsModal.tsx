/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Button, Empty, Input, Modal, Segmented, Tag, Tooltip, Typography, message } from 'antd';
import {
  ApartmentOutlined,
  CloudServerOutlined,
  LockOutlined,
  SearchOutlined,
  SwapOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import type { Channel } from '../../../types';
import { copyToClipboard } from '../../../utils/clipboard';
import {
  channelBoundModels,
  cleanHaDisabledSubs,
  cleanHaModelMapping,
  cleanResModelMapping,
  computeEffectiveUpstreamSchedule,
  getGroupDisabledDisplay,
  isFilled,
  isTkeapiManagedResource,
  normalizeResKey,
  parseChannelConfig,
  type ResModelMapping,
} from '../utils/channelHelpers';

const { Text } = Typography;

export interface BoundModelInfo {
  modelId: string;
  mid: string;
  modelIdAlias: string;
  isActive: boolean;
  listed: boolean;
}

interface BoundModelsTriggerProps {
  record: Channel;
  compact?: boolean;
  isLight: boolean;
  modelByKey: Map<string, BoundModelInfo>;
  onOpen: (record: Channel) => void;
}

interface BoundModelsModalProps {
  record: Channel | null;
  open: boolean;
  isLight: boolean;
  presetMap: Map<number, any>;
  modelByKey: Map<string, BoundModelInfo>;
  onClose: () => void;
}

interface ResEntry {
  key: string;
  base: string;
  scene: string | null;
  alias: string;
}

interface HaSubMappingRow {
  subId: number;
  subName: string;
  yid: string;
  priority: number;
  weight: number;
  rate: number;
  globalDisabled: boolean;
  groupDisabled: boolean;
  groupDisableReason?: string;
  modelDisabled: boolean;
  subAlias: string;
  effectiveSource: 'sub' | 'model' | 'passthrough';
  effectiveAlias: string;
  resEntries: ResEntry[];
}

interface BoundModelDetail {
  rawKey: string;
  index: number;
  info: BoundModelInfo;
  isHa: boolean;
  // 普通单渠道
  channelAlias: string;
  channelAliasRegexPattern: string;
  modelAlias: string;
  singleResEntries: ResEntry[];
  // 高可用多上游
  haSubRows: HaSubMappingRow[];
  haMappedSubCount: number;
  haModelDisabledCount: number;
  hasAnyMapping: boolean;
}

const MONO_FONT = 'ui-monospace, SFMono-Regular, Menlo, monospace';
const RES_BASE_ORDER = ['480p', '540p', '720p', '1080p', '1k', '2k', '4k'];
const RES_SCENE_ORDER = ['text', 'image', 'video'];

function parseModelMapping(raw: Channel['model_mapping']): Record<string, string> {
  if (!raw) return {};
  if (typeof raw === 'string') {
    try {
      const parsed = JSON.parse(raw);
      return parsed && typeof parsed === 'object' ? parsed : {};
    } catch {
      return {};
    }
  }
  return typeof raw === 'object' ? raw : {};
}

/** 构造查找键序列，优先级与后端 router::resolve_model 一致：mid -> modelId -> rawKey */
function buildLookupKeys(rawKey: string, info: BoundModelInfo): string[] {
  const out: string[] = [];
  for (const candidate of [info.mid, info.modelId, rawKey]) {
    const k = String(candidate || '').trim();
    if (k && !out.includes(k)) out.push(k);
  }
  return out;
}

function formatResEntries(scopeMap?: Record<string, string> | null): ResEntry[] {
  if (!scopeMap) return [];
  const entries: ResEntry[] = [];
  for (const [rawK, rawV] of Object.entries(scopeMap)) {
    if (!isFilled(rawV)) continue;
    const norm = normalizeResKey(rawK);
    if (!norm) continue;
    const [base, scene] = norm.split(':');
    entries.push({
      key: norm,
      base,
      scene: scene || null,
      alias: String(rawV).trim(),
    });
  }
  entries.sort((a, b) => {
    const ia = RES_BASE_ORDER.indexOf(a.base);
    const ib = RES_BASE_ORDER.indexOf(b.base);
    if (ia !== ib) {
      if (ia !== -1 && ib !== -1) return ia - ib;
      if (ia !== -1) return -1;
      if (ib !== -1) return 1;
      return a.base.localeCompare(b.base, undefined, { numeric: true });
    }
    const sa = a.scene ? RES_SCENE_ORDER.indexOf(a.scene) + 1 : 0;
    const sb = b.scene ? RES_SCENE_ORDER.indexOf(b.scene) + 1 : 0;
    if (sa !== sb) return sa - sb;
    return a.key.localeCompare(b.key);
  });
  return entries;
}

function lookupSingleChannelAlias(
  lookupKeys: string[],
  modelId: string,
  mapping: Record<string, string>,
): { alias: string; regexPattern: string } {
  for (const k of lookupKeys) {
    const v = mapping[k];
    if (isFilled(v)) return { alias: String(v).trim(), regexPattern: '' };
  }
  // 兼容后端 Channel::resolve_model 中以 `/` 开头的正则映射规则
  for (const [pattern, target] of Object.entries(mapping)) {
    if (!pattern.startsWith('/') || !isFilled(target)) continue;
    const stripped = pattern.replace(/^\/+|\/+$/g, '');
    if (!stripped) continue;
    try {
      const re = new RegExp(stripped);
      if (re.test(modelId)) {
        return { alias: String(target).trim(), regexPattern: pattern };
      }
    } catch {
      // 忽略无效正则
    }
  }
  return { alias: '', regexPattern: '' };
}

function lookupHaSubAlias(
  lookupKeys: string[],
  subIdStr: string,
  haMapping: Record<string, Record<string, string>>,
): string {
  for (const k of lookupKeys) {
    const v = haMapping[k]?.[subIdStr];
    if (isFilled(v)) return String(v).trim();
  }
  return '';
}

function lookupResScope(
  lookupKeys: string[],
  scope: string,
  resMapping: ResModelMapping,
): Record<string, string> | undefined {
  for (const k of lookupKeys) {
    const map = resMapping[k]?.[scope];
    if (map && Object.keys(map).length > 0) return map;
  }
  return undefined;
}

/** 列表/卡片触发器轻量判断：该渠道是否存在任意别名映射、分辨率映射或按模型禁用子渠 */
function channelHasAnyMapping(
  record: Channel,
  savedKeys: string[],
  modelByKey: Map<string, BoundModelInfo>,
): boolean {
  if (savedKeys.length === 0) return false;
  const isHa = record.provider_type === 'high_availability_group';
  const parsedCfg = parseChannelConfig(record);
  const subIds: number[] = isHa && Array.isArray(parsedCfg.sub_channels)
    ? Array.from(new Set(parsedCfg.sub_channels.map(Number).filter((n: number) => Number.isFinite(n) && n > 0)))
    : [];
  const parsedModelMapping = isHa ? {} : parseModelMapping(record.model_mapping);
  const haMapping = isHa ? cleanHaModelMapping(parsedCfg?.ha_model_mapping, subIds) : {};
  const haDisabledSubs = isHa ? cleanHaDisabledSubs(parsedCfg?.ha_model_disabled_subs, subIds) : {};
  const resMapping = cleanResModelMapping(parsedCfg?.res_model_mapping, isHa ? subIds : [], isHa);

  for (const rawKey of savedKeys) {
    const info: BoundModelInfo = modelByKey.get(rawKey) || {
      modelId: rawKey,
      mid: rawKey,
      modelIdAlias: '',
      isActive: false,
      listed: false,
    };
    if (info.modelIdAlias && info.modelIdAlias !== info.modelId) return true;
    const lookupKeys = buildLookupKeys(rawKey, info);
    if (!isHa) {
      if (lookupSingleChannelAlias(lookupKeys, info.modelId, parsedModelMapping).alias) return true;
      if (lookupResScope(lookupKeys, 'default', resMapping)) return true;
    } else {
      for (const k of lookupKeys) {
        if ((haDisabledSubs[k]?.length || 0) > 0) return true;
      }
      for (const sid of subIds) {
        const sidStr = String(sid);
        if (lookupHaSubAlias(lookupKeys, sidStr, haMapping)) return true;
        if (lookupResScope(lookupKeys, sidStr, resMapping)) return true;
      }
    }
  }
  return false;
}

export const BoundModelsTrigger: React.FC<BoundModelsTriggerProps> = ({
  record,
  compact = false,
  isLight,
  modelByKey,
  onOpen,
}) => {
  const { t } = useTranslation();
  const savedKeys = useMemo(() => channelBoundModels(record), [record]);
  const count = savedKeys.length;
  const hasMapped = useMemo(
    () => channelHasAnyMapping(record, savedKeys, modelByKey),
    [record, savedKeys, modelByKey],
  );

  if (count === 0) {
    if (compact) return null;
    return <Text type="secondary" style={{ fontSize: 12 }}>{t('channels.unbound_label', '未绑定')}</Text>;
  }

  const tagStyle: React.CSSProperties = compact
    ? { margin: 0, padding: '0 5px', fontSize: 10, lineHeight: '18px', borderRadius: 4, cursor: 'pointer' }
    : { margin: 0, padding: '0 6px', fontSize: 11, height: 20, lineHeight: '18px', borderRadius: 4, cursor: 'pointer' };

  return (
    <Tag
      onClick={(e) => {
        e.stopPropagation();
        onOpen(record);
      }}
      style={{
        ...tagStyle,
        background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)',
        color: isLight ? '#18181b' : '#f4f4f5',
        border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)',
        fontWeight: 500,
        display: 'inline-flex',
        alignItems: 'center',
        gap: 3,
      }}
    >
      <span>
        {compact
          ? t('channels.models_count_compact', '{{count}} 模型', { count })
          : t('channels.models_count_full', '{{count}} 个模型', { count })}
      </span>
      {hasMapped && (
        <SwapOutlined
          style={{
            fontSize: 10,
            color: isLight ? '#1677ff' : '#69b1ff',
          }}
        />
      )}
    </Tag>
  );
};

export const BoundModelsModal: React.FC<BoundModelsModalProps> = ({
  record,
  open,
  isLight,
  presetMap,
  modelByKey,
  onClose,
}) => {
  const { t } = useTranslation();
  const [searchQuery, setSearchQuery] = useState('');
  const [mapFilter, setMapFilter] = useState<'all' | 'mapped' | 'unmapped'>('all');

  useEffect(() => {
    if (!open) {
      setSearchQuery('');
      setMapFilter('all');
    }
  }, [open, record?.id]);

  const managed = record ? isTkeapiManagedResource(record) : false;
  const isHa = record?.provider_type === 'high_availability_group';
  const listKeys = useMemo(() => (record ? channelBoundModels(record) : []), [record]);

  const { details, subCount, mappedModelCount, hasAnyHaDetail } = useMemo(() => {
    if (!record || !open) {
      return { details: [] as BoundModelDetail[], subCount: 0, mappedModelCount: 0, hasAnyHaDetail: false };
    }
    const parsedCfg = parseChannelConfig(record);
    const subIds: number[] = isHa && Array.isArray(parsedCfg.sub_channels)
      ? Array.from(new Set(parsedCfg.sub_channels.map(Number).filter((n: number) => Number.isFinite(n) && n > 0)))
      : [];
    const parsedModelMapping = isHa ? {} : parseModelMapping(record.model_mapping);
    const haMapping = isHa ? cleanHaModelMapping(parsedCfg?.ha_model_mapping, subIds) : {};
    const haDisabledSubs = isHa ? cleanHaDisabledSubs(parsedCfg?.ha_model_disabled_subs, subIds) : {};
    const resMapping = cleanResModelMapping(parsedCfg?.res_model_mapping, isHa ? subIds : [], isHa);

    let mappedCount = 0;
    let anyHaDetail = false;

    const rows: BoundModelDetail[] = listKeys.map((rawKey, idx) => {
      const hit = modelByKey.get(rawKey);
      const info: BoundModelInfo = hit || {
        modelId: rawKey,
        mid: rawKey,
        modelIdAlias: '',
        isActive: false,
        listed: false,
      };
      const lookupKeys = buildLookupKeys(rawKey, info);
      const modelAlias = info.modelIdAlias && info.modelIdAlias !== info.modelId ? info.modelIdAlias : '';

      if (!isHa) {
        const { alias: channelAlias, regexPattern: channelAliasRegexPattern } = lookupSingleChannelAlias(
          lookupKeys,
          info.modelId,
          parsedModelMapping,
        );
        const singleResEntries = formatResEntries(lookupResScope(lookupKeys, 'default', resMapping));
        const hasAnyMapping = Boolean(channelAlias || modelAlias || singleResEntries.length > 0);
        if (hasAnyMapping) mappedCount += 1;
        return {
          rawKey,
          index: idx + 1,
          info,
          isHa: false,
          channelAlias,
          channelAliasRegexPattern,
          modelAlias,
          singleResEntries,
          haSubRows: [],
          haMappedSubCount: 0,
          haModelDisabledCount: 0,
          hasAnyMapping,
        };
      }

      // 高可用多上游：合并 mid / modelId / rawKey 的禁用子渠集合（与后端 extract_ha_model_disabled_subs 一致）
      const disabledSubSet = new Set<number>();
      for (const k of lookupKeys) {
        for (const sid of haDisabledSubs[k] || []) disabledSubSet.add(sid);
      }

      let haMappedSubCount = 0;
      const haSubRows: HaSubMappingRow[] = subIds.map((subId) => {
        const subIdStr = String(subId);
        const preset = presetMap.get(subId);
        const eff = preset ? computeEffectiveUpstreamSchedule(preset, parsedCfg) : null;
        const rawOv = parsedCfg?.upstream_overrides?.[subIdStr];
        const globalDisabled = Boolean(preset && (preset.status ?? 1) !== 1);
        const groupDisabled = eff ? !eff.isGroupEnabled : rawOv?.status === 0;
        const groupDisableReason = groupDisabled ? (eff ? eff.disableReason : rawOv?.disable_reason) : undefined;
        const modelDisabled = disabledSubSet.has(subId);
        const subAlias = lookupHaSubAlias(lookupKeys, subIdStr, haMapping);
        const resEntries = formatResEntries(lookupResScope(lookupKeys, subIdStr, resMapping));
        if (subAlias || resEntries.length > 0) haMappedSubCount += 1;

        const effectiveSource: 'sub' | 'model' | 'passthrough' = subAlias
          ? 'sub'
          : (modelAlias ? 'model' : 'passthrough');
        const effectiveAlias = subAlias || modelAlias || info.modelId;

        return {
          subId,
          subName: preset ? preset.name : t('channels.unknown_channel_id', '未知渠道 (ID: {{id}})', { id: subId }),
          yid: preset?.yid ? String(preset.yid) : '',
          priority: eff ? eff.priority : 0,
          weight: eff ? eff.weight : 1,
          rate: eff ? eff.rate : 1,
          globalDisabled,
          groupDisabled,
          groupDisableReason,
          modelDisabled,
          subAlias,
          effectiveSource,
          effectiveAlias,
          resEntries,
        };
      });

      const haModelDisabledCount = disabledSubSet.size;
      const hasAnyMapping = Boolean(
        haMappedSubCount > 0 || modelAlias || haModelDisabledCount > 0,
      );
      if (hasAnyMapping) {
        mappedCount += 1;
        anyHaDetail = true;
      }

      return {
        rawKey,
        index: idx + 1,
        info,
        isHa: true,
        channelAlias: '',
        channelAliasRegexPattern: '',
        modelAlias,
        singleResEntries: [],
        haSubRows,
        haMappedSubCount,
        haModelDisabledCount,
        hasAnyMapping,
      };
    });

    return {
      details: rows,
      subCount: subIds.length,
      mappedModelCount: mappedCount,
      hasAnyHaDetail: anyHaDetail,
    };
  }, [record, open, isHa, listKeys, modelByKey, presetMap, t]);

  const filteredDetails = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return details.filter((d) => {
      if (mapFilter === 'mapped' && !d.hasAnyMapping) return false;
      if (mapFilter === 'unmapped' && d.hasAnyMapping) return false;
      if (!q) return true;
      if (
        d.info.modelId.toLowerCase().includes(q)
        || d.info.mid.toLowerCase().includes(q)
        || d.rawKey.toLowerCase().includes(q)
        || d.modelAlias.toLowerCase().includes(q)
        || d.channelAlias.toLowerCase().includes(q)
      ) {
        return true;
      }
      if (d.singleResEntries.some((e) => e.key.toLowerCase().includes(q) || e.alias.toLowerCase().includes(q))) {
        return true;
      }
      return d.haSubRows.some((sub) =>
        sub.subName.toLowerCase().includes(q)
        || sub.yid.toLowerCase().includes(q)
        || sub.subAlias.toLowerCase().includes(q)
        || sub.effectiveAlias.toLowerCase().includes(q)
        || sub.resEntries.some((e) => e.key.toLowerCase().includes(q) || e.alias.toLowerCase().includes(q)),
      );
    });
  }, [details, mapFilter, searchQuery]);

  if (!record) return null;

  const unmappedModelCount = details.length - mappedModelCount;
  const showFilterTabs = mappedModelCount > 0 && unmappedModelCount > 0;
  const showToolbar = details.length > 5 || mappedModelCount > 0;

  const handleCopyAlias = (text: string, e: React.MouseEvent) => {
    e.stopPropagation();
    void copyToClipboard(text).then((ok) => {
      if (ok) {
        message.success(t('channels.copied_alias_msg', '已复制上游模型: {{alias}}', { alias: text }));
      }
    });
  };

  const formatSceneLabel = (scene: string | null) => {
    if (scene === 'text') return t('channels.res_scene_text', '文生');
    if (scene === 'image') return t('channels.res_scene_image', '图生');
    if (scene === 'video') return t('channels.res_scene_video', '视频参考');
    return scene || '';
  };

  const smallTagBase: React.CSSProperties = {
    margin: 0,
    fontSize: 10,
    padding: '0 5px',
    lineHeight: '16px',
    height: 18,
    borderRadius: 3,
    flexShrink: 0,
  };

  const renderCopyableAlias = (text: string, strong = true, muted = false) => (
    <Tooltip title={t('channels.click_copy_alias', '点击复制上游模型 ID')}>
      <span
        role="button"
        tabIndex={0}
        onClick={(e) => handleCopyAlias(text, e)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault();
            handleCopyAlias(text, e as unknown as React.MouseEvent);
          }
        }}
        style={{
          fontFamily: MONO_FONT,
          fontSize: 12,
          fontWeight: strong ? 600 : 400,
          wordBreak: 'break-all',
          cursor: 'pointer',
          color: muted
            ? (isLight ? '#71717a' : '#a1a1aa')
            : (isLight ? '#0958d9' : '#69b1ff'),
        }}
      >
        {text}
      </span>
    </Tooltip>
  );

  const renderResEntriesBlock = (entries: ResEntry[], indented = false) => {
    if (entries.length === 0) return null;
    return (
      <div
        style={{
          marginTop: 5,
          marginLeft: indented ? 16 : 0,
          padding: '5px 8px',
          borderRadius: 5,
          background: isLight ? 'rgba(22,119,255,0.04)' : 'rgba(22,119,255,0.09)',
          border: isLight ? '1px solid rgba(22,119,255,0.14)' : '1px solid rgba(105,177,255,0.2)',
          display: 'flex',
          flexDirection: 'column',
          gap: 4,
        }}
      >
        {entries.map((entry) => {
          const tierLabel = entry.scene
            ? `${entry.base} · ${formatSceneLabel(entry.scene)}`
            : entry.base;
          return (
            <div
              key={entry.key}
              style={{
                display: 'flex',
                alignItems: 'flex-start',
                gap: 6,
                lineHeight: '18px',
              }}
            >
              <Tag
                color={entry.scene ? 'blue' : undefined}
                style={{
                  ...smallTagBase,
                  fontFamily: MONO_FONT,
                }}
              >
                {tierLabel}
              </Tag>
              <span style={{ fontSize: 12, opacity: 0.55, flexShrink: 0 }}>→</span>
              {renderCopyableAlias(entry.alias, true)}
            </div>
          );
        })}
      </div>
    );
  };

  const modalWidth = hasAnyHaDetail
    ? 840
    : (mappedModelCount > 0 || details.length >= 8 ? 720 : 580);

  return (
    <Modal
      open={open}
      centered
      width={modalWidth}
      style={{ maxWidth: 'calc(100vw - 24px)' }}
      destroyOnHidden
      onCancel={onClose}
      styles={{
        header: { marginBottom: 0, paddingBottom: 10 },
        body: { paddingTop: 10 },
      }}
      title={
        <div style={{ display: 'flex', flexDirection: 'column', gap: 5, paddingRight: 24 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
            <span style={{ fontSize: 15, fontWeight: 600 }}>
              {record.name}
            </span>
            {record.group_aid && (
              <span
                style={{
                  fontSize: 11,
                  fontWeight: 400,
                  fontFamily: MONO_FONT,
                  color: isLight ? '#71717a' : '#a1a1aa',
                }}
              >
                AID: {record.group_aid}
              </span>
            )}
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
            <Tag
              style={{
                ...smallTagBase,
                fontWeight: 500,
                background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.08)',
                color: isLight ? '#18181b' : '#f4f4f5',
                border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.12)',
              }}
            >
              {t('channels.bound_models_count_title', '已绑定模型 ({{count}})', { count: details.length })}
            </Tag>
            {isHa && (
              <Tag
                icon={<ApartmentOutlined />}
                style={{
                  ...smallTagBase,
                  fontWeight: 500,
                  background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.08)',
                  color: isLight ? '#3f3f46' : '#d4d4d8',
                  border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.12)',
                }}
              >
                {t('channels.ha_upstreams_count_short', '高可用 · {{count}} 上游', { count: subCount })}
              </Tag>
            )}
            {mappedModelCount > 0 && (
              <Tag color="blue" style={{ ...smallTagBase, fontWeight: 500 }}>
                {t('channels.mapped_models_badge', '别名映射 {{count}}', { count: mappedModelCount })}
              </Tag>
            )}
          </div>
        </div>
      }
      footer={
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: 12,
            flexWrap: 'wrap',
          }}
        >
          <div style={{ fontSize: 12, color: isLight ? '#71717a' : '#a1a1aa', display: 'flex', alignItems: 'center', gap: 6 }}>
            {managed ? (
              <>
                <LockOutlined />
                <span>{t('channels.tkeapi_bound_models_readonly', '由「TKEAPI模型源运营」插件自动同步，仅支持查看')}</span>
              </>
            ) : mappedModelCount > 0 ? (
              <span>{t('channels.click_alias_copy_hint', '点击上游模型 ID 可复制')}</span>
            ) : null}
          </div>
          <Button onClick={onClose}>
            {t('common.close', '关闭')}
          </Button>
        </div>
      }
    >
      {/* 搜索与筛选工具栏 */}
      {showToolbar && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'wrap',
            marginBottom: 10,
            paddingBottom: 10,
            borderBottom: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.08)',
          }}
        >
          <Input
            allowClear
            size="small"
            prefix={<SearchOutlined style={{ opacity: 0.55 }} />}
            placeholder={t('channels.search_bound_models_placeholder', '搜索模型 ID、MID、上游别名或子渠道...')}
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            style={{ flex: '1 1 220px', maxWidth: 320 }}
          />
          {showFilterTabs && (
            <Segmented
              size="small"
              value={mapFilter}
              onChange={(val) => setMapFilter(val as 'all' | 'mapped' | 'unmapped')}
              options={[
                { label: t('channels.show_all_bound_models', '显示全部 ({{count}})', { count: details.length }), value: 'all' },
                { label: t('channels.only_mapped_models', '仅看已映射 ({{count}})', { count: mappedModelCount }), value: 'mapped' },
                { label: t('channels.unmapped_models_filter', '未映射 ({{count}})', { count: unmappedModelCount }), value: 'unmapped' },
              ]}
            />
          )}
        </div>
      )}

      {/* 模型列表滚动区：使用块级流 + 子项不压缩，避免多条目被 flex-shrink 压扁 */}
      <div
        style={{
          maxHeight: 'min(62vh, 560px)',
          overflowY: 'auto',
          paddingRight: 4,
        }}
      >
        {filteredDetails.length === 0 ? (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            style={{ margin: '28px 0' }}
          />
        ) : (
          filteredDetails.map((detail, idx) => {
            const { rawKey, info, hasAnyMapping } = detail;
            const midText = info.mid && info.mid !== info.modelId ? info.mid : '';
            const inactiveColor = 'var(--text-secondary, #8c8c8c)';

            return (
              <div
                key={rawKey}
                style={{
                  marginBottom: idx === filteredDetails.length - 1 ? 0 : 7,
                  borderRadius: 7,
                  background: isLight ? '#f8f9fa' : 'rgba(255,255,255,0.04)',
                  border: hasAnyMapping
                    ? (isLight ? '1px solid rgba(22,119,255,0.24)' : '1px solid rgba(105,177,255,0.26)')
                    : (isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.09)'),
                }}
              >
                {/* 模型主行（纯只读展示） */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 8,
                    padding: hasAnyMapping ? '7px 10px' : '6px 10px',
                  }}
                >
                  <span
                    style={{
                      minWidth: 20,
                      fontSize: 11,
                      fontFamily: MONO_FONT,
                      color: isLight ? '#a1a1aa' : '#71717a',
                      textAlign: 'right',
                      flexShrink: 0,
                    }}
                  >
                    {detail.index}
                  </span>
                  <div
                    style={{
                      flex: 1,
                      minWidth: 0,
                      fontSize: 13,
                      lineHeight: '20px',
                      wordBreak: 'break-all',
                      color: info.listed && info.isActive ? undefined : inactiveColor,
                    }}
                  >
                    <span style={{ fontWeight: hasAnyMapping ? 600 : 500 }}>{info.modelId}</span>
                    {midText ? (
                      <span
                        style={{
                          marginLeft: 8,
                          fontFamily: MONO_FONT,
                          fontSize: 11,
                          opacity: 0.65,
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {midText}
                      </span>
                    ) : null}
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
                    {isHa && detail.haMappedSubCount > 0 && (
                      <Tag color="blue" style={smallTagBase}>
                        {t('channels.ha_mapped_subs_ratio', '{{mapped}}/{{total}} 映射', {
                          mapped: detail.haMappedSubCount,
                          total: detail.haSubRows.length,
                        })}
                      </Tag>
                    )}
                    {isHa && detail.haModelDisabledCount > 0 && (
                      <Tag color="warning" style={smallTagBase}>
                        {t('channels.disabled_subs_count', '已禁 {{count}} 子渠', {
                          count: detail.haModelDisabledCount,
                        })}
                      </Tag>
                    )}
                    {!isHa && detail.singleResEntries.length > 0 && (
                      <Tag color="blue" style={smallTagBase}>
                        {t('channels.tier_count_paren', '{{count}}档', {
                          count: detail.singleResEntries.length,
                        })}
                      </Tag>
                    )}
                    {!info.listed ? (
                      <Tag
                        style={{
                          ...smallTagBase,
                          background: isLight ? '#f4f4f5' : '#27272a',
                          color: isLight ? '#71717a' : '#a1a1aa',
                          border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
                        }}
                      >
                        {t('models.unlisted_tag', '已下架')}
                      </Tag>
                    ) : !info.isActive ? (
                      <Tag
                        style={{
                          ...smallTagBase,
                          background: isLight ? '#f4f4f5' : '#27272a',
                          color: isLight ? '#71717a' : '#a1a1aa',
                          border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
                        }}
                      >
                        {t('common.disabled', '已禁用')}
                      </Tag>
                    ) : null}
                  </div>
                </div>

                {/* 映射详情区 */}
                {hasAnyMapping && (
                  <div
                    onClick={(e) => e.stopPropagation()}
                    style={{
                      padding: '8px 10px 9px',
                      borderTop: isLight
                        ? '1px dashed rgba(0,0,0,0.08)'
                        : '1px dashed rgba(255,255,255,0.1)',
                      background: isLight ? 'rgba(255,255,255,0.85)' : 'rgba(0,0,0,0.22)',
                      borderBottomLeftRadius: 6,
                      borderBottomRightRadius: 6,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 6,
                    }}
                  >
                    {!isHa ? (
                      <>
                        {detail.channelAlias ? (
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
                            <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, lineHeight: '20px' }}>
                              <Tooltip
                                title={
                                  detail.channelAliasRegexPattern
                                    ? t('channels.regex_rule_tip', '命中正则规则: {{pattern}}', {
                                        pattern: detail.channelAliasRegexPattern,
                                      })
                                    : undefined
                                }
                              >
                                <Tag color="blue" style={smallTagBase}>
                                  {detail.channelAliasRegexPattern
                                    ? t('channels.regex_mapping_tag', '正则映射')
                                    : t('channels.channel_mapping_tag', '渠道映射')}
                                </Tag>
                              </Tooltip>
                              <span style={{ fontSize: 12, opacity: 0.55, flexShrink: 0 }}>→</span>
                              {renderCopyableAlias(detail.channelAlias)}
                            </div>
                            {detail.modelAlias && detail.modelAlias !== detail.channelAlias && (
                              <div
                                style={{
                                  fontSize: 11,
                                  color: isLight ? '#71717a' : '#a1a1aa',
                                  paddingLeft: 2,
                                  wordBreak: 'break-all',
                                }}
                              >
                                {t('channels.model_alias_overridden_hint', '模型别名: {{alias}}（已被渠道映射覆盖）', {
                                  alias: detail.modelAlias,
                                })}
                              </div>
                            )}
                          </div>
                        ) : detail.modelAlias ? (
                          <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, lineHeight: '20px' }}>
                            <Tag color="cyan" style={smallTagBase}>
                              {t('channels.model_alias_tag', '模型别名')}
                            </Tag>
                            <span style={{ fontSize: 12, opacity: 0.55, flexShrink: 0 }}>→</span>
                            {renderCopyableAlias(detail.modelAlias)}
                          </div>
                        ) : null}

                        {detail.singleResEntries.length > 0 && (
                          <div>
                            <div
                              style={{
                                fontSize: 11,
                                color: isLight ? '#71717a' : '#a1a1aa',
                                marginBottom: 3,
                              }}
                            >
                              {t('channels.res_mapping_priority_label', '分辨率 / 分场景映射（优先命中）')}
                            </div>
                            {renderResEntriesBlock(detail.singleResEntries, false)}
                          </div>
                        )}
                      </>
                    ) : detail.haSubRows.length === 0 ? (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                        {detail.modelAlias && (
                          <div style={{ display: 'flex', alignItems: 'flex-start', gap: 6, lineHeight: '20px' }}>
                            <Tag color="cyan" style={smallTagBase}>
                              {t('channels.model_alias_tag', '模型别名')}
                            </Tag>
                            <span style={{ fontSize: 12, opacity: 0.55, flexShrink: 0 }}>→</span>
                            {renderCopyableAlias(detail.modelAlias)}
                          </div>
                        )}
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          {t('channels.no_bound_upstream', '未绑定上游渠道')}
                        </Text>
                      </div>
                    ) : (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                        {detail.haSubRows.map((sub) => {
                          const subDisabled = sub.globalDisabled || sub.groupDisabled || sub.modelDisabled;
                          const isCustomSub = sub.effectiveSource === 'sub' || sub.resEntries.length > 0;
                          return (
                            <div
                              key={sub.subId}
                              style={{
                                padding: '6px 9px',
                                borderRadius: 6,
                                background: isLight
                                  ? (isCustomSub ? 'rgba(22,119,255,0.03)' : 'rgba(0,0,0,0.02)')
                                  : (isCustomSub ? 'rgba(22,119,255,0.07)' : 'rgba(255,255,255,0.03)'),
                                border: isLight
                                  ? `1px solid ${isCustomSub ? 'rgba(22,119,255,0.18)' : '#e4e4e7'}`
                                  : `1px solid ${isCustomSub ? 'rgba(105,177,255,0.22)' : 'rgba(255,255,255,0.08)'}`,
                                opacity: subDisabled ? 0.62 : 1,
                              }}
                            >
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'flex-start',
                                  justifyContent: 'space-between',
                                  gap: 10,
                                  flexWrap: 'wrap',
                                }}
                              >
                                {/* 左侧：上游渠道标识 + 调度参数 + 启停状态 */}
                                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', minWidth: 0 }}>
                                  <CloudServerOutlined
                                    style={{
                                      fontSize: 12,
                                      color: isLight ? '#71717a' : '#a1a1aa',
                                      flexShrink: 0,
                                    }}
                                  />
                                  <span
                                    style={{
                                      fontSize: 12,
                                      fontWeight: 600,
                                      textDecoration: subDisabled ? 'line-through' : 'none',
                                    }}
                                  >
                                    {sub.subName}
                                  </span>
                                  <span
                                    style={{
                                      fontSize: 11,
                                      fontFamily: MONO_FONT,
                                      color: isLight ? '#71717a' : '#a1a1aa',
                                    }}
                                  >
                                    {sub.yid ? `YID:${sub.yid}` : `ID:${sub.subId}`}
                                  </span>
                                  <span
                                    style={{
                                      fontSize: 11,
                                      fontFamily: MONO_FONT,
                                      color: isLight ? '#71717a' : '#a1a1aa',
                                    }}
                                  >
                                    P:{sub.priority} W:{sub.weight}
                                  </span>
                                  {sub.globalDisabled && (
                                    <Tag
                                      style={{
                                        ...smallTagBase,
                                        background: isLight ? '#f4f4f5' : '#27272a',
                                        color: isLight ? '#71717a' : '#a1a1aa',
                                        border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
                                      }}
                                    >
                                      {t('channels.upstream_disabled_tag', '上游已禁用')}
                                    </Tag>
                                  )}
                                  {sub.groupDisabled && (() => {
                                    const d = getGroupDisabledDisplay(t, sub.groupDisableReason);
                                    return (
                                      <Tooltip title={d.tooltip}>
                                        <Tag color={d.color} style={smallTagBase}>{d.label}</Tag>
                                      </Tooltip>
                                    );
                                  })()}
                                  {sub.modelDisabled && (
                                    <Tag color="error" style={smallTagBase}>
                                      {t('channels.model_sub_disabled_tag', '本模型已禁')}
                                    </Tag>
                                  )}
                                </div>

                                {/* 右侧：该上游渠道生效的别名映射 */}
                                <div
                                  style={{
                                    display: 'flex',
                                    alignItems: 'flex-start',
                                    gap: 6,
                                    lineHeight: '20px',
                                  }}
                                >
                                  {sub.effectiveSource === 'sub' ? (
                                    <Tooltip
                                      title={
                                        detail.modelAlias && detail.modelAlias !== sub.subAlias
                                          ? t('channels.model_alias_overridden_hint', '模型别名: {{alias}}（已被渠道映射覆盖）', {
                                              alias: detail.modelAlias,
                                            })
                                          : undefined
                                      }
                                    >
                                      <Tag color="blue" style={smallTagBase}>
                                        {t('channels.sub_alias_mapping_tag', '子渠映射')}
                                      </Tag>
                                    </Tooltip>
                                  ) : sub.effectiveSource === 'model' ? (
                                    <Tag color="cyan" style={smallTagBase}>
                                      {t('channels.model_alias_tag', '模型别名')}
                                    </Tag>
                                  ) : (
                                    <Tag
                                      style={{
                                        ...smallTagBase,
                                        background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.06)',
                                        color: isLight ? '#71717a' : '#a1a1aa',
                                        border: isLight ? '1px solid #e4e4e7' : '1px solid rgba(255,255,255,0.1)',
                                      }}
                                    >
                                      {sub.resEntries.length > 0
                                        ? t('channels.default_passthrough_tag', '默认透传')
                                        : t('channels.original_passthrough_tag', '原名透传')}
                                    </Tag>
                                  )}
                                  <span style={{ fontSize: 12, opacity: 0.55, flexShrink: 0 }}>→</span>
                                  {renderCopyableAlias(
                                    sub.effectiveAlias,
                                    sub.effectiveSource !== 'passthrough',
                                    sub.effectiveSource === 'passthrough',
                                  )}
                                </div>
                              </div>

                              {/* 该子渠道的分辨率 / 分场景映射 */}
                              {renderResEntriesBlock(sub.resEntries, true)}
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}
              </div>
            );
          })
        )}
      </div>
    </Modal>
  );
};
