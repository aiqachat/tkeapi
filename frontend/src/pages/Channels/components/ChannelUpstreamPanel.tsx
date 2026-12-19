/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { useTranslation } from 'react-i18next';
import {
  Alert,
  Button,
  Checkbox,
  Col,
  Form,
  Input,
  InputNumber,
  Modal,
  Popconfirm,
  Row,
  Segmented,
  Select,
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
  EditOutlined,
  SearchOutlined,
  SettingOutlined,
  VideoCameraOutlined,
} from '@ant-design/icons';
import type { Channel } from '../../../types';
import {
  COMFYUI_DISPATCH_DEFAULT,
  cleanResModelMapping,
  computeEffectiveUpstreamSchedule,
  getGroupDisabledDisplay,
  parseComfyuiServerIds,
  type ResModelMapping,
} from '../utils/channelHelpers';

const { Title, Text } = Typography;

interface ChannelUpstreamPanelProps {
  isLight: boolean;
  form: FormInstance;
  activePlugins: Record<string, boolean>;
  upstreamTab: 'preset' | 'volcengine_enhance' | 'comfyui';
  setUpstreamTab: React.Dispatch<React.SetStateAction<'preset' | 'volcengine_enhance' | 'comfyui'>>;
  presetSearchText: string;
  setPresetSearchText: React.Dispatch<React.SetStateAction<string>>;
  upstreamStatusFilter: 'all' | 1 | 0;
  setUpstreamStatusFilter: React.Dispatch<React.SetStateAction<'all' | 1 | 0>>;
  presets: any[];
  volcengineEnhanceKeys: any[];
  comfyuiServers: any[];
  comfyuiDispatchRules: any[];
  haRules: { id: string; name: string; retries: number }[];
  haDef: string;
  haMaxRetries: number;
  configObj: Record<string, any>;
  setConfigObj: React.Dispatch<React.SetStateAction<Record<string, any>>>;
  selectedSubChannelAids: any[];
  setSelectedSubChannelAids: React.Dispatch<React.SetStateAction<any[]>>;
  channelModelMids: string[];
  categoryIdRef: React.MutableRefObject<number | null>;
  editingChannel: Channel | null;
  subMeltLoading: Record<string, boolean>;
  setModelMappingState: React.Dispatch<React.SetStateAction<Record<string, string>>>;
  setActiveMappingInputs: React.Dispatch<React.SetStateAction<string[]>>;
  setHaModelMappingState: React.Dispatch<React.SetStateAction<Record<string, Record<string, string>>>>;
  setHaModelDisabledSubsState: React.Dispatch<React.SetStateAction<Record<string, number[]>>>;
  setExpandedHaModels: React.Dispatch<React.SetStateAction<string[]>>;
  setResModelMappingState: React.Dispatch<React.SetStateAction<ResModelMapping>>;
  clearComfyui: () => void;
  clearVolcengineEnhance: () => void;
  renderUpstreamScheduleTags: (preset: any, size?: 'xs' | 'sm', onlyRate?: boolean) => React.ReactNode;
  handleToggleSubChannelStatus: (channelId: number | undefined, configId: number, enabled: boolean) => void;
  handleQuickEditPreset: (target: any) => void;
}

