/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Switch, Radio, Typography, Input, Select, Button } from 'antd';
import { SaveOutlined, PlusOutlined, DeleteOutlined } from '@ant-design/icons';
import type { AdvancedNodesConfig } from './PlaygroundAdvancedNodesTab';

const { Text } = Typography;

export interface PlaygroundAgentConfigTabProps {
  config: AdvancedNodesConfig;
  onChange: React.Dispatch<React.SetStateAction<AdvancedNodesConfig>>;
  pgModels: any[];
  savingPlayground: boolean;
  onSavePlaygroundConfig: () => void;
  _isLight: boolean;
}

export const PlaygroundAgentConfigTab: React.FC<PlaygroundAgentConfigTabProps> = ({
  config,
  onChange,
  pgModels,
  savingPlayground,
  onSavePlaygroundConfig,
  _isLight,
}) => {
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

  const isEnabled = !!config.agent_mode_enabled;
  const presets = config.agent_preset_prompts || [];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
      {/* 功能总控 Card */}
      <div style={cardStyle}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
          <div>
            <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 16, fontWeight: 600 }}>
              开启智能体模式高级功能
            </div>
            <div style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 13, marginTop: 4 }}>
              开启后，用户在创作中心左上角和右下角的菜单中可以切换到「AI智能体模式」，并支持高级智能体操作。
            </div>
          </div>
          <Switch
            checked={isEnabled}
            onChange={(checked) => update({ agent_mode_enabled: checked })}
            style={{ transform: 'scale(1.1)' }}
          />
        </div>
      </div>

      {/* 视频生成模式选择 Card (总开关开启时可用) */}
      <div
        style={{
          ...cardStyle,
          opacity: isEnabled ? 1 : 0.6,
          pointerEvents: isEnabled ? 'auto' : 'none',
        }}
      >
        <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 15, fontWeight: 600, marginBottom: 16 }}>
          智能体操作视频生成模式
        </div>
        <Radio.Group
          value={config.agent_video_mode || 'track'}
          onChange={(e) => update({ agent_video_mode: e.target.value })}
          style={{ width: '100%', display: 'flex', flexDirection: 'column', gap: 16 }}
        >
          {[
            {
              value: 'track',
              title: '操作轨迹视频生成',
              desc: '智能体根据用户在创作中心画布上的一系列节点操作轨迹，自动渲染生成连贯性操作视频',
            },
            {
              value: 'autonomous',
              title: '自主决策视频生成',
              desc: '智能体根据用户的输入指令，自主进行规划、点击操作节点并合成最终的演示生成视频',
            },
            {
              value: 'interactive',
              title: '交互录制视频生成',
              desc: '智能体实时响应交互，捕获当前画布视口的内容并以录屏形式导出高质量操作演示视频',
            },
          ].map((mode) => (
            <Radio key={mode.value} value={mode.value} style={{ display: 'flex', alignItems: 'flex-start', margin: 0 }}>
              <div style={{ marginLeft: 8 }}>
                <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', display: 'block', fontSize: 14 }}>
                  {mode.title}
                </Text>
                <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 4 }}>
                  {mode.desc}
                </Text>
              </div>
            </Radio>
          ))}
        </Radio.Group>
      </div>

      {/* 对话界面高度自定义配置 Card */}
      <div
        style={{
          ...cardStyle,
          opacity: isEnabled ? 1 : 0.6,
          pointerEvents: isEnabled ? 'auto' : 'none',
        }}
      >
        <div style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 15, fontWeight: 600, marginBottom: 16 }}>
          对话沉浸式界面配置
        </div>

        <div style={{ marginBottom: 16 }}>
          <div style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 13, marginBottom: 8 }}>
            欢迎语大标题 (默认: Start a conversation)
          </div>
          <Input
            placeholder="Start a conversation"
            value={config.agent_welcome_title || ''}
            onChange={(e) => update({ agent_welcome_title: e.target.value })}
          />
        </div>

        <div style={{ marginBottom: 16 }}>
          <div style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 13, marginBottom: 8 }}>
            欢迎语副标题 (默认: I can help you design, and optimise your creative workflow.)
          </div>
          <Input
            placeholder="I can help you design, and optimise your creative workflow."
            value={config.agent_welcome_desc || ''}
            onChange={(e) => update({ agent_welcome_desc: e.target.value })}
          />
        </div>

        <div style={{ marginBottom: 16 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <div style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 13 }}>
              智能体系统提示词 (限定使用范围)
            </div>
            <Button
              size="small"
              onClick={() =>
                update({
                  agent_system_prompt:
                    '你是一个专业的创作中心 AI 智能体，专为辅助用户制作图片和视频而设计。你的主要任务是根据用户的需求，通过对话理解他们的意图，并利用站点提供的内置节点帮助用户自动搭建工作流，最终用户只需点击生成即可完成创作。\n\n【限定使用范围】\n1. 只能回答与图片制作、视频生成、创意设计相关的创作类问题。\n2. 对于任何超出创作中心和音视频/图片生成范畴的话题（如政治、编程、代码、常识问答等），请礼貌地拒绝，并引导用户回到图像/视频创作上。\n3. 保持热情、专业，并引导用户提供更具体的画面描述以优化生成效果。',
                })
              }
            >
              填入 Hermes 风格默认提示词
            </Button>
          </div>
          <Input.TextArea
            autoSize={{ minRows: 4, maxRows: 8 }}
            placeholder="请在此输入限定智能体行为和范围的 System Prompt。如果不填则使用系统全局默认配置。"
            value={config.agent_system_prompt || ''}
            onChange={(e) => update({ agent_system_prompt: e.target.value })}
          />
        </div>

        <div style={{ marginBottom: 16 }}>
          <div style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 13, marginBottom: 8 }}>
            智能体对话大模型 (多选)
          </div>
          <Select
            mode="multiple"
            style={{ width: '100%' }}
            placeholder="请选择智能体聊天可选的大模型"
            value={config.agent_chat_models || []}
            onChange={(models) => update({ agent_chat_models: models })}
            options={pgModels
              .filter(
                (m) =>
                  m.scheme_type === 'chat' ||
                  m.type_name?.includes('聊天') ||
                  m.type_name?.includes('对话'),
              )
              .map((m) => ({ label: m.name, value: m.mid }))}
          />
        </div>

        <div>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
            <div style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', fontSize: 13 }}>
              预设引导提示词 (将展示为对话框上方的点击卡片)
            </div>
            <Button
              size="small"
              onClick={() =>
                update({
                  agent_preset_prompts: [
                    { icon: '🎬', text: '我想制作一段赛博朋克风格的科幻视频' },
                    { icon: '👩', text: '帮我生成一张极具质感的人像照片' },
                    { icon: '🎨', text: '根据我的描述设计一个 3D IP 盲盒角色' },
                  ],
                })
              }
            >
              填入 Hermes 风格预设卡片
            </Button>
          </div>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
            {presets.map((prompt, index) => (
              <div key={index} style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                <Input
                  placeholder="图标 (如 🖼️)"
                  style={{ width: 80 }}
                  value={prompt.icon}
                  onChange={(e) => {
                    const next = [...presets];
                    next[index] = { ...next[index], icon: e.target.value };
                    update({ agent_preset_prompts: next });
                  }}
                />
                <Input
                  placeholder="提示词内容 (如 Create a product shot...)"
                  value={prompt.text}
                  onChange={(e) => {
                    const next = [...presets];
                    next[index] = { ...next[index], text: e.target.value };
                    update({ agent_preset_prompts: next });
                  }}
                />
                <Button
                  danger
                  type="text"
                  icon={<DeleteOutlined />}
                  onClick={() => {
                    const next = [...presets];
                    next.splice(index, 1);
                    update({ agent_preset_prompts: next });
                  }}
                />
              </div>
            ))}
            <Button
              type="dashed"
              icon={<PlusOutlined />}
              onClick={() => {
                update({ agent_preset_prompts: [...presets, { icon: '', text: '' }] });
              }}
              style={{ width: '100%', marginTop: 8 }}
            >
              添加预设提示词
            </Button>
          </div>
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
          保存智能体配置
        </Button>
      </div>
    </div>
  );
};
