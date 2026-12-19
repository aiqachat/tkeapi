/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import {
  Table,
  Tag,
  Tooltip,
  InputNumber,
  Input,
  Select,
  Switch,
  Button,
  Modal,
  Drawer,
  Radio,
  Typography,
  message,
} from 'antd';
import {
  SaveOutlined,
  ThunderboltOutlined,
  VideoCameraOutlined,
  PictureOutlined,
  SettingOutlined,
  ApiOutlined,
  AppstoreOutlined,
  EditOutlined,
  CheckOutlined,
  CloseOutlined,
  CheckCircleOutlined,
  SearchOutlined,
} from '@ant-design/icons';
import { modelMatchesKeyword } from '../../../../utils/modelKeywordMatch';
import { buildCrossDimStats, matchesClassId } from '../../../../utils/classificationParams';
import ClassificationFilter from '../../../../components/Models/ClassificationFilter';
import { listPagination, useListPager } from '../../../../components/ListPagination';
import ModelIoOverridesEditor from '../../components/ModelIoOverridesEditor';
import PlaygroundModelNameCell from '../../components/PlaygroundModelNameCell';
import { ensureSchemeIoDefaults } from '../../components/SchemeIoEditor';
import {
  formatChoiceLabel,
  formatParamLabel,
} from '../../components/scheme/schemeParamUtils';

const { Text } = Typography;

const SCHEME_CONTROL_TYPE_OPTIONS = [
  { label: 'Input 文本框', value: 'input' },
  { label: 'Radio 单选分段', value: 'radio' },
  { label: 'Select 下拉', value: 'select' },
  { label: 'Switch 开关', value: 'switch' },
  { label: 'Slider 滑块', value: 'slider' },
];

export interface PlaygroundLegacyModelsTabProps {
  name?: string;
  pgModels: any[];
  setPgModels: React.Dispatch<React.SetStateAction<any[]>>;
  pgSchemes: any[];
  pgProvidersStats: any[];
  pgApiProvidersStats: any[];
  pgTypesStats: any[];
  pgModelTypes?: any[];
  pgDefaultModelMids: string[];
  setPgDefaultModelMids: React.Dispatch<React.SetStateAction<string[]>>;
  defaultSchemeList?: any[];
  savingPlayground: boolean;
  setSavingPlayground?: (v: boolean) => void;
  handleSavePlaygroundConfig?: () => void;
  _isLight: boolean;
}

