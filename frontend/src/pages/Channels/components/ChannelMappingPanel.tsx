/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { useTranslation } from 'react-i18next';
import {
  Button,
  Col,
  Form,
  Input,
  Row,
  Space,
  Switch,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd';
import type { FormInstance } from 'antd';
import {
  ApartmentOutlined,
  CloseOutlined,
  CloudServerOutlined,
  DeleteOutlined,
  InfoCircleOutlined,
  PlusOutlined,
  SearchOutlined,
  SettingOutlined,
} from '@ant-design/icons';
import { modelMatchesKeyword } from '../../../utils/modelKeywordMatch';
import {
  RES_SCENE_KEYS,
  VIDEO_EXTRA_TAGS,
  computeEffectiveUpstreamSchedule,
  configuredBaseResList,
  countFilled,
  hasResSceneFilled,
  isFilled,
  normalizeResKey,
  patchResScope,
  resPlaceholder,
  resPresetsForHint,
  resScopeKey,
  type ResModelMapping,
} from '../utils/channelHelpers';

const { Title, Text } = Typography;

interface ChannelMappingPanelProps {
  isLight: boolean;
  showMapping: boolean;
  setShowMapping: React.Dispatch<React.SetStateAction<boolean>>;
  form: FormInstance;
  channelModelMids: string[];
  presets: any[];
  selectedSubChannelAids: any[];
  resolveCategoryName: (categoryId?: number | null) => string | null;
  availableModels: any[];
  unlistedByKey?: Map<string, any>;
  configObj: Record<string, any>;
  activeMappingInputs: string[];
  setActiveMappingInputs: React.Dispatch<React.SetStateAction<string[]>>;
  modelMappingState: Record<string, string>;
  setModelMappingState: React.Dispatch<React.SetStateAction<Record<string, string>>>;
  haModelMappingState: Record<string, Record<string, string>>;
  setHaModelMappingState: React.Dispatch<React.SetStateAction<Record<string, Record<string, string>>>>;
  haModelDisabledSubsState: Record<string, number[]>;
  setHaModelDisabledSubsState: React.Dispatch<React.SetStateAction<Record<string, number[]>>>;
  resModelMappingState: ResModelMapping;
  setResModelMappingState: React.Dispatch<React.SetStateAction<ResModelMapping>>;
  expandedHaModels: string[];
  setExpandedHaModels: React.Dispatch<React.SetStateAction<string[]>>;
  expandedResScopes: string[];
  setExpandedResScopes: React.Dispatch<React.SetStateAction<string[]>>;
  customResScopes: Record<string, string[]>;
  setCustomResScopes: React.Dispatch<React.SetStateAction<Record<string, string[]>>>;
}

export const ChannelMappingPanel: React.FC<ChannelMappingPanelProps> = ({
  isLight,
  showMapping,
  setShowMapping,
  form,
  channelModelMids,
  presets,
  selectedSubChannelAids,
  resolveCategoryName,
  availableModels,
  unlistedByKey,
  configObj,
  activeMappingInputs,
  setActiveMappingInputs,
  modelMappingState,
  setModelMappingState,
  haModelMappingState,
  setHaModelMappingState,
  haModelDisabledSubsState,
  setHaModelDisabledSubsState,
  resModelMappingState,
  setResModelMappingState,
  expandedHaModels,
  setExpandedHaModels,
  expandedResScopes,
  setExpandedResScopes,
  customResScopes,
  setCustomResScopes,
}) => {
  const { t } = useTranslation();
  const [sceneOpenMap, setSceneOpenMap] = React.useState<Record<string, boolean>>({});
  const [searchKeyword, setSearchKeyword] = React.useState('');
  const mutedTagStyle: React.CSSProperties = {
    borderRadius: 4,
    margin: 0,
    padding: '0 4px',
    fontSize: 10,
    lineHeight: '18px',
    flexShrink: 0,
    background: isLight ? '#f4f4f5' : '#27272a',
    color: isLight ? '#71717a' : '#a1a1aa',
    border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}`,
  };
  return (
    <div style={{ animation: 'fadeIn 0.2s' }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10, gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <Title level={4} style={{ margin: 0 }}>{t('channels.mapping_panel_title', '模型映射与子渠道')}</Title>
          <Form.Item shouldUpdate={(prev, curr) => prev.provider_type !== curr.provider_type} noStyle>
            {() => {
              const isHa = form.getFieldValue('provider_type') === 'high_availability_group';
              const tip = !showMapping
                ? t('channels.mapping_panel_desc', '开启后可为模型指定上游别名（解决上下游模型名称不一致）或开关可用子渠道。')
                : isHa
                  ? `${t('channels.ha_sub_independent_mapping', '高可用子渠道独立映射')}：${t('channels.ha_sub_mapping_desc', '独立配置各子渠道别名与开关；图片/视频点【高级】可按分辨率及分场景映射。优先级：分场景 → 分辨率 → 子渠别名。')}`
                  : `${t('channels.model_alias_res_mapping', '模型别名与分辨率映射')}：${t('channels.model_alias_mapping_desc', '配置模型上游别名；图片/视频点【高级】可按分辨率及分场景映射，未填自动回退。')}`;
              return (
                <Tooltip title={tip}>
                  <InfoCircleOutlined style={{ color: 'var(--text-secondary)', fontSize: 14, cursor: 'help', flexShrink: 0 }} />
                </Tooltip>
              );
            }}
          </Form.Item>
        </div>
        <Switch checked={showMapping} onChange={setShowMapping} />
      </div>

      {showMapping ? (
        <Form.Item shouldUpdate={(prev, curr) => prev.provider_type !== curr.provider_type || prev.category_id !== curr.category_id} noStyle>
          {() => {
            const providerType = form.getFieldValue('provider_type');
            const isHaMode = providerType === 'high_availability_group';
            const selectedModels = channelModelMids;
            if (selectedModels.length === 0) {
              return (
                <div style={{ padding: 40, textAlign: 'center', color: 'var(--text)', background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8 }}>
                  {t('channels.select_models_first_left', '请先在左侧选择模型')}
                </div>
              );
            }

            const haSubChannels = isHaMode
              ? presets.filter((p: any) => selectedSubChannelAids.includes(p.id))
              : [];
            if (isHaMode && haSubChannels.length === 0) {
              return (
                <div style={{ padding: 40, textAlign: 'center', color: 'var(--text)', background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8 }}>
                  {t('channels.bind_ha_subs_first_left', '请先在左侧「选择上游渠道」中绑定高可用子渠道')}
                </div>
              );
            }
            const channelCategoryName = resolveCategoryName(form.getFieldValue('category_id'));

            const toggleResScope = (modelId: string, scope: string) => {
              const key = resScopeKey(modelId, scope);
              setExpandedResScopes(prev =>
                prev.includes(key) ? prev.filter(k => k !== key) : [...prev, key]
              );
            };

            const updateResAlias = (modelId: string, scope: string, res: string, alias: string) => {
              const resKey = normalizeResKey(res);
              if (!resKey) return;
              setResModelMappingState(prev => {
                const map = { ...(prev[modelId]?.[scope] || {}) };
                if (!alias.trim()) delete map[resKey];
                else map[resKey] = alias;
                return patchResScope(prev, modelId, scope, Object.keys(map).length ? map : null);
              });
            };

            const clearResScope = (modelId: string, scope: string) => {
              setResModelMappingState(prev => patchResScope(prev, modelId, scope, null));
              const key = resScopeKey(modelId, scope);
              setExpandedResScopes(prev => prev.filter(k => k !== key));
              setCustomResScopes(prev => {
                const next = { ...prev };
                delete next[key];
                return next;
              });
              setSceneOpenMap(prev => {
                const prefix = `${key}:`;
                const next = { ...prev };
                for (const k of Object.keys(next)) {
                  if (k.startsWith(prefix)) delete next[k];
                }
                return next;
              });
            };

            const renderResAdvancedBtn = (modelId: string, scope: string, resPresets: string[]) => {
              const scopeMap = resModelMappingState[modelId]?.[scope] || {};
              const count = countFilled(scopeMap);
              if (resPresets.length === 0 && count === 0) return null;
              const scopeKey = resScopeKey(modelId, scope);
              const isOpen = expandedResScopes.includes(scopeKey);
              return (
                <Tooltip title={isOpen ? t('channels.collapse_res_mapping', '收起分辨率映射') : t('channels.advanced_res_mapping_tip', '按分辨率/场景映射上游模型')}>
                  <Button
                    type={count > 0 || isOpen ? 'primary' : 'default'}
                    size="small"
                    icon={<SettingOutlined />}
                    onClick={() => toggleResScope(modelId, scope)}
                    style={{
                      height: 24,
                      padding: '0 8px',
                      fontSize: 12,
                      flexShrink: 0,
                      ...(!(count > 0 || isOpen) ? {
                        color: 'var(--text-secondary)',
                        borderColor: isLight ? 'rgba(0,0,0,0.15)' : 'rgba(255,255,255,0.22)',
                        background: isLight ? '#fff' : 'rgba(255,255,255,0.06)',
                      } : {}),
                    }}
                  >
                    {t('channels.advanced_btn', '高级')}{count > 0 ? ` ${count}` : ''}
                  </Button>
                </Tooltip>
              );
            };

            const renderResAdvancedPanel = (modelId: string, scope: string, resPresets: string[], indent: boolean = true) => {
              const scopeMap = resModelMappingState[modelId]?.[scope] || {};
              const scopeKey = resScopeKey(modelId, scope);
              if (!expandedResScopes.includes(scopeKey)) return null;
              const effectivePresets = resPresets.length > 0 ? resPresets : ['1k', '2k', '4k'];
              const configured = configuredBaseResList(scopeMap);
              const activeRows = customResScopes[scopeKey] ?? (configured.length > 0 ? configured : effectivePresets);

              const ensureActiveRows = () => {
                if (customResScopes[scopeKey] === undefined) {
                  setCustomResScopes(prev => ({ ...prev, [scopeKey]: activeRows }));
                }
              };

              const clearTierKeys = (res: string, includeBase: boolean) => {
                setResModelMappingState(prev => {
                  const map = { ...(prev[modelId]?.[scope] || {}) };
                  if (includeBase) delete map[res];
                  for (const sc of RES_SCENE_KEYS) delete map[`${res}:${sc}`];
                  return patchResScope(prev, modelId, scope, Object.keys(map).length ? map : null);
                });
              };

              const updateAlias = (resOrComposite: string, val: string) => {
                ensureActiveRows();
                updateResAlias(modelId, scope, resOrComposite, val);
              };

              const toggleResScene = (res: string, enabled: boolean) => {
                ensureActiveRows();
                setSceneOpenMap(prev => ({ ...prev, [`${scopeKey}:${res}`]: enabled }));
                if (!enabled) clearTierKeys(res, false);
              };

              const handleAddRes = (raw: string) => {
                const res = normalizeResKey(raw).split(':')[0];
                if (!res || activeRows.includes(res)) return;
                setCustomResScopes(prev => ({
                  ...prev,
                  [scopeKey]: [...(prev[scopeKey] ?? activeRows), res],
                }));
              };

              const handleRemoveRes = (res: string) => {
                clearTierKeys(res, true);
                setCustomResScopes(prev => ({
                  ...prev,
                  [scopeKey]: (prev[scopeKey] ?? activeRows).filter(k => k !== res),
                }));
                setSceneOpenMap(prev => {
                  const next = { ...prev };
                  delete next[`${scopeKey}:${res}`];
                  return next;
                });
              };

              const isVideo = effectivePresets.includes('480p');
              const quickPool = isVideo ? [...effectivePresets, ...VIDEO_EXTRA_TAGS] : effectivePresets;
              const remainingQuickTags = quickPool.filter(tag => !activeRows.includes(tag));
              const sceneDefs = isVideo
                ? [
                    { key: 'text', label: t('channels.res_scene_text', '文生') },
                    { key: 'image', label: t('channels.res_scene_image', '图生') },
                    { key: 'video', label: t('channels.res_scene_video', '视频参考') },
                  ]
                : [
                    { key: 'text', label: t('channels.res_scene_text', '文生') },
                    { key: 'image', label: t('channels.res_scene_image', '图生') },
                  ];

              return (
                <div style={{
                  marginTop: 6,
                  marginLeft: indent ? 128 : 0,
                  padding: '8px 10px',
                  borderRadius: 6,
                  background: isLight ? 'rgba(22,119,255,0.04)' : 'rgba(22,119,255,0.08)',
                  border: isLight ? '1px solid rgba(22,119,255,0.15)' : '1px solid rgba(105,177,255,0.2)',
                }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 6 }}>
                    <span style={{ fontSize: 11, color: 'var(--text-secondary)' }}>
                      {isVideo ? t('channels.res_mapping_video_hint', '分辨率 → 上游模型（分场景：文生/图生/视频参考，未填回退）') : t('channels.res_mapping_image_hint', '分辨率 → 上游模型（分场景：文生/图生，未填回退）')}
                    </span>
                    {countFilled(scopeMap) > 0 && (
                      <Button type="link" size="small" danger style={{ padding: 0, height: 'auto', fontSize: 11 }} onClick={() => clearResScope(modelId, scope)}>
                        {t('common.clear', '清空')}
                      </Button>
                    )}
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                    {activeRows.map(res => {
                      const tierSceneKey = `${scopeKey}:${res}`;
                      const isSceneEnabled = sceneOpenMap[tierSceneKey] ?? hasResSceneFilled(scopeMap, res);
                      return (
                        <div key={res}>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                            <Tag style={{ margin: 0, minWidth: 48, textAlign: 'center', fontSize: 11 }}>{res}</Tag>
                            <Input
                              size="small"
                              placeholder={resPlaceholder(res, isVideo)}
                              value={scopeMap[res] || ''}
                              onChange={(e) => updateAlias(res, e.target.value)}
                              style={{ flex: 1 }}
                            />
                            <Tooltip
                              title={
                                isVideo
                                  ? t('channels.res_scene_video_switch_tip', '按文生/图生/视频参考分别设置，未填回退上方档位')
                                  : t('channels.res_scene_image_switch_tip', '按文生/图生分别设置，未填回退上方档位')
                              }
                            >
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  fontSize: 11,
                                  color: isSceneEnabled ? '#1677ff' : 'var(--text-secondary)',
                                  flexShrink: 0,
                                  userSelect: 'none',
                                }}
                              >
                                <span
                                  style={{ cursor: 'pointer' }}
                                  onClick={() => toggleResScene(res, !isSceneEnabled)}
                                >
                                  {t('channels.res_scene_switch_label', '分场景')}
                                </span>
                                <Switch
                                  size="small"
                                  checked={isSceneEnabled}
                                  onChange={(checked) => toggleResScene(res, checked)}
                                />
                              </span>
                            </Tooltip>
                            <Tooltip title={t('channels.remove_res_tier', '移除此映射档位')}>
                              <Button
                                type="text"
                                size="small"
                                icon={<CloseOutlined style={{ fontSize: 10 }} />}
                                style={{ width: 20, height: 20, minWidth: 20, padding: 0, color: 'var(--text-secondary)' }}
                                onClick={() => handleRemoveRes(res)}
                              />
                            </Tooltip>
                          </div>
                          {isSceneEnabled && (
                            <div
                              style={{
                                marginLeft: 24,
                                marginTop: 4,
                                paddingLeft: 10,
                                borderLeft: isLight ? '2px solid rgba(22,119,255,0.25)' : '2px solid rgba(105,177,255,0.3)',
                                display: 'flex',
                                flexDirection: 'column',
                                gap: 4,
                              }}
                            >
                              {sceneDefs.map(sc => {
                                const scKey = `${res}:${sc.key}`;
                                return (
                                  <div key={scKey} style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                    <Tag
                                      color="blue"
                                      style={{ margin: 0, minWidth: 58, textAlign: 'center', fontSize: 11 }}
                                    >
                                      {sc.label}
                                    </Tag>
                                    <Input
                                      size="small"
                                      placeholder={t(
                                        'channels.res_scene_input_placeholder',
                                        '{{res}} {{scene}}模型 ID（未填回退）',
                                        { res, scene: sc.label },
                                      )}
                                      value={scopeMap[scKey] || ''}
                                      onChange={(e) => updateAlias(scKey, e.target.value)}
                                      style={{ flex: 1 }}
                                    />
                                  </div>
                                );
                              })}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                  <div style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: 6,
                    flexWrap: 'wrap',
                    marginTop: activeRows.length > 0 ? 8 : 2,
                    paddingTop: activeRows.length > 0 ? 6 : 0,
                    borderTop: activeRows.length > 0
                      ? (isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.08)')
                      : 'none',
                  }}>
                    {remainingQuickTags.length > 0 && (
                      <>
                        <span style={{ fontSize: 11, color: 'var(--text-secondary)' }}>{t('channels.quick_add_label', '快捷添加:')}</span>
                        {remainingQuickTags.map(tag => (
                          <Tag
                            key={tag}
                            style={{ cursor: 'pointer', margin: 0, fontSize: 11 }}
                            onClick={() => handleAddRes(tag)}
                          >
                            +{tag}
                          </Tag>
                        ))}
                      </>
                    )}
                    <Input
                      size="small"
                      placeholder={t('channels.custom_tier_enter_placeholder', '+ 自定义档位回车')}
                      style={{ width: 145, height: 22, fontSize: 11 }}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          e.stopPropagation();
                        }
                      }}
                      onPressEnter={(e) => {
                        e.preventDefault();
                        e.stopPropagation();
                        const inputEl = e.currentTarget as HTMLInputElement;
                        const val = (inputEl.value || '').trim();
                        if (val) {
                          handleAddRes(val);
                          inputEl.value = '';
                        }
                      }}
                    />
                  </div>
                </div>
              );
            };

            const boundSubIdSet = new Set(haSubChannels.map((s: any) => String(s.id)));

            const updateModelAlias = (modelId: string, val: string) => {
              setModelMappingState(prev => {
                if (!val.trim()) {
                  const next = { ...prev };
                  delete next[modelId];
                  return next;
                }
                return { ...prev, [modelId]: val };
              });
            };

            const updateSubAlias = (modelId: string, subId: string, val: string) => {
              setHaModelMappingState(prev => {
                const next = { ...prev };
                const subMap = { ...(next[modelId] || {}) };
                if (!val.trim()) delete subMap[subId];
                else subMap[subId] = val;
                if (Object.keys(subMap).length === 0) delete next[modelId];
                else next[modelId] = subMap;
                return next;
              });
            };

            const toggleModelSubEnabled = (modelId: string, subIdNum: number, enabled: boolean) => {
              if (!enabled) {
                const currDisabled = new Set(haModelDisabledSubsState[modelId] || []);
                currDisabled.add(subIdNum);
                const remainingUsable = haSubChannels.filter((s: any) => {
                  const sid = Number(s.id);
                  const sched = computeEffectiveUpstreamSchedule(s, configObj);
                  return sched.status === 1 && !currDisabled.has(sid);
                }).length;
                if (remainingUsable === 0) {
                  message.warning(t('channels.keep_at_least_one_sub', '当前模型至少需保留 1 个可用子渠道'));
                  return;
                }
              }
              setHaModelDisabledSubsState(prev => {
                const next = { ...prev };
                const list = new Set(next[modelId] || []);
                if (enabled) list.delete(subIdNum);
                else list.add(subIdNum);
                const arr = Array.from(list);
                if (arr.length === 0) delete next[modelId];
                else next[modelId] = arr;
                return next;
              });
            };

            const renderMappingRow = (
              modelId: string,
              scope: string,
              label: React.ReactNode,
              value: string,
              placeholder: string,
              resPresets: string[],
              onChange: (val: string) => void,
              onClear?: () => void,
              showTrash?: boolean,
              rowDisabled?: boolean,
              trailingNode?: React.ReactNode,
            ) => (
              <div key={scope} style={{ marginBottom: 4 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  {label}
                  <Input
                    size="small"
                    placeholder={placeholder}
                    value={value}
                    disabled={rowDisabled}
                    allowClear={!showTrash && !rowDisabled}
                    onChange={(e) => onChange(e.target.value)}
                    style={{ flex: 1 }}
                  />
                  {renderResAdvancedBtn(modelId, scope, resPresets)}
                  {trailingNode}
                  {showTrash ? (
                    <Button icon={<DeleteOutlined />} size="small" onClick={onClear} />
                  ) : null}
                </div>
                {renderResAdvancedPanel(modelId, scope, resPresets, Boolean(label))}
              </div>
            );

            const resolvedItems = selectedModels.map((midOrId: string) => {
              const mapKey = String(midOrId);
              const match =
                availableModels.find(m => String(m.mid) === mapKey) ||
                availableModels.find(m => String(m.model_id) === mapKey);
              const archived = match ? undefined : unlistedByKey?.get(mapKey);
              const record = match || archived;
              const delisted = !match;
              const actualModelId = record?.model_id ? String(record.model_id) : mapKey;
              const displayName = record?.name || actualModelId;
              const remark = record?.remark;
              const shownMid = record?.mid ? String(record.mid) : mapKey;
              const modelIdAlias = String(record?.model_id_alias || '').trim();
              return {
                midOrId,
                mapKey,
                match,
                record,
                delisted,
                actualModelId,
                displayName,
                remark,
                shownMid,
                modelIdAlias,
              };
            });

            const trimmedSearch = searchKeyword.trim().toLowerCase();
            const filteredItems = trimmedSearch
              ? resolvedItems.filter(
                  (item) =>
                    modelMatchesKeyword(
                      {
                        name: item.displayName,
                        model_id: item.actualModelId,
                        mid: item.shownMid,
                        model_id_alias: item.modelIdAlias,
                        remark: item.remark,
                      },
                      searchKeyword,
                    ) || item.mapKey.toLowerCase().includes(trimmedSearch),
                )
              : resolvedItems;

            return (
              <>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 10 }}>
                  <Input
                    value={searchKeyword}
                    onChange={(e) => setSearchKeyword(e.target.value)}
                    placeholder={t('models.search_detail_placeholder', '搜索模型名 / Model ID / MID / 备注')}
                    prefix={<SearchOutlined style={{ color: 'var(--text-secondary)' }} />}
                    allowClear
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        e.stopPropagation();
                      }
                    }}
                    style={{ flex: 1 }}
                  />
                  <Text
                    type="secondary"
                    style={{ fontSize: 12, whiteSpace: 'nowrap', flexShrink: 0, fontVariantNumeric: 'tabular-nums' }}
                  >
                    {trimmedSearch
                      ? `${filteredItems.length} / ${resolvedItems.length}`
                      : t('channels.model_count_badge', '{{count}} 个模型', { count: resolvedItems.length })}
                  </Text>
                </div>
                <div style={{ maxHeight: 680, minHeight: 420, overflowY: 'auto', paddingRight: 8 }}>
                  {filteredItems.length === 0 ? (
                    <div style={{ padding: 36, textAlign: 'center', color: 'var(--text-secondary)', fontSize: 13 }}>
                      {t('common.no_matching_models', '未找到匹配的模型')}
                    </div>
                  ) : (
                  <Row gutter={16}>
                    {filteredItems.map(({
                      midOrId,
                      mapKey,
                      match,
                      record,
                      delisted,
                      actualModelId,
                      displayName,
                      remark,
                      shownMid,
                      modelIdAlias,
                    }) => {
                      const resPresets = resPresetsForHint(
                        record?.type_name,
                        record?.name,
                        actualModelId,
                        channelCategoryName,
                      );
                      const isActive = activeMappingInputs.includes(mapKey);
                      const hasValue = Boolean(modelMappingState[mapKey] && String(modelMappingState[mapKey]).trim());
                      const resDefaultCount = countFilled(resModelMappingState[mapKey]?.default);
                      const hasAnyMapping = Boolean(hasValue || resDefaultCount > 0);
                      const isHaExpanded = expandedHaModels.includes(mapKey);
                      const haSubMapping = haModelMappingState[mapKey] || {};
                      const haDisabledSubList = haModelDisabledSubsState[mapKey] || [];
                      const haSubMappingCount = Object.entries(haSubMapping).filter(
                        ([sid, v]) => boundSubIdSet.has(sid) && isFilled(v),
                      ).length;
                      const haModelDisabledCount = haDisabledSubList.filter(
                        sid => boundSubIdSet.has(String(sid)),
                      ).length;
                      const haResCount = Object.entries(resModelMappingState[mapKey] || {}).reduce(
                        (sum, [sid, rmap]) => sum + (boundSubIdSet.has(sid) ? countFilled(rmap) : 0),
                        0,
                      );

                      return (
                        <Col span={24} key={midOrId}>
                          <div style={{
                            padding: '12px',
                            marginBottom: 12,
                            borderRadius: 8,
                            border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)',
                            background: isActive ? (isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)') : 'transparent',
                            transition: 'all 0.2s',
                          }}>
                            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                              <div style={{ flex: 1, minWidth: 0, paddingRight: 16 }}>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                                  <span
                                    title={remark ? `${displayName} (${remark})` : displayName}
                                    style={{
                                      fontWeight: 500,
                                      fontSize: 14,
                                      whiteSpace: 'nowrap',
                                      overflow: 'hidden',
                                      textOverflow: 'ellipsis',
                                      minWidth: 0,
                                      color: delisted ? 'var(--text-secondary)' : undefined,
                                    }}
                                  >
                                    {displayName}
                                    {remark ? (
                                      <span style={{ color: 'var(--text-secondary)', fontWeight: 'normal', marginLeft: 4 }}>
                                        ({remark})
                                      </span>
                                    ) : null}
                                  </span>
                                  {delisted && (
                                    <Tag style={mutedTagStyle}>{t('models.unlisted_tag', '已下架')}</Tag>
                                  )}
                                  {match && match.is_active === 0 && (
                                    <Tag style={mutedTagStyle}>{t('common.disabled', '已禁用')}</Tag>
                                  )}
                                </div>
                                <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                                  ID: {actualModelId} | MID: {shownMid}
                                </div>
                                {modelIdAlias && (
                                  <div
                                    title={modelIdAlias}
                                    style={{
                                      fontSize: 12,
                                      color: 'var(--text-secondary)',
                                      whiteSpace: 'nowrap',
                                      overflow: 'hidden',
                                      textOverflow: 'ellipsis',
                                      marginTop: 2,
                                    }}
                                  >
                                    {t('model_selector.id_alias_prefix', 'ID别名:')}{' '}
                                    <span style={{ fontFamily: 'monospace' }}>{modelIdAlias}</span>
                                  </div>
                                )}
                              </div>

                              <Space size={4}>
                                {!isActive && !isHaMode && (
                                  <Button
                                    type={hasAnyMapping ? 'default' : 'dashed'}
                                    size="small"
                                    icon={<PlusOutlined />}
                                    onClick={() => setActiveMappingInputs(prev => [...prev, mapKey])}
                                    style={{ flexShrink: 0 }}
                                  >
                                    {hasAnyMapping ? `${t('channels.edit_alias', '编辑别名')}${resDefaultCount > 0 ? ` (${t('channels.tier_count_paren', '{{count}}档', { count: resDefaultCount })})` : ''}` : t('channels.add_mapping', '添加映射')}
                                  </Button>
                                )}
                                {isHaMode && haModelDisabledCount > 0 && (
                                  <Tag color="warning" style={{ margin: 0, fontSize: 11, borderRadius: 4 }}>
                                    {t('channels.disabled_subs_count', '已禁 {{count}} 子渠', { count: haModelDisabledCount })}
                                  </Tag>
                                )}
                                {isHaMode && (
                                  <Button
                                    type={isHaExpanded ? 'primary' : 'default'}
                                    size="small"
                                    icon={<ApartmentOutlined />}
                                    onClick={() => {
                                      setExpandedHaModels(prev =>
                                        prev.includes(mapKey)
                                          ? prev.filter(id => id !== mapKey)
                                          : [...prev, mapKey]
                                      );
                                    }}
                                    style={{
                                      flexShrink: 0,
                                      ...(!isHaExpanded ? {
                                        color: 'var(--text)',
                                        borderColor: isLight ? 'rgba(0,0,0,0.15)' : 'rgba(255,255,255,0.22)',
                                        background: isLight ? '#fff' : 'rgba(255,255,255,0.06)',
                                      } : {}),
                                    }}
                                  >
                                    {isHaExpanded ? t('channels.collapse', '收起') : t('channels.sub_channel_mapping', '子渠道映射')}{(haSubMappingCount + haResCount) > 0 ? ` (${haSubMappingCount}${haResCount > 0 ? `+R${haResCount}` : ''})` : ''}
                                  </Button>
                                )}
                              </Space>
                            </div>

                            {isActive && !isHaMode && (
                              <div style={{ marginTop: 12, animation: 'fadeIn 0.2s' }}>
                                {renderMappingRow(
                                  mapKey,
                                  'default',
                                  null,
                                  modelMappingState[mapKey] || '',
                                  t('channels.upstream_actual_name_placeholder', '请输入上游调用的实际名称，不填则默认：{{model}}', { model: actualModelId }),
                                  resPresets,
                                  (val) => updateModelAlias(mapKey, val),
                                  () => {
                                    setActiveMappingInputs(prev => prev.filter(id => id !== mapKey));
                                    updateModelAlias(mapKey, '');
                                    clearResScope(mapKey, 'default');
                                  },
                                  true,
                                )}
                              </div>
                            )}

                            {isHaMode && isHaExpanded && (
                              <div style={{
                                marginTop: 12,
                                padding: '10px 12px',
                                background: isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.02)',
                                borderRadius: 6,
                                border: isLight ? '1px dashed #d9d9d9' : '1px dashed rgba(255,255,255,0.12)',
                                animation: 'fadeIn 0.2s',
                              }}>
                                <div style={{ marginBottom: 8, fontSize: 12, color: 'var(--text-secondary)', fontWeight: 500 }}>
                                  <ApartmentOutlined style={{ marginRight: 4 }} />
                                  {t('channels.sub_independent_mapping_switch', '子渠道独立映射与开关')}
                                </div>
                                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                  {haSubChannels.map((sub: any) => {
                                    const subIdNum = Number(sub.id);
                                    const subIdStr = String(sub.id);
                                    const subSched = computeEffectiveUpstreamSchedule(sub, configObj);
                                    const isGroupOrGlobalDisabled = subSched.status !== 1;
                                    const isModelDisabled = haDisabledSubList.includes(subIdNum);
                                    const isSubDisabled = isGroupOrGlobalDisabled || isModelDisabled;
                                    return renderMappingRow(
                                      mapKey,
                                      subIdStr,
                                      <div style={{ minWidth: 120, maxWidth: 160, flexShrink: 0, fontSize: 12, fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', opacity: isSubDisabled ? 0.45 : 1, textDecoration: isSubDisabled ? 'line-through' : 'none' }} title={`${sub.name} (YID: ${sub.yid || '-'})`}>
                                        <CloudServerOutlined style={{ marginRight: 4, color: 'var(--text-secondary)' }} />
                                        {sub.name}
                                      </div>,
                                      haSubMapping[subIdStr] || '',
                                      isSubDisabled ? t('channels.sub_disabled_placeholder', '已禁用此子渠道') : actualModelId,
                                      resPresets,
                                      (val) => updateSubAlias(mapKey, subIdStr, val),
                                      undefined,
                                      false,
                                      isSubDisabled,
                                      <Tooltip title={isGroupOrGlobalDisabled ? t('channels.sub_disabled_global_tip', '子渠道已在分组/全局禁用') : (isModelDisabled ? t('channels.sub_disabled_model_tip', '当前模型已禁用此子渠道') : t('channels.sub_enabled_model_tip', '当前模型启用此子渠道'))}>
                                        <Switch
                                          size="small"
                                          checked={!isSubDisabled}
                                          disabled={isGroupOrGlobalDisabled}
                                          onChange={(checked) => toggleModelSubEnabled(mapKey, subIdNum, checked)}
                                          style={{ flexShrink: 0 }}
                                        />
                                      </Tooltip>,
                                    );
                                  })}
                                </div>
                              </div>
                            )}
                          </div>
                        </Col>
                      );
                    })}
                  </Row>
                  )}
                </div>
              </>
            );
          }}
        </Form.Item>
      ) : (
        <div style={{ padding: 40, textAlign: 'center', color: 'var(--text)', background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8 }}>
          {t('channels.mapping_panel_disabled', '模型映射与子渠道功能已关闭')}
        </div>
      )}
    </div>
  );
};
