/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import {
  Tag,
  Input,
  Select,
  Button,
  Modal,
  Drawer,
  Radio,
  Typography,
  Divider,
  message,
} from 'antd';
import {
  SaveOutlined,
  PlusOutlined,
  EditOutlined,
  ReloadOutlined,
  DeleteOutlined,
  ApiOutlined,
  ArrowUpOutlined,
  ArrowDownOutlined,
  VideoCameraOutlined,
  PictureOutlined,
  AppstoreOutlined,
} from '@ant-design/icons';
import { adminRequest as request } from '../../../../utils/request';
import SchemeIoEditor, {
  ensureSchemeIoDefaults,
} from '../../components/SchemeIoEditor';
import { validateSchemeIoForSave } from '../../components/scheme/schemeIo';

const { Text } = Typography;

const SCHEME_CONTROL_TYPE_OPTIONS = [
  { label: 'Input 文本', value: 'input' },
  { label: 'Radio 单选', value: 'radio' },
  { label: 'Select 下拉', value: 'select' },
  { label: 'Switch 开关', value: 'switch' },
  { label: 'Slider 滑块', value: 'slider' },
];

export interface PlaygroundLegacySchemesTabProps {
  name?: string;
  isLight: boolean;
  onSchemesChange?: (schemes: any[]) => void;
  onDefaultSchemesChange?: (defaults: any[]) => void;
}

