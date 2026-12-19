/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Switch, Space, InputNumber, Button, Tooltip } from 'antd';
import { SaveOutlined } from '@ant-design/icons';
import { useNavigate } from 'react-router-dom';

export interface AdvancedNodesConfig {
  enabled?: boolean;
  instance_limit?: number;
  unified_limit_enabled?: boolean;
  unified_limit_value?: number;
  preview_limit?: number;
  preview_enabled?: boolean;
  prompt_limit?: number;
  prompt_enabled?: boolean;
  ai_video_limit?: number;
  ai_video_enabled?: boolean;
  ai_super_reality_enabled?: boolean;
  ai_image_limit?: number;
  ai_image_enabled?: boolean;
  agent_limit?: number;
  agent_enabled?: boolean;
  volc_enhance_limit?: number;
  volc_enhance_enabled?: boolean;
  director_enabled?: boolean;
  presets_enabled?: boolean;
  ai_audio_enabled?: boolean;
  asset_enabled?: boolean;
  opbar_enabled?: boolean;
  opbar_node_shortcuts_enabled?: boolean;
  opbar_move_enabled?: boolean;
  opbar_section_enabled?: boolean;
  opbar_auto_layout_enabled?: boolean;
  opbar_shortcuts_enabled?: boolean;
  opbar_ai_image_enabled?: boolean;
  opbar_ai_video_enabled?: boolean;
  opbar_ai_super_reality_enabled?: boolean;
  opbar_prompt_enabled?: boolean;
  opbar_asset_enabled?: boolean;
  opbar_director_enabled?: boolean;
  ui_dag_run_enabled?: boolean;
  ui_template_io_enabled?: boolean;
  ui_rail_nodes_enabled?: boolean;
  ui_rail_assets_enabled?: boolean;
  ui_canvas_settings_enabled?: boolean;
  ui_minimap_enabled?: boolean;
  ui_multi_toolbar_enabled?: boolean;
  ui_empty_guide_enabled?: boolean;
  ui_empty_blank_canvas_enabled?: boolean;
  ui_empty_ai_image_enabled?: boolean;
  ui_empty_ai_video_enabled?: boolean;
  ui_empty_ai_super_reality_enabled?: boolean;
  ui_empty_prompt_enabled?: boolean;
  ui_empty_asset_enabled?: boolean;
  ui_empty_director_enabled?: boolean;
  agent_mode_enabled?: boolean;
  agent_video_mode?: string;
  agent_welcome_title?: string;
  agent_welcome_desc?: string;
  agent_system_prompt?: string;
  agent_preset_prompts?: Array<{ icon: string; text: string }>;
  agent_chat_models?: string[];
}

export interface PlaygroundAdvancedNodesTabProps {
  config: AdvancedNodesConfig;
  onChange: React.Dispatch<React.SetStateAction<AdvancedNodesConfig>>;
  volcEnhancePluginActive: boolean;
  savingPlayground: boolean;
  onSavePlaygroundConfig: () => void;
  adminPath: string;
  _isLight: boolean;
}

