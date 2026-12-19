/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/**
 * 创作方案 IO 配置编辑器（管理端）
 * 口结构固定展示；快捷模板只切换启用/禁用
 */
import React, { useMemo } from 'react';
import {
  AutoComplete,
  Divider,
  Input,
  InputNumber,
  Radio,
  Select,
  Space,
  Switch,
  Tooltip,
  Typography,
} from 'antd';
import { QuestionCircleOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { WORKFLOW_BASIC_NODE_TYPES } from './scheme/workflowBasicNodes';
import {
  fullImageSchemeIoCatalog,
  fullAudioSchemeIoCatalog,
  fullMediaToolSchemeIoCatalog,
  mergePortsWithCatalog,
  applyIoEnabledKeys,
  IO_TEMPLATE_ENABLE,
  defaultAcceptAssetKinds,
  defaultReferencePortMax,
  isReferenceMediaPort,
  portShowsMaxCount,
  SCHEME_ASSET_KIND_OPTIONS,
  videoSchemeIoCatalogFor,
  isWan3FamilySchemeId,
  isSeedance2SchemeId,
  isMinimaxH3SchemeId,
  isDoubaoSeedEvolvingSchemeId,
  isFeatureTogglePort,
  fullChatSchemeIoCatalog,
  inferSeedanceEdition,
  applySeedanceEditionToInputs,
  applySeedanceEditionToParams,
  inferMinimaxH3Edition,
  applyMinimaxH3EditionToInputs,
  applyMinimaxH3EditionToParams,
  normalizeOmniCapabilityPorts,
  SEEDANCE_EDITION_LIMITS,
  MINIMAX_H3_EDITION,
} from './scheme/schemeIo';
import { localizeSchemePhrase } from './scheme/schemeParamUtils';

const { Text } = Typography;

const ACCEPTS_OPTIONS = WORKFLOW_BASIC_NODE_TYPES.map((t) => ({
  label: t.label,
  value: t.key,
}));

/** 若 inputs/outputs 缺失则按类型铺齐完整目录，并套用默认启用模板 */
export function ensureSchemeIoDefaults(scheme: any): any {
  if (!scheme) return scheme;
  const schemeId = String(scheme.id || '');
  if (scheme.type === 'chat') {
    const catalog = fullChatSchemeIoCatalog();
    const hasInputs = Array.isArray(scheme.inputs) && scheme.inputs.length > 0;
    const hasOutputs = Array.isArray(scheme.outputs) && scheme.outputs.length > 0;
    if (hasInputs && hasOutputs) {
      return {
        ...scheme,
        inputs: mergePortsWithCatalog(catalog.inputs, scheme.inputs),
        outputs: mergePortsWithCatalog(catalog.outputs, scheme.outputs),
      };
    }
    const tpl = isDoubaoSeedEvolvingSchemeId(schemeId)
      ? IO_TEMPLATE_ENABLE.chat_doubao
      : IO_TEMPLATE_ENABLE.chat_default;
    const seeded = applyIoEnabledKeys(catalog, scheme, tpl.inputs, tpl.outputs);
    return {
      ...scheme,
      inputs: hasInputs ? mergePortsWithCatalog(catalog.inputs, scheme.inputs) : seeded.inputs,
      outputs: hasOutputs ? mergePortsWithCatalog(catalog.outputs, scheme.outputs) : seeded.outputs,
    };
  }
  const catalog =
    scheme.type === 'image'
      ? fullImageSchemeIoCatalog()
      : scheme.type === 'audio'
        ? fullAudioSchemeIoCatalog()
        : scheme.type === 'media_tool'
          ? fullMediaToolSchemeIoCatalog()
          : videoSchemeIoCatalogFor(schemeId);
  const hasInputs = Array.isArray(scheme.inputs) && scheme.inputs.length > 0;
  const hasOutputs = Array.isArray(scheme.outputs) && scheme.outputs.length > 0;

  const isNoNegVideo =
    schemeId === 'openai_video' ||
    isSeedance2SchemeId(schemeId) ||
    isWan3FamilySchemeId(schemeId) ||
    isMinimaxH3SchemeId(schemeId);
  const cleanCurrentInputs = isNoNegVideo && Array.isArray(scheme.inputs)
    ? scheme.inputs.filter((p: any) => p?.key !== 'negative_prompt' && p?.bind_key !== 'negative_prompt')
    : scheme.inputs;

  const wrapInputs = (ports: any[]) =>
    isSeedance2SchemeId(schemeId) || isWan3FamilySchemeId(schemeId)
      ? normalizeOmniCapabilityPorts(ports)
      : ports;

  if (hasInputs && hasOutputs) {
    return {
      ...scheme,
      inputs: wrapInputs(mergePortsWithCatalog(catalog.inputs, cleanCurrentInputs)),
      outputs: mergePortsWithCatalog(catalog.outputs, scheme.outputs),
    };
  }

  const tplKey =
    scheme.type === 'image'
      ? schemeId === 'seedream_5_0_pro'
        ? 'image_seedream_5_0_pro'
        : 'image_default'
      : scheme.type === 'audio'
        ? 'audio_tts'
      : scheme.type === 'media_tool'
        ? 'media_tool_default'
      : schemeId === 'seedance1.5pro' || schemeId === 'kling_video'
        ? 'video_start_end'
        : schemeId === 'minimax-h3'
          ? 'video_minimax_h3'
          : schemeId === 'dashscope_video' || schemeId === 'wan3.0'
            ? 'video_dashscope_wan3'
            : isSeedance2SchemeId(schemeId)
              ? 'video_seedance2'
              : schemeId === 'openai_video'
                ? 'video_openai'
                : schemeId.includes('seedance')
                  ? 'video_multimodal'
                  : 'video_text';
  const tpl = IO_TEMPLATE_ENABLE[tplKey] || IO_TEMPLATE_ENABLE.video_openai;
  const seeded = applyIoEnabledKeys(catalog, scheme, tpl.inputs, tpl.outputs);
  return {
    ...scheme,
    inputs: wrapInputs(hasInputs ? mergePortsWithCatalog(catalog.inputs, cleanCurrentInputs) : seeded.inputs),
    outputs: hasOutputs ? mergePortsWithCatalog(catalog.outputs, scheme.outputs) : seeded.outputs,
  };
}

export type SchemeIoEditorProps = {
  schemeType: string;
  params: { key: string; label?: string }[];
  inputs: any[];
  outputs: any[];
  onChange: (next: {
    inputs: any[];
    outputs: any[];
    params?: any[];
    max_reference_images?: number;
  }) => void;
  isLight?: boolean;
  /** 独立抽屉内使用：去掉顶部分隔线 */
  standalone?: boolean;
  schemeId?: string;
  /** 模型 IO 覆写：绑定字段以方案为准，不可改 */
  bindKeyDisabled?: boolean;
  /** 创作中心 2026：口名、节点类型、素材类型随界面语言显示 */
  localizeLabels?: boolean;
  /** 创作中心 2026 不再用版本预设；旧创作中心仍显示 */
  hideSeedanceEdition?: boolean;
};

const SchemeIoEditor: React.FC<SchemeIoEditorProps> = ({
  schemeType,
  params,
  inputs,
  outputs,
  onChange,
  isLight = true,
  standalone = false,
  schemeId,
  bindKeyDisabled = false,
  localizeLabels = false,
  hideSeedanceEdition = false,
}) => {
  const { t } = useTranslation('playground_2026');
  const phrase = (text: string) => (localizeLabels ? localizeSchemePhrase(text) : text);
  const muted = isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)';
  const cardBg = isLight ? '#fafafa' : '#1a1a1a';
  const cardBorder = isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)';
  const fieldHint: React.CSSProperties = {
    display: 'block',
    marginBottom: 2,
    fontSize: 11,
    lineHeight: '16px',
    color: muted,
  };

  const catalog = useMemo(
    () =>
      schemeType === 'image'
        ? fullImageSchemeIoCatalog()
        : schemeType === 'audio'
          ? fullAudioSchemeIoCatalog()
          : schemeType === 'media_tool'
            ? fullMediaToolSchemeIoCatalog()
            : schemeType === 'chat'
              ? fullChatSchemeIoCatalog()
              : videoSchemeIoCatalogFor(schemeId),
    [schemeType, schemeId],
  );

  const displayInputs = useMemo(() => {
    const merged = mergePortsWithCatalog(catalog.inputs, inputs);
    return isSeedance2SchemeId(schemeId) || isWan3FamilySchemeId(schemeId)
      ? normalizeOmniCapabilityPorts(merged)
      : merged;
  }, [catalog.inputs, inputs, schemeId]);
  const displayOutputs = useMemo(
    () => mergePortsWithCatalog(catalog.outputs, outputs),
    [catalog.outputs, outputs],
  );
  const seedanceMode = isSeedance2SchemeId(schemeId);
  const wan3Mode = isWan3FamilySchemeId(schemeId);
  const minimaxMode = isMinimaxH3SchemeId(schemeId);
  const omniFamilyMode = seedanceMode || wan3Mode;
  const seedanceEdition = inferSeedanceEdition(displayInputs);
  const minimaxEdition = inferMinimaxH3Edition(displayInputs, params);
  const imageMode = schemeType === 'image';

  const bindOptions = (params || [])
    .filter((p) => p?.key)
    .map((p) => ({
      value: p.key,
      label: p.label ? `${p.key}（${phrase(p.label)}）` : p.key,
    }));

  const commit = (
    nextInputs: any[],
    nextOutputs: any[],
    extra?: { params?: any[]; max_reference_images?: number },
  ) => {
    onChange({ inputs: nextInputs, outputs: nextOutputs, ...extra });
  };

  const patchInput = (idx: number, field: string, value: any) => {
    const next = displayInputs.map((p, i) => (i === idx ? { ...p, [field]: value } : p));
    commit(next, displayOutputs);
  };

  const patchOutput = (idx: number, field: string, value: any) => {
    const next = displayOutputs.map((p, i) => (i === idx ? { ...p, [field]: value } : p));
    commit(displayInputs, next);
  };

  const renderInputCard = (port: any, idx: number, nested: boolean) => {
    const isOn = port.enabled !== false;
    const isToggleOnly = isFeatureTogglePort(port);
    const showBody = isOn && !isToggleOnly;
    const showMax = portShowsMaxCount(port);
    const hasAsset = (port.accepts || []).includes('asset');
    const maxFallback = defaultReferencePortMax(port.key || '', schemeId);
    return (
      <div
        key={`in-${port.key}`}
        style={{
          background: isOn ? cardBg : (isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.03)'),
          borderRadius: 8,
          padding: showBody ? '7px 10px' : '5px 10px',
          border: cardBorder,
          marginBottom: nested ? 5 : 6,
          opacity: isOn ? 1 : 0.6,
        }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: showBody ? 5 : 0 }}>
          <Space size={6}>
            <Text strong style={{ fontSize: 12.5, color: isLight ? '#1f2937' : '#fff' }}>
              {phrase(port.label || port.key)}
            </Text>
            <Switch
              size="small"
              checked={isOn}
              onChange={(v) => patchInput(idx, 'enabled', v)}
            />
            <Text style={{ fontSize: 11, color: muted }}>{isOn ? t('admin_enabled', '启用') : t('admin_disabled', '已禁用')}</Text>
          </Space>
        </div>
        {showBody && (
        <>
        <div style={{ display: 'flex', gap: 6, marginBottom: hasAsset ? 5 : 0, flexWrap: 'wrap', alignItems: 'flex-end' }}>
          <div style={{ flex: 1, minWidth: 130 }}>
            <Text style={fieldHint}>{t('admin_io_bind_key', '绑定字段')}</Text>
            <AutoComplete
              size="small"
              style={{ width: '100%' }}
              options={bindOptions}
              value={port.bind_key || ''}
              onChange={(v) => patchInput(idx, 'bind_key', v)}
              placeholder={t('admin_io_bind_ph', '选参数键或手填')}
              disabled={!isOn || bindKeyDisabled}
              filterOption={(input, option) =>
                String(option?.value || '')
                  .toLowerCase()
                  .includes(input.toLowerCase()) ||
                String(option?.label || '')
                  .toLowerCase()
                  .includes(input.toLowerCase())
              }
            />
          </div>
          <div style={{ flex: 2, minWidth: 180 }}>
            <Text style={fieldHint}>{t('admin_io_upstream', '可连接上游')}</Text>
            <Select
              size="small"
              mode="multiple"
              style={{ width: '100%' }}
              options={ACCEPTS_OPTIONS.map((opt) => ({ ...opt, label: phrase(opt.label) }))}
              value={port.accepts || []}
              onChange={(v) => {
                const list = Array.isArray(v) ? v : [];
                const nextHasAsset = list.includes('asset');
                const next = displayInputs.map((p, i) => {
                  if (i !== idx) return p;
                  return {
                    ...p,
                    accepts: list,
                    accept_asset_kinds: nextHasAsset
                      ? p.accept_asset_kinds?.length
                        ? p.accept_asset_kinds
                        : defaultAcceptAssetKinds(p.modality)
                      : undefined,
                  };
                });
                commit(next, displayOutputs);
              }}
              placeholder={t('admin_io_nodes_ph', '选择节点类型')}
              disabled={!isOn}
            />
          </div>
          {showMax && (
            <div style={{ width: 96, flexShrink: 0 }}>
              <Text style={fieldHint}>
                {t('admin_io_max_count', '数量上限')}{' '}
                <Tooltip title={imageMode && isReferenceMediaPort(port)
                  ? t('admin_io_image_max_tip', '1=单图参考，>1=多图参考')
                  : t('admin_io_max_tip', '该口可接入的最大数量')}>
                  <QuestionCircleOutlined style={{ color: muted, cursor: 'help' }} />
                </Tooltip>
              </Text>
              <InputNumber
                size="small"
                min={0}
                max={64}
                precision={0}
                style={{ width: '100%' }}
                value={port.max ?? maxFallback}
                onChange={(v) => patchInput(idx, 'max', typeof v === 'number' ? v : maxFallback)}
                disabled={!isOn}
              />
            </div>
          )}
        </div>
        {hasAsset && (
          <div>
            <Text style={fieldHint}>
              {t('admin_io_asset_type', '素材类型')}{' '}
              <Tooltip title={t('admin_io_asset_tip', '限制可接入的素材文件类型')}>
                <QuestionCircleOutlined style={{ color: muted, cursor: 'help' }} />
              </Tooltip>
            </Text>
            <Select
              size="small"
              mode="multiple"
              style={{ width: '100%', maxWidth: 420 }}
              options={SCHEME_ASSET_KIND_OPTIONS.map((opt) => ({ ...opt, label: phrase(opt.label) }))}
              value={
                port.accept_asset_kinds?.length
                  ? port.accept_asset_kinds
                  : defaultAcceptAssetKinds(port.modality)
              }
              onChange={(v) =>
                patchInput(
                  idx,
                  'accept_asset_kinds',
                  Array.isArray(v) && v.length ? v : defaultAcceptAssetKinds(port.modality),
                )
              }
              placeholder={t('admin_io_assets_ph', '选择素材文件类型')}
              disabled={!isOn}
            />
          </div>
        )}
        </>
        )}
      </div>
    );
  };

  const inputBlocks: Array<
    { type: 'single'; idx: number } | { type: 'group'; title: string; indices: number[] }
  > = [];
  {
    const used = new Set<number>();
    const refIndices = displayInputs
      .map((p, i) => (isReferenceMediaPort(p) ? i : -1))
      .filter((i) => i >= 0);
    displayInputs.forEach((port, idx) => {
      if (used.has(idx)) return;
      if (omniFamilyMode && isFeatureTogglePort(port)) {
        used.add(idx);
        return;
      }
      if (isReferenceMediaPort(port) && refIndices.length) {
        refIndices.forEach((i) => used.add(i));
        inputBlocks.push({
          type: 'group',
          title: imageMode
            ? t('admin_io_image_ref_group', '图文生图 / 多图文生图')
            : schemeType === 'media_tool'
              ? t('admin_io_media_tool_ref_group', '参考媒体输入')
              : t('admin_io_ref_i2v', '参考生视频'),
          indices: refIndices,
        });
        return;
      }
      used.add(idx);
      inputBlocks.push({ type: 'single', idx });
    });
  }

  return (
    <div>
      {!standalone && (
        <>
          <Divider style={{ margin: '6px 0', borderColor: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)' }} />
          <div style={{ marginBottom: 6 }}>
            <Text strong style={{ color: isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
              {t('admin_io_title', 'IO 配置')}
            </Text>
          </div>
        </>
      )}

      <div style={{ marginBottom: 5 }}>
        <Text style={{ fontSize: 12, fontWeight: 500, color: isLight ? 'rgba(0,0,0,0.6)' : 'rgba(255,255,255,0.6)' }}>{t('admin_io_inputs', '输入')}</Text>
      </div>

      {inputBlocks.map((block) => {
        if (block.type === 'group') {
          const groupOn = block.indices.some((i) => displayInputs[i]?.enabled !== false);
          const editPort = displayInputs.find((p) => p.key === 'edit_video');
          const extendPort = displayInputs.find((p) => p.key === 'extend_video');
          return (
            <div
              key="in-group-reference-i2v"
              style={{
                borderRadius: 8,
                padding: '8px 10px',
                marginBottom: 6,
                border: isLight ? '1px solid rgba(0,0,0,0.09)' : '1px solid rgba(255,255,255,0.1)',
                background: isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.025)',
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
                <Space size={6} wrap>
                  <Text strong style={{ fontSize: 12.5, color: isLight ? '#1f2937' : '#fff' }}>
                    {block.title}
                  </Text>
                  <Switch
                    size="small"
                    checked={groupOn}
                    onChange={(v) => {
                      if (minimaxMode && minimaxEdition === 'h3-max' && v) {
                        commit(
                          applyMinimaxH3EditionToInputs(displayInputs, 'h3'),
                          displayOutputs,
                          {
                            params: applyMinimaxH3EditionToParams(params || [], 'h3'),
                            max_reference_images: MINIMAX_H3_EDITION.h3.images,
                          },
                        );
                        return;
                      }
                      const next = displayInputs.map((p, i) => {
                        if (block.indices.includes(i)) return { ...p, enabled: v };
                        if (omniFamilyMode && (p.key === 'edit_video' || p.key === 'extend_video')) {
                          return { ...p, enabled: v };
                        }
                        return p;
                      });
                      commit(next, displayOutputs);
                    }}
                  />
                  <Text style={{ fontSize: 11, color: muted }}>{groupOn ? t('admin_enabled', '启用') : t('admin_disabled', '已禁用')}</Text>
                </Space>
                {minimaxMode && (
                  <Radio.Group
                    size="small"
                    value={minimaxEdition}
                    onChange={(e) => {
                      const edition = e.target.value as 'h3' | 'h3-max';
                      commit(
                        applyMinimaxH3EditionToInputs(displayInputs, edition),
                        displayOutputs,
                        {
                          params: applyMinimaxH3EditionToParams(params || [], edition),
                          max_reference_images: edition === 'h3-max' ? 0 : MINIMAX_H3_EDITION.h3.images,
                        },
                      );
                    }}
                  >
                    <Radio.Button value="h3">MiniMax-H3</Radio.Button>
                    <Radio.Button value="h3-max">MiniMax-H3-Max</Radio.Button>
                  </Radio.Group>
                )}
                {seedanceMode && !hideSeedanceEdition && (
                  <Radio.Group
                    size="small"
                    value={seedanceEdition}
                    onChange={(e) => {
                      const edition = e.target.value as '2.0' | '2.5';
                      commit(
                        applySeedanceEditionToInputs(displayInputs, edition),
                        displayOutputs,
                        {
                          params: applySeedanceEditionToParams(params || [], edition),
                          max_reference_images: SEEDANCE_EDITION_LIMITS[edition].images,
                        },
                      );
                    }}
                  >
                    <Radio.Button value="2.0">Seedance 2.0</Radio.Button>
                    <Radio.Button value="2.5">Seedance 2.5</Radio.Button>
                  </Radio.Group>
                )}
              </div>
              {block.indices.map((idx) => renderInputCard(displayInputs[idx], idx, true))}
              {omniFamilyMode && editPort && (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '5px 0 2px',
                    borderTop: isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)',
                    marginTop: 2,
                  }}
                >
                  <Text strong style={{ fontSize: 12.5, color: isLight ? '#1f2937' : '#fff' }}>{t('admin_io_edit_video', '编辑视频')}</Text>
                  <Switch
                    size="small"
                    checked={editPort.enabled !== false}
                    onChange={(v) => {
                      const next = displayInputs.map((p) =>
                        p.key === 'edit_video' ? { ...p, enabled: v } : p,
                      );
                      commit(next, displayOutputs);
                    }}
                  />
                </div>
              )}
              {omniFamilyMode && extendPort && (
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    padding: '5px 0 1px',
                  }}
                >
                  <Text strong style={{ fontSize: 12.5, color: isLight ? '#1f2937' : '#fff' }}>{t('admin_io_extend_video', '延长视频')}</Text>
                  <Switch
                    size="small"
                    checked={extendPort.enabled !== false}
                    onChange={(v) => {
                      const next = displayInputs.map((p) =>
                        p.key === 'extend_video' ? { ...p, enabled: v } : p,
                      );
                      commit(next, displayOutputs);
                    }}
                  />
                </div>
              )}
            </div>
          );
        }
        return renderInputCard(displayInputs[block.idx], block.idx, false);
      })}

      <div style={{ margin: '10px 0 5px' }}>
        <Text style={{ fontSize: 12, fontWeight: 500, color: isLight ? 'rgba(0,0,0,0.6)' : 'rgba(255,255,255,0.6)' }}>{t('admin_io_outputs', '输出')}</Text>
      </div>

      {displayOutputs.map((port: any, idx: number) => {
        const isOn = port.enabled !== false;
        return (
        <div
          key={`out-${port.key}`}
          style={{
            background: isOn ? cardBg : (isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.03)'),
            borderRadius: 8,
            padding: isOn ? '7px 10px' : '5px 10px',
            border: cardBorder,
            marginBottom: 6,
            opacity: isOn ? 1 : 0.6,
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: isOn ? 5 : 0 }}>
            <Space size={6}>
              <Text strong style={{ fontSize: 12.5, color: isLight ? '#1f2937' : '#fff' }}>
                {phrase(port.label || port.key)}
              </Text>
              <Switch
                size="small"
                checked={isOn}
                onChange={(v) => patchOutput(idx, 'enabled', v)}
              />
              <Text style={{ fontSize: 11, color: muted }}>{isOn ? t('admin_enabled', '启用') : t('admin_disabled', '已禁用')}</Text>
            </Space>
          </div>
          {isOn && (
            <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
              <div style={{ flex: 1, minWidth: 140 }}>
                <Text style={fieldHint}>{t('admin_io_result_field', '结果字段')}</Text>
                <Input
                  size="small"
                  value={port.result_key || ''}
                  onChange={(e) => patchOutput(idx, 'result_key', e.target.value)}
                  placeholder={t('admin_io_result_ph', '如 image_url / video_url')}
                  disabled={!isOn || bindKeyDisabled}
                />
              </div>
            </div>
          )}
        </div>
        );
      })}
    </div>
  );
};

export default SchemeIoEditor;