export const PlaygroundLegacySchemesTab: React.FC<PlaygroundLegacySchemesTabProps> = ({
  name = 'playground',
  isLight,
  onSchemesChange,
  onDefaultSchemesChange,
}) => {
  const [schemeList, setSchemeList] = useState<any[]>([]);
  const [defaultSchemeList, setDefaultSchemeList] = useState<any[]>([]);
  const [savingSchemes, setSavingSchemes] = useState(false);
  const [schemeEditVisible, setSchemeEditVisible] = useState(false);
  const [editingScheme, setEditingScheme] = useState<any>(null);
  const [editingSchemeIndex, setEditingSchemeIndex] = useState<number>(-1);
  const [schemeIoEditVisible, setSchemeIoEditVisible] = useState(false);
  const [editingIoScheme, setEditingIoScheme] = useState<any>(null);
  const [editingIoSchemeIndex, setEditingIoSchemeIndex] = useState<number>(-1);
  const [pgSchemeTypeFilter, setPgSchemeTypeFilter] = useState('all');

  const fetchSchemeList = async () => {
    try {
      const res = await (request.get(`/plugins/${name}/playground-schemes`) as Promise<any>);
      if (res.schemes) {
        setSchemeList(res.schemes);
        onSchemesChange?.(res.schemes);
      }
      if (res.defaults) {
        setDefaultSchemeList(res.defaults);
        onDefaultSchemesChange?.(res.defaults);
      }
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    if (name) {
      fetchSchemeList();
    }
  }, [name]);

  const handleSaveAllSchemes = async () => {
    try {
      setSavingSchemes(true);
      await request.post(`/plugins/${name}/playground-schemes`, { schemes: schemeList });
      message.success('方案配置已保存');
    } catch (e) {
      console.error(e);
      message.error('保存失败');
    } finally {
      setSavingSchemes(false);
    }
  };

  const handleAddScheme = () => {
    const params: any[] = [
      { key: 'ratio', label: '画面比例', type: 'radio', data_type: 'string', options: ['16:9', '9:16', '1:1'], default: '16:9' },
      { key: 'resolution', label: '分辨率', type: 'select', data_type: 'string', options: ['720p', '1080p', '4k'], default: '1080p' },
      { key: 'duration', label: '时长', type: 'slider', data_type: 'integer', min: 1, max: 60, step: 1, default: 5 },
      { key: 'watermark', label: '水印', type: 'switch', data_type: 'boolean', default: false },
    ];
    const newScheme = ensureSchemeIoDefaults({
      id: `custom_${Date.now()}`,
      name: '新方案',
      type: 'video',
      is_builtin: false,
      description: '',
      params,
    });
    setEditingScheme(newScheme);
    setEditingSchemeIndex(-1);
    setSchemeEditVisible(true);
  };

  const handleEditScheme = (scheme: any, index: number) => {
    setEditingScheme(JSON.parse(JSON.stringify(scheme)));
    setEditingSchemeIndex(index);
    setSchemeEditVisible(true);
  };

  const handleEditSchemeIo = (scheme: any, index: number) => {
    if (scheme.type !== 'image' && scheme.type !== 'video') {
      message.info('仅图片、视频方案支持 IO 配置');
      return;
    }
    const cloned = ensureSchemeIoDefaults(JSON.parse(JSON.stringify(scheme)));
    setEditingIoScheme(cloned);
    setEditingIoSchemeIndex(index);
    setSchemeIoEditVisible(true);
  };

  const handleDeleteScheme = (index: number) => {
    const next = schemeList.filter((_, i) => i !== index);
    setSchemeList(next);
    onSchemesChange?.(next);
    message.success('方案已删除，请点击保存生效');
  };

  const handleResetScheme = (index: number) => {
    const current = schemeList[index];
    const defaultOne = defaultSchemeList.find((d) => d.id === current.id);
    if (!defaultOne) {
      message.warning('未找到该方案的默认配置');
      return;
    }
    Modal.confirm({
      title: '确认重置',
      content: `确定要将方案「${current.name}」重置为系统默认配置吗？自定义参数和 IO 映射都将恢复。`,
      onOk: () => {
        const next = [...schemeList];
        next[index] = ensureSchemeIoDefaults(JSON.parse(JSON.stringify(defaultOne)));
        setSchemeList(next);
        onSchemesChange?.(next);
        message.success('已重置为默认参数与 IO，请记得保存配置');
      },
    });
  };

  const handleSaveSchemeEdit = () => {
    if (!editingScheme) return;
    const next = ensureSchemeIoDefaults({ ...editingScheme });
    let updatedList: any[];
    if (editingSchemeIndex >= 0) {
      updatedList = [...schemeList];
      updatedList[editingSchemeIndex] = next;
    } else {
      updatedList = [...schemeList, next];
    }
    setSchemeList(updatedList);
    onSchemesChange?.(updatedList);
    setSchemeEditVisible(false);
    message.success('方案已更新，请点击保存生效');
  };

  const handleSaveSchemeIo = () => {
    if (!editingIoScheme || editingIoSchemeIndex < 0) return;
    const err = validateSchemeIoForSave(editingIoScheme);
    if (err) {
      message.error(err);
      return;
    }
    const updatedList = [...schemeList];
    updatedList[editingIoSchemeIndex] = {
      ...updatedList[editingIoSchemeIndex],
      inputs: editingIoScheme.inputs,
      outputs: editingIoScheme.outputs,
      params: editingIoScheme.params,
    };
    setSchemeList(updatedList);
    onSchemesChange?.(updatedList);
    setSchemeIoEditVisible(false);
    message.success('IO 配置已更新，请点击保存生效');
  };

  const filteredSchemes = schemeList.filter((s) => {
    if (pgSchemeTypeFilter === 'all') return true;
    return s.type === pgSchemeTypeFilter;
  });

  const actionBtnH = 26;

  return (
    <div>
      <div
        style={{
          background: isLight ? '#fff' : '#141414',
          borderRadius: 8,
          padding: '20px',
          border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          marginBottom: 16,
        }}
      >
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            marginBottom: 16,
            flexWrap: 'wrap',
            gap: 12,
          }}
        >
          <div>
            <Text strong style={{ color: isLight ? '#1f2937' : '#fff', fontSize: 14 }}>
              创作方案列表
            </Text>
            <Text
              style={{
                color: isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)',
                fontSize: 12,
                display: 'block',
                marginTop: 4,
              }}
            >
              配置创作方案及其参数定义，修改后请点击底部或右上角「保存全部方案」。
            </Text>
          </div>
          <div style={{ display: 'flex', gap: 12, alignItems: 'center' }}>
            <Radio.Group
              value={pgSchemeTypeFilter}
              onChange={(e) => setPgSchemeTypeFilter(e.target.value)}
            >
              <Radio.Button value="all">全部</Radio.Button>
              <Radio.Button value="video">视频</Radio.Button>
              <Radio.Button value="image">图片</Radio.Button>
            </Radio.Group>
            <Button type="primary" icon={<PlusOutlined />} onClick={handleAddScheme}>
              新建方案
            </Button>
          </div>
        </div>

        <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {filteredSchemes.map((scheme) => {
            const actualIndex = schemeList.findIndex((s) => s.id === scheme.id);
            return (
              <div
                key={scheme.id}
                style={{
                  padding: '16px 20px',
                  borderRadius: 8,
                  border: isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
                  background: isLight ? '#fff' : '#1a1a1a',
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: 12,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 240 }}>
                  <div
                    style={{
                      width: 36,
                      height: 36,
                      borderRadius: 8,
                      background: isLight ? '#f0f5ff' : '#111d2c',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      color: '#1677ff',
                      fontSize: 18,
                    }}
                  >
                    {scheme.type === 'video' ? (
                      <VideoCameraOutlined />
                    ) : scheme.type === 'image' ? (
                      <PictureOutlined />
                    ) : (
                      <AppstoreOutlined />
                    )}
                  </div>
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <Text strong style={{ fontSize: 14 }}>
                        {scheme.name}
                      </Text>
                      <Tag color={scheme.type === 'video' ? 'purple' : 'cyan'}>
                        {scheme.type}
                      </Tag>
                      {scheme.is_builtin && <Tag color="default">内置</Tag>}
                    </div>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {scheme.description || '暂无描述'} · {scheme.params?.length || 0} 个参数
                    </Text>
                  </div>
                </div>

                <div style={{ display: 'flex', gap: 4, alignItems: 'center' }}>
                  <Button
                    type="text"
                    size="small"
                    icon={<ApiOutlined />}
                    onClick={() => handleEditSchemeIo(scheme, actualIndex)}
                    style={{ color: '#0d9488', padding: '0 4px', height: actionBtnH }}
                  >
                    IO配置
                  </Button>
                  <Button
                    type="text"
                    size="small"
                    icon={<EditOutlined />}
                    onClick={() => handleEditScheme(scheme, actualIndex)}
                    style={{ color: '#1677ff', padding: '0 4px', height: actionBtnH }}
                  >
                    编辑参数
                  </Button>
                  {scheme.is_builtin && (
                    <Button
                      type="text"
                      size="small"
                      icon={<ReloadOutlined />}
                      onClick={() => handleResetScheme(actualIndex)}
                      style={{ color: '#faad14', padding: '0 4px', height: actionBtnH }}
                    >
                      重置默认
                    </Button>
                  )}
                  {!scheme.is_builtin && (
                    <Button
                      type="text"
                      danger
                      size="small"
                      icon={<DeleteOutlined />}
                      onClick={() => handleDeleteScheme(actualIndex)}
                      style={{ padding: '0 4px', height: actionBtnH }}
                    >
                      删除
                    </Button>
                  )}
                </div>
              </div>
            );
          })}
        </div>

        <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 16 }}>
          <Button
            type="primary"
            loading={savingSchemes}
            onClick={handleSaveAllSchemes}
            icon={<SaveOutlined />}
          >
            保存全部方案
          </Button>
        </div>
      </div>

      {/* 编辑方案抽屉 */}
      <Drawer
        title={editingSchemeIndex >= 0 ? `编辑方案: ${editingScheme?.name}` : '新建创作方案'}
        open={schemeEditVisible}
        onClose={() => setSchemeEditVisible(false)}
        width={720}
        extra={
          <Button type="primary" onClick={handleSaveSchemeEdit} icon={<SaveOutlined />}>
            确定
          </Button>
        }
      >
        {editingScheme && (
          <div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16, marginBottom: 16 }}>
              <div>
                <Text type="secondary" style={{ fontSize: 12 }}>方案名称</Text>
                <Input
                  value={editingScheme.name}
                  onChange={(e) => setEditingScheme({ ...editingScheme, name: e.target.value })}
                  style={{ marginTop: 4 }}
                />
              </div>
              <div>
                <Text type="secondary" style={{ fontSize: 12 }}>方案类型</Text>
                <Select
                  value={editingScheme.type}
                  onChange={(v) => setEditingScheme({ ...editingScheme, type: v })}
                  style={{ width: '100%', marginTop: 4 }}
                  options={[
                    { label: '视频 (video)', value: 'video' },
                    { label: '图片 (image)', value: 'image' },
                  ]}
                  disabled={editingScheme.is_builtin}
                />
              </div>
            </div>

            <div style={{ marginBottom: 16 }}>
              <Text type="secondary" style={{ fontSize: 12 }}>方案描述</Text>
              <Input
                value={editingScheme.description}
                onChange={(e) => setEditingScheme({ ...editingScheme, description: e.target.value })}
                style={{ marginTop: 4 }}
              />
            </div>

            <Divider style={{ margin: '16px 0' }} />

            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
              <Text strong style={{ fontSize: 14 }}>参数列表 ({editingScheme.params?.length || 0})</Text>
              <Button
                size="small"
                type="dashed"
                icon={<PlusOutlined />}
                onClick={() => {
                  const newParam = {
                    key: `param_${Date.now()}`,
                    label: '新参数',
                    type: 'input',
                    data_type: 'string',
                    default: '',
                    enabled: true,
                  };
                  setEditingScheme({
                    ...editingScheme,
                    params: [...(editingScheme.params || []), newParam],
                  });
                }}
              >
                添加参数
              </Button>
            </div>

            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              {editingScheme.params?.map((p: any, pIdx: number) => {
                const patchParam = (patch: any) => {
                  const nextParams = [...editingScheme.params];
                  nextParams[pIdx] = { ...nextParams[pIdx], ...patch };
                  setEditingScheme({ ...editingScheme, params: nextParams });
                };

                return (
                  <div
                    key={p.key || pIdx}
                    style={{
                      padding: 12,
                      borderRadius: 6,
                      background: isLight ? '#fafafa' : '#1f1f1f',
                      border: isLight ? '1px solid #f0f0f0' : '1px solid #303030',
                    }}
                  >
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Input
                          size="small"
                          style={{ width: 120, fontWeight: 600 }}
                          value={p.label}
                          onChange={(e) => patchParam({ label: e.target.value })}
                          placeholder="显示标签"
                        />
                        <Input
                          size="small"
                          style={{ width: 120, fontFamily: 'monospace' }}
                          value={p.key}
                          onChange={(e) => patchParam({ key: e.target.value })}
                          placeholder="参数键"
                        />
                        <Select
                          size="small"
                          style={{ width: 110 }}
                          value={p.type}
                          onChange={(v) => patchParam({ type: v })}
                          options={SCHEME_CONTROL_TYPE_OPTIONS}
                        />
                      </div>
                      <div style={{ display: 'flex', gap: 4 }}>
                        <Button
                          type="text"
                          size="small"
                          icon={<ArrowUpOutlined />}
                          disabled={pIdx === 0}
                          onClick={() => {
                            const nextParams = [...editingScheme.params];
                            const tmp = nextParams[pIdx - 1];
                            nextParams[pIdx - 1] = nextParams[pIdx];
                            nextParams[pIdx] = tmp;
                            setEditingScheme({ ...editingScheme, params: nextParams });
                          }}
                        />
                        <Button
                          type="text"
                          size="small"
                          icon={<ArrowDownOutlined />}
                          disabled={pIdx === editingScheme.params.length - 1}
                          onClick={() => {
                            const nextParams = [...editingScheme.params];
                            const tmp = nextParams[pIdx + 1];
                            nextParams[pIdx + 1] = nextParams[pIdx];
                            nextParams[pIdx] = tmp;
                            setEditingScheme({ ...editingScheme, params: nextParams });
                          }}
                        />
                        <Button
                          type="text"
                          danger
                          size="small"
                          icon={<DeleteOutlined />}
                          onClick={() => {
                            const nextParams = editingScheme.params.filter((_: any, idx: number) => idx !== pIdx);
                            setEditingScheme({ ...editingScheme, params: nextParams });
                          }}
                        />
                      </div>
                    </div>

                    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(140px, 1fr))', gap: 8 }}>
                      <div>
                        <Text type="secondary" style={{ fontSize: 11 }}>默认值</Text>
                        <Input
                          size="small"
                          value={p.default ?? ''}
                          onChange={(e) => patchParam({ default: e.target.value })}
                        />
                      </div>
                      {(p.type === 'radio' || p.type === 'select') && (
                        <div style={{ gridColumn: 'span 2' }}>
                          <Text type="secondary" style={{ fontSize: 11 }}>选项 (逗号分隔)</Text>
                          <Select
                            mode="tags"
                            size="small"
                            style={{ width: '100%' }}
                            value={p.options || []}
                            onChange={(opts) => patchParam({ options: opts })}
                            placeholder="输入选项后回车"
                          />
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </Drawer>

      {/* 编辑方案 IO Drawer */}
      <Drawer
        title={`方案 IO 映射: ${editingIoScheme?.name || ''}`}
        open={schemeIoEditVisible}
        onClose={() => setSchemeIoEditVisible(false)}
        width={760}
        extra={
          <Button type="primary" onClick={handleSaveSchemeIo} icon={<SaveOutlined />}>
            确定
          </Button>
        }
      >
        {editingIoScheme && (
          <SchemeIoEditor
            standalone
            localizeLabels={false}
            schemeId={editingIoScheme.id}
            schemeType={editingIoScheme.type}
            params={editingIoScheme.params || []}
            inputs={editingIoScheme.inputs || []}
            outputs={editingIoScheme.outputs || []}
            onChange={(next) => setEditingIoScheme({ ...editingIoScheme, ...next })}
            isLight={isLight}
          />
        )}
      </Drawer>
    </div>
  );
};

export default PlaygroundLegacySchemesTab;