export const PlaygroundAdvancedNodesTab: React.FC<PlaygroundAdvancedNodesTabProps> = ({
  config,
  onChange,
  volcEnhancePluginActive,
  savingPlayground,
  onSavePlaygroundConfig,
  adminPath,
  _isLight,
}) => {
  const navigate = useNavigate();

  const update = (patch: Partial<AdvancedNodesConfig>) => {
    onChange((prev) => ({ ...prev, ...patch }));
  };

  const cardStyle: React.CSSProperties = {
    background: _isLight ? '#fff' : '#141414',
    borderRadius: 12,
    padding: '24px',
    border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
    boxShadow: _isLight ? '0 2px 8px rgba(0,0,0,0.02)' : '0 2px 8px rgba(0,0,0,0.2)',
    transition: 'all 0.3s ease',
  };

  const isUnified = !!config.unified_limit_enabled;
  const unifiedVal = config.unified_limit_value ?? 10;

  const nodeItems = [
    {
      title: '预览节点',
      tag: '系统节点',
      tagColor: '#52c41a',
      tagBg: 'rgba(82,196,26,0.1)',
      tagBorder: 'rgba(82,196,26,0.2)',
      desc: '生成当前素材的快速缩略图、比例预览和预览文件。',
      enabled: config.preview_enabled !== false,
      onToggle: (v: boolean) => update({ preview_enabled: v }),
      limit: isUnified ? unifiedVal : (config.preview_limit ?? 10),
      onLimit: (v: number) => update({ preview_limit: v }),
      disabled: false,
    },
    {
      title: '提示词节点',
      tag: '系统节点',
      tagColor: '#52c41a',
      tagBg: 'rgba(82,196,26,0.1)',
      tagBorder: 'rgba(82,196,26,0.2)',
      desc: '在画布上建立并管理专门的文本提示词编辑区域。',
      enabled: config.prompt_enabled !== false,
      onToggle: (v: boolean) => update({ prompt_enabled: v }),
      limit: isUnified ? unifiedVal : (config.prompt_limit ?? 10),
      onLimit: (v: number) => update({ prompt_limit: v }),
      disabled: false,
    },
    {
      title: 'AI视频节点',
      tag: '系统节点',
      tagColor: '#52c41a',
      tagBg: 'rgba(82,196,26,0.1)',
      tagBorder: 'rgba(82,196,26,0.2)',
      desc: '运行AI生成算法以生成或编辑视频。',
      enabled: config.ai_video_enabled !== false,
      onToggle: (v: boolean) => update({ ai_video_enabled: v }),
      limit: isUnified ? unifiedVal : (config.ai_video_limit ?? 10),
      onLimit: (v: number) => update({ ai_video_limit: v }),
      disabled: false,
    },
    {
      title: 'AI图片节点',
      tag: '系统节点',
      tagColor: '#52c41a',
      tagBg: 'rgba(82,196,26,0.1)',
      tagBorder: 'rgba(82,196,26,0.2)',
      desc: '运行AI生成算法以生成或编辑图像。',
      enabled: config.ai_image_enabled !== false,
      onToggle: (v: boolean) => update({ ai_image_enabled: v }),
      limit: isUnified ? unifiedVal : (config.ai_image_limit ?? 10),
      onLimit: (v: number) => update({ ai_image_limit: v }),
      disabled: false,
    },
    {
      title: 'Agent智能体',
      tag: '增强节点',
      tagColor: '#1890ff',
      tagBg: 'rgba(24,144,255,0.1)',
      tagBorder: 'rgba(24,144,255,0.2)',
      desc: '在画布上建立独立智能体对话，支持设定系统提示词并执行特定角色流式响应。',
      enabled: !!config.agent_enabled,
      onToggle: (v: boolean) => update({ agent_enabled: v }),
      limit: isUnified ? unifiedVal : (config.agent_limit ?? 10),
      onLimit: (v: number) => update({ agent_limit: v }),
      disabled: false,
    },
    {
      title: '火山画质增强',
      tag: '增强节点',
      tagColor: '#1890ff',
      tagBg: 'rgba(24,144,255,0.1)',
      tagBorder: 'rgba(24,144,255,0.2)',
      desc: '通过接入火山引擎 MediaKit 进行视频或图片的超分辨率、插帧及智能修复。',
      enabled: !!config.volc_enhance_enabled,
      onToggle: (v: boolean) => update({ volc_enhance_enabled: v }),
      limit: isUnified ? unifiedVal : (config.volc_enhance_limit ?? 10),
      onLimit: (v: number) => update({ volc_enhance_limit: v }),
      disabled: !volcEnhancePluginActive,
      isVolc: true,
    },
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      {/* 功能总控 Card */}
      <div style={cardStyle}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
          <div>
            <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 16, fontWeight: 600 }}>开启高级节点功能</div>
            <div style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 13, marginTop: 4 }}>
              开启后，用户在创作中心画布上点击选中的图片或视频素材时，可以追加高级操作节点进行处理。
            </div>
          </div>
          <Switch
            checked={!!config.enabled}
            onChange={(checked) => update({ enabled: checked })}
            style={{ transform: 'scale(1.1)' }}
          />
        </div>
      </div>

      {/* 基础实例设置 */}
      <div style={cardStyle}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <div>
            <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 16, fontWeight: 600 }}>基础素材实例上限</div>
            <div style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 13, marginTop: 4 }}>
              设置在创作中心画布上最多可以存在的图片或视频基础素材节点的数量。
            </div>
          </div>
          <Space>
            <span style={{ fontSize: 13, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>数量上限</span>
            <InputNumber
              size="middle"
              min={1}
              max={1000}
              value={config.instance_limit ?? 50}
              onChange={(val) => update({ instance_limit: val || 50 })}
            />
          </Space>
        </div>
      </div>

      {/* 节点列表 Card (总开关开启时可用) */}
      <div
        style={{
          ...cardStyle,
          opacity: config.enabled ? 1 : 0.6,
          pointerEvents: config.enabled ? 'auto' : 'none',
        }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 16 }}>
          <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 15, fontWeight: 600 }}>可用的节点列表</div>
          <Space>
            <span style={{ fontSize: 13, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>一键统一配置上限</span>
            <Switch
              size="small"
              checked={isUnified}
              onChange={(checked) => update({ unified_limit_enabled: checked })}
            />
            {isUnified && (
              <InputNumber
                size="small"
                min={1}
                max={100}
                value={unifiedVal}
                onChange={(val) => update({ unified_limit_value: val || 10 })}
              />
            )}
          </Space>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          {nodeItems.map((item) => (
            <div
              key={item.title}
              style={{
                background: _isLight ? 'rgba(0,0,0,0.01)' : 'rgba(255,255,255,0.02)',
                border: _isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)',
                borderRadius: 8,
                padding: '16px',
                transition: 'all 0.2s',
                opacity: item.disabled ? 0.85 : 1,
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <span style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14, fontWeight: 500 }}>{item.title}</span>
                    <span
                      style={{
                        fontSize: 11,
                        background: item.tagBg,
                        color: item.tagColor,
                        border: `1px solid ${item.tagBorder}`,
                        borderRadius: 4,
                        padding: '1px 6px',
                        fontWeight: 500,
                      }}
                    >
                      {item.tag}
                    </span>
                  </div>
                  <div style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginTop: 4 }}>
                    {item.desc}
                  </div>
                </div>
                <Space size="large">
                  <Space>
                    <span style={{ fontSize: 13, color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)' }}>数量上限</span>
                    <InputNumber
                      size="small"
                      min={1}
                      max={100}
                      value={item.limit}
                      onChange={(val) => item.onLimit(val || 10)}
                      disabled={isUnified || item.disabled}
                    />
                  </Space>
                  {item.isVolc ? (
                    <Tooltip title={item.disabled ? '依赖的前置“AI MediaKit火山引擎画质增加插件”未开启' : ''}>
                      <Switch
                        checked={item.enabled}
                        onChange={item.onToggle}
                        disabled={item.disabled}
                        size="small"
                      />
                    </Tooltip>
                  ) : (
                    <Switch
                      checked={item.enabled}
                      onChange={item.onToggle}
                      size="small"
                    />
                  )}
                </Space>
              </div>

              {item.isVolc && item.disabled && (
                <div
                  style={{
                    marginTop: 12,
                    background: _isLight ? 'rgba(250,173,20,0.06)' : 'rgba(250,173,20,0.1)',
                    border: '1px solid rgba(250,173,20,0.2)',
                    borderRadius: 6,
                    padding: '8px 12px',
                    fontSize: 12,
                    color: _isLight ? '#d46b08' : '#e08f23',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                  }}
                >
                  <span>⚠️ 该功能依赖 <strong>AI MediaKit火山引擎画质增加插件</strong>，检测到当前未启用。</span>
                  <a
                    href={`/${adminPath}/plugins`}
                    onClick={(e) => {
                      e.preventDefault();
                      navigate(`/${adminPath}/plugins`);
                    }}
                    style={{ color: '#1890ff', fontWeight: 500, cursor: 'pointer', textDecoration: 'underline' }}
                  >
                    去开启插件
                  </a>
                </div>
              )}
            </div>
          ))}
        </div>
      </div>

      {/* 保存按钮卡片 */}
      <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 8 }}>
        <Button
          type="primary"
          loading={savingPlayground}
          onClick={onSavePlaygroundConfig}
          icon={<SaveOutlined />}
        >
          保存高级节点配置
        </Button>
      </div>
    </div>
  );
};