export const PlaygroundLegacyModelsTab: React.FC<PlaygroundLegacyModelsTabProps> = ({
  pgModels,
  setPgModels,
  pgSchemes,
  pgProvidersStats,
  pgApiProvidersStats,
  pgTypesStats,
  pgDefaultModelMids,
  setPgDefaultModelMids,
  savingPlayground,
  handleSavePlaygroundConfig,
  _isLight,
}) => {
  // 过滤与搜索
  const [pgSelectedProvider, setPgSelectedProvider] = useState<number | null>(null);
  const [pgSelectedApiProvider, setPgSelectedApiProvider] = useState<number | null>(null);
  const [pgSelectedType, setPgSelectedType] = useState<number | null>(null);
  const [pgEnabledFilter, setPgEnabledFilter] = useState<'all' | 'enabled' | 'disabled'>('all');
  const [pgSearchKeyword, setPgSearchKeyword] = useState('');

  // 排序行内编辑
  const [editingSortModelId, setEditingSortModelId] = useState<number | null>(null);
  const [editingSortValue, setEditingSortValue] = useState<number>(0);

  // 方案抽屉
  const [pgSchemeDrawerVisible, setPgSchemeDrawerVisible] = useState(false);
  const [pgSchemeTargetModelId, setPgSchemeTargetModelId] = useState<number | null>(null);
  const [pgSelectedSchemeId, setPgSelectedSchemeId] = useState<string>('');

  // 参数调整 Modal
  const [pgOverrideModalVisible, setPgOverrideModalVisible] = useState(false);
  const [pgOverrideModelId, setPgOverrideModelId] = useState<number | null>(null);
  const [pgOverrideData, setPgOverrideData] = useState<any>({ modify: {}, remove: [], add: [] });

  // IO 配置 Modal
  const [pgIoOverrideModalVisible, setPgIoOverrideModalVisible] = useState(false);
  const [pgIoOverrideModelId, setPgIoOverrideModelId] = useState<number | null>(null);
  const [pgIoOverrideData, setPgIoOverrideData] = useState<any>(null);

  const handlePgToggle = (id: number | string, enabled: boolean) => {
    const next = pgModels.map((m) => (m.id === id ? { ...m, pg_enabled: enabled } : m));
    setPgModels(next);
  };

  const handleSaveInlineSort = (id: number | string) => {
    const sort = editingSortValue;
    setEditingSortModelId(null);
    const next = pgModels.map((m) => (m.id === id ? { ...m, pg_sort_order: sort } : m));
    setPgModels(next);
  };

  const handleOpenSchemeDrawer = (modelId: number, currentSchemeId: string) => {
    setPgSchemeTargetModelId(modelId);
    setPgSelectedSchemeId(currentSchemeId || '');
    setPgSchemeDrawerVisible(true);
  };

  const handleSelectScheme = (schemeId: string) => {
    if (!pgSchemeTargetModelId) return;
    const modelId = pgSchemeTargetModelId;
    const nextSchemeId = pgSelectedSchemeId === schemeId ? '' : schemeId;
    setPgSelectedSchemeId(nextSchemeId);
    const next = pgModels.map((m) =>
      m.id === modelId
        ? {
            ...m,
            pg_scheme_id: nextSchemeId,
            pg_param_overrides: null,
            pg_io_overrides: null,
          }
        : m,
    );
    setPgModels(next);
    setPgSchemeDrawerVisible(false);
    message.success('方案已调整，保存全部配置后生效');
  };

  const handleResetParamOverrides = () => {
    const boundScheme = pgSchemes.find(
      (s) => s.id === pgModels.find((m) => m.id === pgOverrideModelId)?.pg_scheme_id,
    );
    const towardDefault = boundScheme?.params
      ? {
          modify: boundScheme.params.reduce((acc: any, p: any) => {
            acc[p.key] = {
              default: p.default,
              type: p.type,
              options: p.options,
              min: p.min,
              max: p.max,
              step: p.step,
              hidden: p.hidden,
              enabled: p.enabled !== false,
            };
            return acc;
          }, {}),
          remove: [],
          add: [],
        }
      : { modify: {}, remove: [], add: [] };

    const next = pgModels.map((m) =>
      m.id === pgOverrideModelId ? { ...m, pg_param_overrides: towardDefault } : m,
    );
    setPgOverrideData(towardDefault);
    setPgModels(next);
    setPgOverrideModalVisible(false);
    message.info('已重置为方案默认参数，保存全部配置后生效');
  };

  const handleConfirmParamOverrides = () => {
    const next = pgModels.map((m) =>
      m.id === pgOverrideModelId ? { ...m, pg_param_overrides: pgOverrideData } : m,
    );
    setPgModels(next);
    setPgOverrideModalVisible(false);
    message.success('参数调整已暂存，保存全部配置后生效');
  };

  const handleResetIoOverrides = () => {
    setPgIoOverrideData(null);
    const next = pgModels.map((m) =>
      m.id === pgIoOverrideModelId ? { ...m, pg_io_overrides: null } : m,
    );
    setPgModels(next);
    setPgIoOverrideModalVisible(false);
    message.info('已重置为方案默认 IO，保存全部配置后生效');
  };

  const handleConfirmIoOverrides = () => {
    const next = pgModels.map((m) =>
      m.id === pgIoOverrideModelId ? { ...m, pg_io_overrides: pgIoOverrideData || null } : m,
    );
    setPgModels(next);
    setPgIoOverrideModalVisible(false);
    message.success('IO 已调整，保存全部配置后生效');
  };

  // 三维交叉计数（与模型列表管理一致，含未分类）
  const computedProvidersStats = buildCrossDimStats(
    pgProvidersStats,
    pgModels.filter((m) => matchesClassId(m.api_provider_id, pgSelectedApiProvider) && matchesClassId(m.type_id, pgSelectedType)),
    'provider_id',
  );
  const computedApiProvidersStats = buildCrossDimStats(
    pgApiProvidersStats,
    pgModels.filter((m) => matchesClassId(m.provider_id, pgSelectedProvider) && matchesClassId(m.type_id, pgSelectedType)),
    'api_provider_id',
  );
  const computedTypesStats = buildCrossDimStats(
    pgTypesStats,
    pgModels.filter((m) => matchesClassId(m.provider_id, pgSelectedProvider) && matchesClassId(m.api_provider_id, pgSelectedApiProvider)),
    'type_id',
  );

  const filteredPgModels = pgModels.filter((m) => {
    if (!matchesClassId(m.provider_id, pgSelectedProvider)) return false;
    if (!matchesClassId(m.api_provider_id, pgSelectedApiProvider)) return false;
    if (!matchesClassId(m.type_id, pgSelectedType)) return false;
    if (pgEnabledFilter === 'enabled' && !m.pg_enabled) return false;
    if (pgEnabledFilter === 'disabled' && !!m.pg_enabled) return false;
    return modelMatchesKeyword(m, pgSearchKeyword);
  });

  const { page: pgPage, pageSize: pgPageSize, setPage: setPgPage, onChange: onPgPageChange } = useListPager();

  useEffect(() => {
    setPgPage(1);
  }, [pgSelectedProvider, pgSelectedApiProvider, pgSelectedType, pgEnabledFilter, pgSearchKeyword]);

  // 老版原汁原味 7 列表格
  const pgModelColumns = [
    {
      title: '模型名称',
      dataIndex: 'name',
      key: 'name',
      width: 300,
      render: (nameVal: string, record: any) => {
        const isInactive = Number(record.is_active) === 0;
        const pluginSrc = record.plugin_source;
        const tkeapiSources = Array.isArray(record.tkeapi_sources) ? record.tkeapi_sources : [];
        const hasExtra = isInactive || Boolean(pluginSrc) || tkeapiSources.length > 0;
        return (
          <PlaygroundModelNameCell
            name={nameVal}
            mid={record.mid}
            remark={record.remark}
            modelId={record.model_id}
            isLight={_isLight}
            dimmed={isInactive}
            nameExtra={
              hasExtra ? (
                <>
                  {isInactive && (
                    <Tooltip title="该模型在模型管理中已禁用，用户端暂不可用">
                      <Tag color="error" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                        已禁用
                      </Tag>
                    </Tooltip>
                  )}
                  {pluginSrc && (
                    <Tag color="purple" icon={<AppstoreOutlined />} style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                      来源于 {pluginSrc.plugin_title}
                    </Tag>
                  )}
                  {tkeapiSources.length > 0 && (
                    <Tag color="cyan" icon={<ApiOutlined />} style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px' }}>
                      {tkeapiSources.length === 1 ? `TKEAPI模型源 · ${tkeapiSources[0].source_name}` : `TKEAPI模型源 (${tkeapiSources.length})`}
                    </Tag>
                  )}
                </>
              ) : undefined
            }
          />
        );
      },
    },
    {
      title: '类型',
      dataIndex: 'type_name',
      key: 'type_name',
      width: 100,
      render: (tVal: string) =>
        tVal ? (
          <Tag
            style={{
              borderRadius: 4,
              background: _isLight ? 'rgba(0,0,0,0.02)' : 'rgba(255,255,255,0.04)',
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
              color: _isLight ? 'rgba(0,0,0,0.6)' : 'rgba(255,255,255,0.6)',
            }}
          >
            {tVal.includes('媒体工具') ? (
              <ThunderboltOutlined style={{ marginRight: 4 }} />
            ) : tVal.includes('视频') ? (
              <VideoCameraOutlined style={{ marginRight: 4 }} />
            ) : tVal.includes('图片') ? (
              <PictureOutlined style={{ marginRight: 4 }} />
            ) : null}
            {tVal}
          </Tag>
        ) : (
          <Text type="secondary">-</Text>
        ),
    },
    {
      title: '启用创作',
      key: 'pg_enabled',
      width: 90,
      align: 'center' as const,
      render: (_: any, record: any) => (
        <Switch
          checked={record.pg_enabled}
          onChange={(val) => handlePgToggle(record.id, val)}
        />
      ),
    },
    {
      title: '绑定方案',
      key: 'pg_scheme_id',
      width: 180,
      render: (_: any, record: any) => {
        const scheme = pgSchemes.find((s) => s.id === record.pg_scheme_id);
        if (!scheme) {
          return (
            <Text
              style={{
                color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)',
                fontSize: 12,
              }}
            >
              未绑定
            </Text>
          );
        }
        return (
          <Tag color="blue" style={{ borderRadius: 12, fontSize: 12, marginInlineEnd: 0 }}>
            {scheme.name}
          </Tag>
        );
      },
    },
    {
      title: (
        <Tooltip title="与模型列表「页面排序」同步，数值越大越靠前">
          <span>页面排序</span>
        </Tooltip>
      ),
      key: 'pg_sort_order',
      width: 120,
      sorter: (a: any, b: any) => (a.pg_sort_order || 0) - (b.pg_sort_order || 0),
      render: (_: any, record: any) => {
        const isEditing = editingSortModelId === record.id;
        if (isEditing) {
          return (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
              <InputNumber
                size="small"
                min={0}
                max={9999}
                autoFocus
                value={editingSortValue}
                onChange={(val) => setEditingSortValue(val ?? 0)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') handleSaveInlineSort(record.id);
                  else if (e.key === 'Escape') setEditingSortModelId(null);
                }}
                style={{ width: 66 }}
              />
              <Button
                type="text"
                size="small"
                icon={<CheckOutlined style={{ color: '#52c41a', fontSize: 12 }} />}
                onClick={() => handleSaveInlineSort(record.id)}
                style={{ padding: '0 4px', height: 22, minWidth: 22 }}
                title="保存"
              />
              <Button
                type="text"
                size="small"
                icon={
                  <CloseOutlined
                    style={{
                      color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
                      fontSize: 12,
                    }}
                  />
                }
                onClick={() => setEditingSortModelId(null)}
                style={{ padding: '0 4px', height: 22, minWidth: 22 }}
                title="取消"
              />
            </div>
          );
        }
        return (
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
            <span style={{ fontSize: 13, fontFamily: 'monospace', minWidth: 16 }}>
              {record.pg_sort_order || 0}
            </span>
            <Button
              type="text"
              size="small"
              icon={
                <EditOutlined
                  style={{
                    fontSize: 13,
                    color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
                  }}
                />
              }
              onClick={() => {
                setEditingSortModelId(record.id);
                setEditingSortValue(record.pg_sort_order || 0);
              }}
              style={{ padding: '0 4px', height: 22, minWidth: 22 }}
              title="修改页面排序"
            />
          </div>
        );
      },
    },
    {
      title: '默认展示',
      key: 'pg_default',
      width: 100,
      align: 'center' as const,
      filters: [
        { text: '已设默认', value: 'default' },
        { text: '未设默认', value: 'not_default' },
      ],
      filterMultiple: false,
      onFilter: (value: any, record: any) => {
        const isDefault =
          Array.isArray(pgDefaultModelMids) && pgDefaultModelMids.includes(record.mid);
        if (value === 'default') return isDefault;
        if (value === 'not_default') return !isDefault;
        return true;
      },
      render: (_: any, record: any) => {
        const isChecked =
          Array.isArray(pgDefaultModelMids) && pgDefaultModelMids.includes(record.mid);
        return (
          <Switch
            size="small"
            checked={isChecked}
            onChange={(checked) => {
              const prevList = Array.isArray(pgDefaultModelMids) ? pgDefaultModelMids : [];
              const nextList = checked
                ? prevList.includes(record.mid)
                  ? prevList
                  : [...prevList, record.mid]
                : prevList.filter((mid) => mid !== record.mid);
              setPgDefaultModelMids(nextList);
            }}
            disabled={!record.pg_enabled}
          />
        );
      },
    },
    {
      title: '操作',
      key: 'action',
      width: 200,
      render: (_: any, record: any) => {
        const schemeBtn = (
          <Button
            type="text"
            size="small"
            icon={<SettingOutlined />}
            onClick={() => handleOpenSchemeDrawer(record.id, record.pg_scheme_id)}
            style={{ color: '#1677ff', padding: '0 4px' }}
          >
            方案
          </Button>
        );
        return (
          <div style={{ display: 'flex', gap: 4, flexWrap: 'nowrap', alignItems: 'center' }}>
            {schemeBtn}
            {record.pg_scheme_id && (
              <>
                <Button
                  type="text"
                  size="small"
                  icon={<EditOutlined />}
                  onClick={() => {
                    setPgOverrideModelId(record.id);
                    setPgOverrideData(
                      record.pg_param_overrides || { modify: {}, remove: [], add: [] },
                    );
                    setPgOverrideModalVisible(true);
                  }}
                  style={{ color: '#faad14', padding: '0 4px' }}
                >
                  调参
                </Button>
                <Button
                  type="text"
                  size="small"
                  icon={<ApiOutlined />}
                  onClick={() => {
                    setPgIoOverrideModelId(record.id);
                    setPgIoOverrideData(record.pg_io_overrides || null);
                    setPgIoOverrideModalVisible(true);
                  }}
                  style={{ color: '#13c2c2', padding: '0 4px' }}
                >
                  IO配置
                </Button>
              </>
            )}
          </div>
        );
      },
    },
  ];

  const currentSchemeForIo = pgSchemes.find(
    (s) => s.id === pgModels.find((m) => m.id === pgIoOverrideModelId)?.pg_scheme_id,
  );
  const seededSchemeForIo = currentSchemeForIo
    ? ensureSchemeIoDefaults(currentSchemeForIo)
    : null;

  return (
    <div>
      <div
        style={{
          background: _isLight ? '#fff' : '#141414',
          borderRadius: 8,
          padding: '20px',
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          marginBottom: 16,
        }}
      >
        <div
          style={{
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            marginBottom: 10,
            flexWrap: 'wrap',
            gap: 12,
          }}
        >
          <div>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>
              可创作模型列表
            </Text>
            <Text
              style={{
                color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)',
                fontSize: 12,
                display: 'block',
                marginTop: 4,
              }}
            >
              开启启用开关并绑定方案后，用户即可在模型创作中心使用该模型。选中"默认展示"列后，可将模型设为默认展示（支持多选）。
            </Text>
          </div>
          <div style={{ display: 'flex', gap: 12, alignItems: 'center', flexWrap: 'wrap' }}>
            <Radio.Group
              value={pgEnabledFilter}
              onChange={(e) => setPgEnabledFilter(e.target.value)}
            >
              <Radio.Button value="all">全部</Radio.Button>
              <Radio.Button value="enabled">已开启</Radio.Button>
              <Radio.Button value="disabled">未开启</Radio.Button>
            </Radio.Group>
            <Input
              placeholder="搜索模型..."
              value={pgSearchKeyword}
              onChange={(e) => setPgSearchKeyword(e.target.value)}
              style={{ width: 220 }}
              allowClear
              prefix={
                <SearchOutlined
                  style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)' }}
                />
              }
            />
          </div>
        </div>

        <div style={{ marginBottom: 8 }}>
          <ClassificationFilter
            compact
            providers={computedProvidersStats}
            apiProviders={computedApiProvidersStats}
            types={computedTypesStats}
            selectedProvider={pgSelectedProvider}
            selectedApiProvider={pgSelectedApiProvider}
            selectedType={pgSelectedType}
            onProviderChange={setPgSelectedProvider}
            onApiProviderChange={setPgSelectedApiProvider}
            onTypeChange={(id) => setPgSelectedType(id)}
          />
        </div>

        <Table
          dataSource={filteredPgModels}
          columns={pgModelColumns}
          rowKey="id"
          size="small"
          scroll={{ x: 1090 }}
          pagination={listPagination({
            current: pgPage,
            pageSize: pgPageSize,
            onChange: onPgPageChange,
          })}
          style={{ marginBottom: 16 }}
        />

        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <Button
            type="primary"
            loading={savingPlayground}
            onClick={handleSavePlaygroundConfig}
            icon={<SaveOutlined />}
          >
            保存全部配置
          </Button>
        </div>
      </div>

      {/* 参数调整 Modal */}
      <Modal
        title={`参数调整 — ${pgModels.find((m) => m.id === pgOverrideModelId)?.name || ''}`}
        open={pgOverrideModalVisible}
        onCancel={() => setPgOverrideModalVisible(false)}
        width={640}
        footer={
          <div style={{ display: 'flex', justifyContent: 'space-between' }}>
            <Button danger loading={savingPlayground} onClick={handleResetParamOverrides}>
              重置为预设
            </Button>
            <div style={{ display: 'flex', gap: 8 }}>
              <Button
                onClick={() => setPgOverrideModalVisible(false)}
                disabled={savingPlayground}
              >
                取消
              </Button>
              <Button
                type="primary"
                loading={savingPlayground}
                onClick={handleConfirmParamOverrides}
              >
                确认
              </Button>
            </div>
          </div>
        }
      >
        {(() => {
          const model = pgModels.find((m) => m.id === pgOverrideModelId);
          const scheme = pgSchemes.find((s) => s.id === model?.pg_scheme_id);
          if (!scheme) return <Text type="secondary">该模型未绑定方案</Text>;
          if (!scheme?.params) return <Text type="secondary">该模型未绑定方案或方案无参数</Text>;

          return (
            <div style={{ maxHeight: '60vh', overflowY: 'auto' }}>
              <div style={{ marginBottom: 16 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  基于方案「{scheme.name}」微调，仅对当前模型生效。留空则继承方案设置。
                </Text>
              </div>

              {scheme.params.map((p: any) => {
                const ov = pgOverrideData.modify?.[p.key] || {};
                const isDeleted = pgOverrideData.remove?.includes(p.key);
                const isParamOn =
                  (ov.enabled !== undefined ? ov.enabled : p.enabled) !== false;
                const paramTitle = formatParamLabel(p);

                if (isDeleted) {
                  return (
                    <div
                      key={p.key}
                      style={{
                        padding: '8px 12px',
                        marginBottom: 8,
                        borderRadius: 6,
                        background: _isLight ? '#fff1f0' : '#2a1215',
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                      }}
                    >
                      <Text delete type="secondary">
                        {paramTitle} ({p.key}) - 已隐藏
                      </Text>
                      <Button
                        type="link"
                        size="small"
                        onClick={() =>
                          setPgOverrideData((prev: any) => ({
                            ...prev,
                            remove: prev.remove.filter((k: string) => k !== p.key),
                          }))
                        }
                      >
                        恢复
                      </Button>
                    </div>
                  );
                }

                return (
                  <div
                    key={p.key}
                    style={{
                      padding: 12,
                      marginBottom: 8,
                      borderRadius: 6,
                      background: _isLight ? '#fafafa' : '#1f1f1f',
                      border: _isLight ? '1px solid #f0f0f0' : '1px solid #303030',
                      opacity: isParamOn ? 1 : 0.65,
                    }}
                  >
                    <div
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        marginBottom: 8,
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Text strong style={{ fontSize: 13 }}>
                          {paramTitle}
                        </Text>
                        <Tag style={{ margin: 0, fontSize: 11 }}>{p.key}</Tag>
                        <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>
                          {p.type}
                        </Tag>
                        <Tooltip
                          title={
                            isParamOn
                              ? '关闭后用户端不显示该参数'
                              : '开启后用户端显示该参数'
                          }
                        >
                          <Switch
                            size="small"
                            checked={isParamOn}
                            onChange={(checked) => {
                              setPgOverrideData((prev: any) => ({
                                ...prev,
                                modify: {
                                  ...prev.modify,
                                  [p.key]: {
                                    ...(prev.modify?.[p.key] || {}),
                                    enabled: checked,
                                  },
                                },
                              }));
                            }}
                          />
                        </Tooltip>
                      </div>
                      <Button
                        type="text"
                        danger
                        size="small"
                        onClick={() =>
                          setPgOverrideData((prev: any) => ({
                            ...prev,
                            remove: [...(prev.remove || []), p.key],
                          }))
                        }
                      >
                        隐藏
                      </Button>
                    </div>

                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: 'repeat(auto-fit, minmax(140px, 1fr))',
                        gap: 8,
                      }}
                    >
                      <div>
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          默认值 (方案: {String(p.default)})
                        </Text>
                        {p.type === 'switch' ? (
                          <div style={{ marginTop: 4 }}>
                            <Switch
                              size="small"
                              checked={ov.default !== undefined ? !!ov.default : !!p.default}
                              onChange={(v) =>
                                setPgOverrideData((prev: any) => ({
                                  ...prev,
                                  modify: {
                                    ...prev.modify,
                                    [p.key]: {
                                      ...(prev.modify[p.key] || {}),
                                      default: v,
                                    },
                                  },
                                }))
                              }
                            />
                          </div>
                        ) : p.type === 'slider' ? (
                          <InputNumber
                            size="small"
                            style={{ width: '100%' }}
                            value={ov.default !== undefined ? ov.default : p.default}
                            min={ov.min !== undefined ? ov.min : p.min}
                            max={ov.max !== undefined ? ov.max : p.max}
                            step={ov.step !== undefined ? ov.step : p.step}
                            onChange={(v) =>
                              setPgOverrideData((prev: any) => ({
                                ...prev,
                                modify: {
                                  ...prev.modify,
                                  [p.key]: {
                                    ...(prev.modify[p.key] || {}),
                                    default: v,
                                  },
                                },
                              }))
                            }
                          />
                        ) : p.type === 'radio' || p.type === 'select' ? (
                          <Select
                            size="small"
                            style={{ width: '100%' }}
                            value={ov.default !== undefined ? ov.default : p.default}
                            onChange={(v) =>
                              setPgOverrideData((prev: any) => ({
                                ...prev,
                                modify: {
                                  ...prev.modify,
                                  [p.key]: {
                                    ...(prev.modify[p.key] || {}),
                                    default: v,
                                  },
                                },
                              }))
                            }
                            options={(ov.options || p.options || []).map((opt: string) => ({
                              label: formatChoiceLabel(p, opt),
                              value: opt,
                            }))}
                          />
                        ) : (
                          <Input
                            size="small"
                            value={ov.default !== undefined ? ov.default : p.default}
                            onChange={(e) =>
                              setPgOverrideData((prev: any) => ({
                                ...prev,
                                modify: {
                                  ...prev.modify,
                                  [p.key]: {
                                    ...(prev.modify[p.key] || {}),
                                    default: e.target.value,
                                  },
                                },
                              }))
                            }
                          />
                        )}
                      </div>

                      <div>
                        <Text type="secondary" style={{ fontSize: 12 }}>
                          控件类型 (方案: {p.type})
                        </Text>
                        <Select
                          size="small"
                          style={{ width: '100%' }}
                          value={ov.type || p.type}
                          onChange={(v) =>
                            setPgOverrideData((prev: any) => ({
                              ...prev,
                              modify: {
                                ...prev.modify,
                                [p.key]: {
                                  ...(prev.modify[p.key] || {}),
                                  type: v,
                                },
                              },
                            }))
                          }
                          options={SCHEME_CONTROL_TYPE_OPTIONS}
                        />
                      </div>

                      {(p.type === 'radio' ||
                        p.type === 'select' ||
                        ov.type === 'radio' ||
                        ov.type === 'select') && (
                        <div style={{ gridColumn: 'span 2' }}>
                          <Text type="secondary" style={{ fontSize: 12 }}>
                            选项列表 (逗号分隔)
                          </Text>
                          <Select
                            mode="tags"
                            size="small"
                            style={{ width: '100%' }}
                            value={ov.options || p.options || []}
                            onChange={(opts) =>
                              setPgOverrideData((prev: any) => ({
                                ...prev,
                                modify: {
                                  ...prev.modify,
                                  [p.key]: {
                                    ...(prev.modify[p.key] || {}),
                                    options: opts,
                                  },
                                },
                              }))
                            }
                            placeholder="输入选项值后回车"
                          />
                        </div>
                      )}

                      {(p.type === 'slider' || ov.type === 'slider') && (
                        <>
                          <div>
                            <Text type="secondary" style={{ fontSize: 12 }}>
                              最小值
                            </Text>
                            <InputNumber
                              size="small"
                              style={{ width: '100%' }}
                              value={ov.min !== undefined ? ov.min : p.min}
                              onChange={(v) =>
                                setPgOverrideData((prev: any) => ({
                                  ...prev,
                                  modify: {
                                    ...prev.modify,
                                    [p.key]: {
                                      ...(prev.modify[p.key] || {}),
                                      min: v,
                                    },
                                  },
                                }))
                              }
                            />
                          </div>
                          <div>
                            <Text type="secondary" style={{ fontSize: 12 }}>
                              最大值
                            </Text>
                            <InputNumber
                              size="small"
                              style={{ width: '100%' }}
                              value={ov.max !== undefined ? ov.max : p.max}
                              onChange={(v) =>
                                setPgOverrideData((prev: any) => ({
                                  ...prev,
                                  modify: {
                                    ...prev.modify,
                                    [p.key]: {
                                      ...(prev.modify[p.key] || {}),
                                      max: v,
                                    },
                                  },
                                }))
                              }
                            />
                          </div>
                          <div>
                            <Text type="secondary" style={{ fontSize: 12 }}>
                              步长
                            </Text>
                            <InputNumber
                              size="small"
                              style={{ width: '100%' }}
                              value={ov.step !== undefined ? ov.step : p.step}
                              onChange={(v) =>
                                setPgOverrideData((prev: any) => ({
                                  ...prev,
                                  modify: {
                                    ...prev.modify,
                                    [p.key]: {
                                      ...(prev.modify[p.key] || {}),
                                      step: v,
                                    },
                                  },
                                }))
                              }
                            />
                          </div>
                        </>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          );
        })()}
      </Modal>

      {/* IO 配置 Modal */}
      <Modal
        title={`IO配置 — ${pgModels.find((m) => m.id === pgIoOverrideModelId)?.name || ''}`}
        open={pgIoOverrideModalVisible}
        onCancel={() => setPgIoOverrideModalVisible(false)}
        width={920}
        footer={
          <div style={{ display: 'flex', justifyContent: 'space-between' }}>
            <Button danger loading={savingPlayground} onClick={handleResetIoOverrides}>
              重置为方案默认
            </Button>
            <div style={{ display: 'flex', gap: 8 }}>
              <Button
                onClick={() => setPgIoOverrideModalVisible(false)}
                disabled={savingPlayground}
              >
                取消
              </Button>
              <Button
                type="primary"
                loading={savingPlayground}
                onClick={handleConfirmIoOverrides}
              >
                确认
              </Button>
            </div>
          </div>
        }
      >
        {(() => {
          const model = pgModels.find((m) => m.id === pgIoOverrideModelId);
          const scheme = pgSchemes.find((s) => s.id === model?.pg_scheme_id);
          if (!scheme) return <Text type="secondary">该模型未绑定方案</Text>;
          return (
            <div>
              <div style={{ marginBottom: 12 }}>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  基于方案「{scheme.name}」个性化调整（仅对此模型生效），页面与方案 IO 配置一致
                </Text>
              </div>
              <ModelIoOverridesEditor
                schemeId={scheme.id}
                schemeType={scheme.type}
                schemeParams={scheme.params || []}
                schemeInputs={seededSchemeForIo?.inputs || []}
                schemeOutputs={seededSchemeForIo?.outputs || []}
                overrides={pgIoOverrideData}
                onChange={setPgIoOverrideData}
                isLight={_isLight}
                localizeLabels={false}
              />
            </div>
          );
        })()}
      </Modal>

      {/* 方案选择 Drawer */}
      <Drawer
        title="选择绑定创作方案"
        open={pgSchemeDrawerVisible}
        onClose={() => setPgSchemeDrawerVisible(false)}
        width={420}
      >
        {(() => {
          const targetModel = pgModels.find((m) => m.id === pgSchemeTargetModelId);
          const currentModelType = targetModel?.type_name || '';
          const filteredSchemes = pgSchemes.filter((scheme: any) => {
            if (!currentModelType) return true;
            return scheme.type === 'video'
              ? currentModelType.includes('视频')
              : scheme.type === 'image'
                ? currentModelType.includes('图片')
                : true;
          });

          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              {filteredSchemes.map((scheme: any) => {
                const isSelected = pgSelectedSchemeId === scheme.id;
                return (
                  <div
                    key={scheme.id}
                    onClick={() => handleSelectScheme(scheme.id)}
                    style={{
                      padding: '12px 16px',
                      borderRadius: 8,
                      border: isSelected
                        ? '1px solid #1677ff'
                        : _isLight
                          ? '1px solid rgba(0,0,0,0.08)'
                          : '1px solid rgba(255,255,255,0.08)',
                      background: isSelected
                        ? _isLight
                          ? '#e6f4ff'
                          : 'rgba(22, 119, 255, 0.15)'
                        : _isLight
                          ? '#fff'
                          : '#1f1f1f',
                      cursor: 'pointer',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      transition: 'all 0.2s ease',
                    }}
                  >
                    <div>
                      <div
                        style={{
                          fontWeight: 600,
                          fontSize: 13,
                          color: _isLight ? '#1f2937' : '#fff',
                        }}
                      >
                        {scheme.name}
                      </div>
                      <div
                        style={{
                          fontSize: 12,
                          color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
                          marginTop: 2,
                        }}
                      >
                        {scheme.type} · {scheme.params?.length || 0} 个参数
                      </div>
                    </div>
                    {isSelected && (
                      <CheckCircleOutlined style={{ color: '#1677ff', fontSize: 16 }} />
                    )}
                  </div>
                );
              })}
              {filteredSchemes.length === 0 && (
                <div
                  style={{
                    textAlign: 'center',
                    padding: '24px 0',
                    color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)',
                    fontSize: 13,
                  }}
                >
                  暂无匹配类型的方案
                </div>
              )}
            </div>
          );
        })()}
      </Drawer>
    </div>
  );
};

export default PlaygroundLegacyModelsTab;