export const ChannelUpstreamPanel: React.FC<ChannelUpstreamPanelProps> = ({
  isLight,
  form,
  activePlugins,
  upstreamTab,
  setUpstreamTab,
  presetSearchText,
  setPresetSearchText,
  upstreamStatusFilter,
  setUpstreamStatusFilter,
  presets,
  volcengineEnhanceKeys,
  comfyuiServers,
  comfyuiDispatchRules,
  haRules,
  haDef,
  haMaxRetries,
  configObj,
  setConfigObj,
  selectedSubChannelAids,
  setSelectedSubChannelAids,
  channelModelMids,
  categoryIdRef,
  editingChannel,
  subMeltLoading,
  setModelMappingState,
  setActiveMappingInputs,
  setHaModelMappingState,
  setHaModelDisabledSubsState,
  setExpandedHaModels,
  setResModelMappingState,
  clearComfyui,
  clearVolcengineEnhance,
  renderUpstreamScheduleTags,
  handleToggleSubChannelStatus,
  handleQuickEditPreset,
}) => {
  const { t } = useTranslation();
  return (
    <div style={{ animation: 'fadeIn 0.2s' }}>
      <Form.Item
        shouldUpdate={(prev, curr) =>
          prev.provider_type !== curr.provider_type ||
          prev.preset_id !== curr.preset_id ||
          prev.api_key !== curr.api_key
        }
        noStyle
      >
        {() => {
          const providerType = form.getFieldValue('provider_type');
          return (
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 16, flexWrap: 'wrap', gap: 8 }}>
              <Title level={4} style={{ margin: 0 }}>{t('channels.select_upstream_title', '选择上游渠道')}</Title>
              <Space size={8} style={{ flexWrap: 'wrap' }}>
                <Tooltip title={!activePlugins['high_availability_channel'] ? t('channels.ha_plugin_disabled_tip', '高可用上游渠道系统插件未开启') : ''}>
                  <Button
                    type={providerType === 'high_availability_group' ? 'primary' : 'dashed'}
                    icon={<ApartmentOutlined />}
                    size="small"
                    disabled={!activePlugins['high_availability_channel'] && providerType !== 'high_availability_group'}
                    onClick={() => {
                      if (providerType === 'high_availability_group') {
                        setSelectedSubChannelAids([]);
                        setHaModelMappingState({});
                        setHaModelDisabledSubsState({});
                        setExpandedHaModels([]);
                        setResModelMappingState(prev => cleanResModelMapping(prev, undefined, false));
                        form.setFieldsValue({
                          preset_id: null,
                          provider_type: 'custom',
                        });
                      } else {
                        if (!activePlugins['high_availability_channel']) {
                          message.warning(t('channels.ha_plugin_disabled_tip', '高可用上游渠道系统插件未开启'));
                          return;
                        }
                        setSelectedSubChannelAids([]);
                        setModelMappingState({});
                        setActiveMappingInputs([]);
                        setResModelMappingState(prev => cleanResModelMapping(prev, undefined, true));
                        setExpandedHaModels(channelModelMids.map(String));
                        clearComfyui();
                        clearVolcengineEnhance();
                        form.setFieldsValue({
                          preset_id: -99,
                          rate: 1.0,
                          provider_type: 'high_availability_group',
                          model_mapping: {},
                        });
                      }
                    }}
                  >
                    {providerType === 'high_availability_group' ? t('channels.ha_upstream_enabled', '已开启高可用上游渠道') : t('channels.enable_ha_upstream', '开启高可用上游渠道')}
                  </Button>
                </Tooltip>

                {activePlugins['volcengine_enhance'] && (
                  <Button
                    type={upstreamTab === 'volcengine_enhance' ? 'primary' : 'dashed'}
                    icon={<SettingOutlined />}
                    size="small"
                    onClick={() => {
                      if (upstreamTab === 'volcengine_enhance') {
                        clearVolcengineEnhance();
                      } else {
                        clearComfyui();
                        setUpstreamTab('volcengine_enhance');
                        setSelectedSubChannelAids([]);
                        form.setFieldsValue({
                          preset_id: null,
                          provider_type: 'custom',
                        });
                      }
                    }}
                  >
                    {upstreamTab === 'volcengine_enhance' ? t('channels.volc_enhance_enabled', '已开启火山封装渠道') : t('channels.enable_volc_enhance', '开启火山封装渠道')}
                  </Button>
                )}
                {activePlugins['comfyui_bridge'] && (
                  <Button
                    type={upstreamTab === 'comfyui' ? 'primary' : 'dashed'}
                    icon={<VideoCameraOutlined />}
                    size="small"
                    onClick={() => {
                      if (upstreamTab === 'comfyui') {
                        clearComfyui();
                      } else {
                        clearVolcengineEnhance();
                        setUpstreamTab('comfyui');
                        setSelectedSubChannelAids([]);
                        form.setFieldsValue({
                          preset_id: null,
                          provider_type: 'custom',
                        });
                      }
                    }}
                  >
                    {upstreamTab === 'comfyui' ? t('channels.comfyui_enabled', '已开启 ComfyUI 渠道') : t('channels.enable_comfyui', '开启 ComfyUI 渠道')}
                  </Button>
                )}
              </Space>
            </div>
          );
        }}
      </Form.Item>

      <Form.Item shouldUpdate={(prev, curr) => prev.preset_id !== curr.preset_id || prev.provider_type !== curr.provider_type} noStyle>
        {() => {
          const providerType = form.getFieldValue('provider_type');
          const currentPreset = form.getFieldValue('preset_id');
          const q = presetSearchText.toLowerCase();
          const matchPresetSearch = (p: any) =>
            p.name?.toLowerCase().includes(q) ||
            p.provider_type?.toLowerCase().includes(q) ||
            String(p.id).includes(presetSearchText) ||
            (p.yid && String(p.yid).includes(presetSearchText));
          const searchedPresets = presets.filter(
            p => p.id !== -99 && (providerType === 'high_availability_group' || p.provider_type !== 'high_availability_group') && matchPresetSearch(p),
          );
          const statusCounts = {
            all: searchedPresets.length,
            active: searchedPresets.filter(p => (p.status ?? 1) === 1).length,
            disabled: searchedPresets.filter(p => (p.status ?? 1) !== 1).length,
          };
          const filteredPresets = searchedPresets.filter(
            p => upstreamStatusFilter === 'all' || (p.status ?? 1) === upstreamStatusFilter,
          );
          const renderSearchFilterBar = (placeholder: string, showSegmented: boolean) => (
            <div style={{ marginBottom: 10, display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
              <Input
                placeholder={placeholder}
                allowClear
                prefix={<SearchOutlined style={{ color: 'var(--text-secondary)' }} />}
                value={presetSearchText}
                onChange={(e) => setPresetSearchText(e.target.value)}
                style={{ flex: 1, minWidth: 200 }}
              />
              {showSegmented && (
                <Segmented
                  size="small"
                  options={[
                    { label: `${t('common.all', '全部')} (${statusCounts.all})`, value: 'all' },
                    { label: `${t('common.active', '激活')} (${statusCounts.active})`, value: '1' },
                    { label: `${t('channels.status_disabled', '禁用')} (${statusCounts.disabled})`, value: '0' },
                  ]}
                  value={upstreamStatusFilter === 'all' ? 'all' : String(upstreamStatusFilter)}
                  onChange={(val) => setUpstreamStatusFilter(val === 'all' ? 'all' : parseInt(val as string, 10) as 0 | 1)}
                />
              )}
            </div>
          );

          if (providerType === 'high_availability_group') {
            const subCandidates = filteredPresets;

            return (
              <>
                {renderSearchFilterBar(t('channels.search_upstream_config_placeholder', '输入关键字搜索上游渠道配置名称、类型或 YID/ID...'), true)}

                <div style={{ marginBottom: 8 }}>
                  <Text strong style={{ display: 'block', marginBottom: 6 }}>{t('channels.ha_strategy_template', '高可用策略模板')}</Text>
                  <Select
                    style={{ width: '100%', marginBottom: 10 }}
                    value={configObj.rule || ''}
                    onChange={(v: string) => {
                      const retries = haRules.find(r => r.id === (v || haDef))?.retries || 3;
                      const trimmed = selectedSubChannelAids.slice(0, retries);
                      if (selectedSubChannelAids.length > retries) {
                        message.info(t('channels.ha_trimmed_to_limit', '已按策略上限保留前 {{count}} 个绑定渠道', { count: retries }));
                      }
                      setSelectedSubChannelAids(trimmed);
                      setConfigObj(prev => {
                        const next: Record<string, any> = { ...prev, sub_channels: trimmed };
                        if (v) next.rule = v; else delete next.rule;
                        return next;
                      });
                    }}
                    options={[
                      { value: '', label: t('channels.use_default_rule', '使用默认（{{name}}）', { name: haRules.find(r => r.id === haDef)?.name || t('channels.default_label', '默认') }) },
                      ...haRules.map(r => ({ value: r.id, label: t('channels.ha_rule_retries_option', '{{name}}（切换 {{retries}} 次）', { name: r.name, retries: r.retries }) })),
                    ]}
                  />
                  <Alert
                    message={t('channels.ha_multi_bind_title', '高可用上游多选绑定')}
                    description={t('channels.ha_multi_bind_desc', '您可以选择最多 {{max}} 个上游配置绑定到该虚拟组（禁用渠道也可选，绑定后运行时不可用）。系统优先使用「优先级priority」最高的一组渠道；若最高优先级渠道有多个，则按它们各自的「权重weight」比例随机分流。选满 {{max}} 个后，其余配置将被置灰。', { max: haMaxRetries })}
                    type="info"
                    showIcon
                    style={{ borderRadius: 6, padding: '6px 10px' }}
                    styles={{
                      icon: { marginInlineEnd: 8, fontSize: 14, marginTop: 1 },
                      title: { marginBottom: 2, fontSize: 13, lineHeight: 1.3 },
                      description: { fontSize: 12, lineHeight: 1.45 },
                    }}
                  />
                </div>

                <div style={{ marginBottom: 6, display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <Text strong>
                    {t('channels.bind_physical_upstreams', '绑定物理上游 ({{selected}} / {{max}})', { selected: selectedSubChannelAids.length, max: haMaxRetries })}
                  </Text>
                  <Button
                    size="small"
                    disabled={subCandidates.length === 0}
                    onClick={() => {
                      const eligibleIds = subCandidates.map(c => c.id);
                      if (eligibleIds.length === 0) {
                        message.warning(t('channels.no_bindable_upstream_configs', '当前列表没有可绑定的上游配置'));
                        return;
                      }
                      const next = eligibleIds.slice(0, haMaxRetries);
                      setSelectedSubChannelAids(next);
                      setConfigObj(prev => ({ ...prev, sub_channels: next }));
                      if (eligibleIds.length > haMaxRetries) {
                        message.info(t('channels.selected_up_to_limit', '已按上限选中 {{max}} 个上游配置', { max: haMaxRetries }));
                      }
                    }}
                  >
                    {t('common.select_all', '全选')}
                  </Button>
                  <Button
                    size="small"
                    disabled={selectedSubChannelAids.length === 0}
                    onClick={() => {
                      setSelectedSubChannelAids([]);
                      setConfigObj(prev => ({ ...prev, sub_channels: [] }));
                    }}
                  >
                    {t('channels.deselect_all', '取消选择')}
                  </Button>
                  {selectedSubChannelAids.length === 0 && (
                    <span style={{ color: '#ff4d4f', fontSize: 12, fontWeight: 500 }}>
                      {t('channels.bind_at_least_one_upstream', '请至少绑定一个上游配置')}
                    </span>
                  )}
                </div>

                {subCandidates.length === 0 ? (
                  <div style={{ padding: '40px 0', textAlign: 'center', color: 'var(--text-secondary)', border: '1px dashed #e5e4e7', borderRadius: 8 }}>
                    {t('channels.no_bindable_upstream_empty', '暂无可绑定的上游渠道配置（请检查并先在左侧选择或者全局配置中创建）')}
                  </div>
                ) : (
                  <div style={{
                    maxHeight: 'calc(100vh - 320px)',
                    minHeight: '400px',
                    overflowY: 'auto',
                    background: isLight ? 'rgba(0,0,0,0.01)' : 'rgba(255,255,255,0.01)',
                    padding: '6px',
                    borderRadius: 8,
                    border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)',
                  }}>
                    <Space vertical style={{ width: '100%' }} size={4}>
                      {subCandidates.map(c => {
                        const aid = c.id;
                        const isChecked = selectedSubChannelAids.includes(aid);
                        const isFull = selectedSubChannelAids.length >= haMaxRetries;
                        const isConfigDisabled = (c.status ?? 1) !== 1;
                        const isSlotFull = isFull && !isChecked;
                        const eff = computeEffectiveUpstreamSchedule(c, configObj);
                        const isGroupEnabled = eff.isGroupEnabled;
                        const disabledDisplay = isChecked && !isGroupEnabled ? getGroupDisabledDisplay(t, eff.disableReason) : null;
                        const loadKey = editingChannel ? `${editingChannel.id}-${aid}` : '';

                        return (
                          <div
                            key={aid}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              padding: '6px 10px',
                              borderRadius: 6,
                              background: isChecked ? (isLight ? 'rgba(22,119,255,0.08)' : 'rgba(22,119,255,0.15)') : 'transparent',
                              border: isChecked ? '1px solid #91caff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'),
                              opacity: isSlotFull ? 0.5 : (isConfigDisabled || (isChecked && !isGroupEnabled) ? 0.72 : 1),
                              transition: 'all 0.15s',
                            }}
                          >
                            <Checkbox
                              checked={isChecked}
                              disabled={isSlotFull}
                              onChange={(e) => {
                                let next = [...selectedSubChannelAids];
                                if (e.target.checked) {
                                  if (!next.includes(aid)) next.push(aid);
                                } else {
                                  next = next.filter(a => a !== aid);
                                }
                                setSelectedSubChannelAids(next);
                                setConfigObj(prev => ({ ...prev, sub_channels: next }));
                              }}
                              style={{ flex: 1, marginRight: 8 }}
                            >
                              <span style={{ fontWeight: 600, fontSize: 13, color: isChecked ? 'var(--text)' : 'inherit' }}>{c.name}</span>
                              <span style={{ fontSize: 11, color: 'var(--text-secondary)', marginLeft: 8 }}>
                                {c.provider_type ? `(${c.provider_type})` : ''}
                              </span>
                              <Typography.Text keyboard style={{ color: 'var(--text-secondary)', fontSize: 11, marginLeft: 8 }}>YID: {c.yid || '-'}</Typography.Text>
                              {isConfigDisabled && (
                                <Tag style={{ margin: '0 0 0 8px', fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('common.disabled', '已禁用')}</Tag>
                              )}
                              {disabledDisplay && (
                                <Tooltip title={disabledDisplay.tooltip}>
                                  <Tag color={disabledDisplay.color} style={{ margin: '0 0 0 8px', fontSize: 11, borderRadius: 4 }}>{disabledDisplay.label}</Tag>
                                </Tooltip>
                              )}
                            </Checkbox>
                            <Space size={4} style={{ alignItems: 'center' }}>
                              {renderUpstreamScheduleTags(c, 'sm')}
                              {isChecked && !isGroupEnabled && eff.disableReason?.startsWith('quota_exhausted') && editingChannel?.id && (
                                <Popconfirm
                                  title={t('channels.confirm_convert_sub_manual_disable', '转为手动永久关闭？')}
                                  description={t('channels.convert_sub_manual_disable_desc', '转为手动关闭后，即使后续该上游额度恢复也不会自动重新开启')}
                                  onConfirm={() => handleToggleSubChannelStatus(editingChannel.id, aid, false)}
                                  okText={t('common.confirm', '确定')}
                                  cancelText={t('common.cancel', '取消')}
                                >
                                  <Tooltip title={t('channels.convert_sub_manual_disable_tip', '转为手动关闭（后续额度恢复也不自动开启）')}>
                                    <Button
                                      type="link"
                                      size="small"
                                      loading={!!subMeltLoading[loadKey]}
                                      onClick={(e) => e.stopPropagation()}
                                      style={{ padding: '0 4px', height: 20, fontSize: 11, color: '#fa541c' }}
                                    >
                                      {t('channels.convert_manual_short', '转手动关')}
                                    </Button>
                                  </Tooltip>
                                </Popconfirm>
                              )}
                              {isChecked && (
                                <Tooltip title={isGroupEnabled ? t('channels.group_upstream_enabled_tip', '当前分组已启用该上游（熔断遵循高可用策略），点击关闭后不参与本组调用') : t('channels.group_upstream_disabled_tip', '当前分组已关闭该上游（不参与调用），点击在当前分组启用')}>
                                  <Switch
                                    size="small"
                                    checked={isGroupEnabled}
                                    loading={!!subMeltLoading[loadKey]}
                                    style={{ transform: 'scale(0.82)', transformOrigin: 'center' }}
                                    onChange={(checked, e) => {
                                      e.stopPropagation();
                                      handleToggleSubChannelStatus(editingChannel?.id, aid, checked);
                                    }}
                                  />
                                </Tooltip>
                              )}
                              <Button
                                type="text"
                                size="small"
                                icon={<EditOutlined style={{ fontSize: 11 }} />}
                                style={{ width: 22, height: 22, minWidth: 22, display: 'flex', alignItems: 'center', justifyContent: 'center', margin: 0, padding: 0 }}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  handleQuickEditPreset(c);
                                }}
                              />
                            </Space>
                          </div>
                        );
                      })}
                    </Space>
                  </div>
                )}
              </>
            );
          }

          const items = upstreamTab === 'preset'
            ? filteredPresets
            : upstreamTab === 'volcengine_enhance'
              ? volcengineEnhanceKeys.filter(p => p.name?.toLowerCase().includes(q) || p.api_key?.toLowerCase().includes(q))
              : comfyuiServers.filter(p => p.name?.toLowerCase().includes(q) || p.base_url?.toLowerCase().includes(q) || String(p.id).includes(presetSearchText));

          return (
            <>
              {renderSearchFilterBar(t('channels.search_name_or_id_placeholder', '输入关键字搜索名称或 ID...'), upstreamTab === 'preset')}

              {upstreamTab === 'comfyui' && (
                <div style={{ marginBottom: 10, display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                  <Text strong style={{ whiteSpace: 'nowrap' }}>{t('channels.comfyui_dispatch_rule', '调用规则')}</Text>
                  <Select
                    style={{ minWidth: 220, flex: 1 }}
                    value={configObj.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT}
                    onChange={(v) => setConfigObj((prev) => ({ ...prev, comfyui_dispatch: v }))}
                    options={comfyuiDispatchRules
                      .filter((r) => r.is_active === 1)
                      .map((r) => ({ value: r.code, label: r.name, title: r.remark || undefined }))}
                    placeholder={t('channels.select_dispatch_rule', '选择调用规则')}
                  />
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    {comfyuiDispatchRules.find((r) => r.code === (configObj.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT))?.remark
                      || t('channels.comfyui_multi_node_hint', '可多选节点；每次请求按规则选一台')}
                  </Text>
                </div>
              )}

              {items.length === 0 ? (
                <div style={{ padding: '40px 0', textAlign: 'center', color: 'var(--text-secondary)' }}>
                  {upstreamTab === 'comfyui'
                    ? t('channels.comfyui_add_node_hint', '请先在「站点插件 → ComfyUI 接入」中新增服务节点')
                    : t('channels.no_matching_upstream_configs', '暂无匹配的上游渠道配置')}
                </div>
              ) : (
                <div style={{
                  maxHeight: 'calc(100vh - 320px)',
                  minHeight: '400px',
                  overflowY: 'auto',
                  paddingRight: 4,
                }}>
                  <Space vertical style={{ width: '100%' }} size={4}>
                    {items.map((item) => {
                      let isSelected = false;
                      const cardTitle = item.name;
                      let cardSubtitle = '';
                      let extraTag = null;
                      const isConfigDisabled = (upstreamTab === 'preset' && (item.status ?? 1) !== 1)
                        || (upstreamTab === 'comfyui' && item.is_active !== 1);

                      if (upstreamTab === 'preset') {
                        isSelected = currentPreset === item.id;
                        cardSubtitle = item.yid ? `YID: ${item.yid}` : 'YID: -';
                        extraTag = (
                          <Space size={4} style={{ alignItems: 'center' }}>
                            {isConfigDisabled && <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('common.disabled', '已禁用')}</Tag>}
                            <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{item.provider_type}</Tag>
                            {renderUpstreamScheduleTags(item, 'sm', true)}
                          </Space>
                        );
                      } else if (upstreamTab === 'volcengine_enhance') {
                        isSelected = configObj.volcengine_enhance_credential_id === item.id;
                        cardSubtitle = t('channels.base_url_prefix', '基址: {{url}}', { url: item.base_url || '-' });
                        extraTag = <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.volc_credential_tag', '火山凭证')}</Tag>;
                      } else if (upstreamTab === 'comfyui') {
                        const selectedIds = parseComfyuiServerIds(configObj);
                        isSelected = selectedIds.includes(item.id);
                        cardSubtitle = item.base_url ? t('channels.base_url_prefix', '基址: {{url}}', { url: item.base_url }) : '';
                        extraTag = (
                          <Space size={4}>
                            {item.is_active !== 1 && <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#71717a' : '#a1a1aa', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.stopped_tag', '停用')}</Tag>}
                            <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.priority_colon', '优先级: {{val}}', { val: item.priority ?? 0 })}</Tag>
                            <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.weight_colon', '权重: {{val}}', { val: item.weight ?? 1 })}</Tag>
                            <Tag style={{ margin: 0, fontSize: 11, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>{t('channels.service_node_tag', '服务节点')}</Tag>
                          </Space>
                        );
                      }

                      return (
                        <div
                          key={item.id}
                          onClick={() => {
                            if (upstreamTab === 'preset') {
                              const isHa = item.provider_type === 'high_availability_group';
                              if (!isHa) {
                                setSelectedSubChannelAids([]);
                              }
                              const eff = computeEffectiveUpstreamSchedule(item, configObj);
                              const currentCat = categoryIdRef.current;
                              form.setFieldsValue({
                                preset_id: item.id,
                                rate: eff.rate,
                                priority: eff.priority,
                                weight: eff.weight,
                                provider_type: item.provider_type || 'custom',
                              });
                              const targetCatId = (Array.isArray(item.category_ids) && item.category_ids.length > 0)
                                ? item.category_ids[0]
                                : item.category_id;
                              if (currentCat == null && targetCatId) {
                                categoryIdRef.current = targetCatId;
                                form.setFieldsValue({ category_id: targetCatId });
                              }
                            } else {
                              setSelectedSubChannelAids([]);
                              if (upstreamTab === 'volcengine_enhance') {
                                form.setFieldsValue({
                                  preset_id: null,
                                  provider_type: 'volcengine',
                                });
                                setConfigObj(prev => {
                                  const { comfyui_workflow_id, comfyui_server_id, comfyui_server_ids, comfyui_dispatch, ...rest } = prev;
                                  return { ...rest, volcengine_enhance_credential_id: item.id };
                                });
                              } else if (upstreamTab === 'comfyui') {
                                const selectedIds = parseComfyuiServerIds(configObj);
                                const next = selectedIds.includes(item.id)
                                  ? selectedIds.filter((id: number) => id !== item.id)
                                  : [...selectedIds, item.id];
                                form.setFieldsValue({
                                  preset_id: null,
                                  provider_type: next.length ? 'comfyui' : 'custom',
                                });
                                setConfigObj(prev => {
                                  const { volcengine_enhance_credential_id, comfyui_workflow_id, comfyui_server_id, comfyui_server_ids, ...rest } = prev;
                                  return {
                                    ...rest,
                                    comfyui_server_ids: next,
                                    comfyui_server_id: next[0],
                                    comfyui_dispatch: prev.comfyui_dispatch || COMFYUI_DISPATCH_DEFAULT,
                                  };
                                });
                              }
                            }
                          }}
                          style={{
                            padding: '6px 10px',
                            borderRadius: 6,
                            border: isSelected ? '1px solid #91caff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'),
                            background: isSelected ? (isLight ? 'rgba(22,119,255,0.08)' : 'rgba(22,119,255,0.15)') : 'transparent',
                            cursor: 'pointer',
                            opacity: isConfigDisabled ? 0.75 : 1,
                            display: 'flex',
                            justifyContent: 'space-between',
                            alignItems: 'center',
                            transition: 'all 0.15s',
                          }}
                        >
                          <div style={{ flex: 1, display: 'flex', alignItems: 'center', minWidth: 0, gap: 8 }}>
                            <span style={{ fontWeight: 600, fontSize: 13, color: isSelected ? 'var(--text)' : 'inherit', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                              {cardTitle}
                            </span>
                            {upstreamTab === 'preset' ? (
                              <Typography.Text keyboard style={{ color: 'var(--text-secondary)', fontSize: 11, margin: 0 }}>
                                {item.yid ? `YID: ${item.yid}` : 'YID: -'}
                              </Typography.Text>
                            ) : (
                              <span style={{ fontSize: 11, color: 'var(--text-secondary)', whiteSpace: 'nowrap' }}>
                                {cardSubtitle}
                              </span>
                            )}
                          </div>
                          <div style={{ flexShrink: 0, display: 'flex', alignItems: 'center' }}>
                            {extraTag}
                          </div>
                        </div>
                      );
                    })}
                  </Space>
                </div>
              )}
            </>
          );
        }}
      </Form.Item>
    </div>
  );
};

interface QuickEditScheduleModalProps {
  isLight: boolean;
  open: boolean;
  loading: boolean;
  target: any;
  form: FormInstance;
  onCancel: () => void;
  onReset: () => void;
  onSave: () => void;
}

export const QuickEditScheduleModal: React.FC<QuickEditScheduleModalProps> = ({
  isLight,
  open,
  loading,
  target,
  form,
  onCancel,
  onReset,
  onSave,
}) => {
  const { t } = useTranslation();
  return (
  <Modal
    title={
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
        <EditOutlined style={{ fontSize: 15 }} />
        <span>{t('channels.quick_edit_schedule_title', '配置上游渠道调度参数（当前渠道组）')}</span>
        {target?.name && (
          <Tag style={{ margin: 0, borderRadius: 4, background: isLight ? '#f4f4f5' : '#27272a', color: isLight ? '#18181b' : '#f4f4f5', border: `1px solid ${isLight ? '#e4e4e7' : '#3f3f46'}` }}>
            {target.name}
          </Tag>
        )}
        {target?.yid && (
          <Typography.Text keyboard style={{ color: 'var(--text-secondary)', fontSize: 11, margin: 0 }}>
            YID: {target.yid}
          </Typography.Text>
        )}
      </div>
    }
    open={open}
    onCancel={onCancel}
    footer={[
      <Button key="reset" disabled={loading} onClick={onReset}>
        {t('channels.restore_default', '恢复默认')}
      </Button>,
      <Button key="cancel" disabled={loading} onClick={onCancel}>
        {t('common.cancel', '取消')}
      </Button>,
      <Button key="ok" type="primary" loading={loading} onClick={onSave}>
        {t('common.save', '保存')}
      </Button>,
    ]}
    width={680}
    destroyOnClose
    styles={{
      header: {
        background: 'transparent',
        borderBottom: `1px solid ${isLight ? '#f4f4f5' : '#27272a'}`,
        paddingBottom: 12,
      },
      body: {
        paddingTop: 16,
        paddingBottom: 8,
      },
      footer: {
        borderTop: `1px solid ${isLight ? '#f4f4f5' : '#27272a'}`,
        paddingTop: 12,
      },
    }}
  >
    {target && (
      <div
        style={{
          marginBottom: 14,
          padding: '8px 12px',
          borderRadius: 6,
          background: isLight ? '#f4f4f5' : 'rgba(255,255,255,0.04)',
          border: `1px solid ${isLight ? '#e4e4e7' : 'rgba(255,255,255,0.08)'}`,
          fontSize: 12,
          color: 'var(--text-secondary)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 8,
        }}
      >
        <span>
          {t('channels.default_params_prefix', '默认参数：优先级')} <b>{target.priority ?? 0}</b> ｜ {t('channels.weight', '权重')} <b>{target.weight ?? 1}</b> ｜ RPM <b>{t('channels.unlimited_zero', '不限(0)')}</b>（{t('channels.rate_label', '倍率')} <b>{target.rate ?? 1.0}x</b> {t('channels.global_unified', '全局统一')}）
        </span>
        <span style={{ fontSize: 11 }}>
          {t('channels.group_schedule_override_hint', '支持按渠道分组独立设置优先级、权重与每分钟请求上限，未修改项自动继承默认')}
        </span>
      </div>
    )}
    <Form form={form} layout="vertical">
      <Row gutter={12} wrap={false}>
        <Col flex="1">
          <Form.Item
            name="rate"
            label={<span style={{ fontWeight: 500, fontSize: 13, whiteSpace: 'nowrap' }}>{t('channels.channel_rate_label', '渠道倍率 (Rate)')}</span>}
            tooltip={t('channels.channel_rate_global_tip', '渠道倍率由上游配置全局统一决定，不可针对不同渠道分组单独设置')}
            style={{ marginBottom: 0 }}
          >
            <InputNumber
              min={0}
              step={0.1}
              disabled
              style={{ width: '100%', borderRadius: 6 }}
              placeholder="1.0"
              addonAfter="x"
            />
          </Form.Item>
        </Col>
        <Col flex="1">
          <Form.Item
            name="priority"
            label={<span style={{ fontWeight: 500, fontSize: 13, whiteSpace: 'nowrap' }}>{t('channels.schedule_priority_label', '调度优先级 (Priority)')}</span>}
            tooltip={t('channels.schedule_priority_field_tip', '当前渠道分组下的调度优先级；数字越大优先级越高')}
            rules={[{ required: true, message: t('channels.enter_priority', '请输入优先级') }]}
            style={{ marginBottom: 0 }}
          >
            <InputNumber
              step={1}
              style={{ width: '100%', borderRadius: 6 }}
              placeholder="0"
            />
          </Form.Item>
        </Col>
        <Col flex="1">
          <Form.Item
            name="weight"
            label={<span style={{ fontWeight: 500, fontSize: 13, whiteSpace: 'nowrap' }}>{t('channels.dispatch_weight_label', '分流权重 (Weight)')}</span>}
            tooltip={t('channels.dispatch_weight_field_tip', '当前渠道分组下同一优先级的分流权重比例，必须大于等于 1')}
            rules={[{ required: true, message: t('channels.enter_weight', '请输入权重') }]}
            style={{ marginBottom: 0 }}
          >
            <InputNumber
              min={1}
              step={1}
              style={{ width: '100%', borderRadius: 6 }}
              placeholder="1"
            />
          </Form.Item>
        </Col>
        <Col flex="1">
          <Form.Item
            name="rpm_limit"
            label={<span style={{ fontWeight: 500, fontSize: 13, whiteSpace: 'nowrap' }}>{t('channels.rpm_limit_label', '每分钟上限 (RPM)')}</span>}
            tooltip={t('channels.rpm_limit_field_tip', '0 表示不限制；设置 >0（如 3）时按 60 秒滑动窗口计数，同优先级优先选剩余配额最多的子渠道，满额自动跳过切备选且不触发故障熔断')}
            style={{ marginBottom: 0 }}
          >
            <InputNumber
              min={0}
              max={100000}
              step={1}
              style={{ width: '100%', borderRadius: 6 }}
              placeholder={t('channels.rpm_limit_placeholder', '0 (不限)')}
              addonAfter={t('channels.per_minute_unit', '/分')}
            />
          </Form.Item>
        </Col>
      </Row>
    </Form>
  </Modal>
  );
};
