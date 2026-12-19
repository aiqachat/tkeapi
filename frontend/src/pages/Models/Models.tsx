/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useMemo, useRef } from 'react';
import { Alert, Table, Button, Space, Tag, Modal, Form, Input, InputNumber, message, Popconfirm, Card, Typography, Select, Row, Col, Switch, Grid, Radio, Empty, Tooltip, Checkbox, Segmented } from 'antd';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import ListPagination, { listPagination, useListPager } from '../../components/ListPagination';
import BatchExitButton from '../../components/BatchExitButton';
import BatchToolbarCollapse from '../../components/BatchToolbarCollapse';
import { PlusOutlined, EditOutlined, DeleteOutlined, SearchOutlined, RightOutlined, ArrowLeftOutlined, ArrowRightOutlined, CloseOutlined, FilterOutlined, FolderOutlined, UnorderedListOutlined, SettingOutlined, CheckSquareOutlined, CheckCircleOutlined, StopOutlined, FileTextOutlined, FileOutlined, CloudUploadOutlined, CloudDownloadOutlined, CopyOutlined, ApiOutlined, AppstoreOutlined, PercentageOutlined, LockOutlined, SyncOutlined, PauseCircleOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { apiErrMsg, SKIP_ERR } from '../../utils/apiErr';
import { QueryGuard, isRequestAborted } from '../../utils/queryGuard';
import { modelMatchesKeyword } from '../../utils/modelKeywordMatch';
import { buildClassificationParams, unclassifiedChip, type ModelSourceFilter } from '../../utils/classificationParams';
import useSettingsStore from '../../store/settings';
import { type ModelModel } from '../../types';
import ClassificationFilter from '../../components/Models/ClassificationFilter';
import ModelListLogo from '../../components/Models/ModelListLogo';
import ModelIdCell from '../../components/Models/ModelIdCell';
import ClassificationManager from '../../components/Models/ClassificationManager';
import IconPicker from '../../components/IconPicker';
import RateDisplay, { billingRuleHasCacheRead, isClaudeRule } from './RateDisplay';
import { BILLING_RULE_GUIDE_META, getBillingRuleItemLabel } from './billingRuleMeta';
import { parseBillingTaxMeta } from '../../utils/billingTax';
import DiscountScheduleEditor from './DiscountScheduleEditor';
import BatchDiscountModal from './BatchDiscountModal';
import { discountOverOneItems, discountScheduleOn, getSeedance2Resolutions, isDiscountScheduleExpired, isLimitedDiscountExpired, limitedDiscountOn, limitedDiscountRiskItems, packDiscountSchedule, readDiscountSchedule, sortResolutionKeys, unpackDiscountSchedule, validateDiscountScheduleForm, validateLimitedDiscountForm, wallDateTimeString } from './discountSchedule';
import { formatRate } from '../../utils/timeMultipliers';
import { formatApiDateTime, parseApiTimeAsUtc } from '../../utils/timedisplay';
import { convertScheduleSlots, convertWallDateTime, scheduleInputTzName } from './scheduleTzConvert';
import dayjs from 'dayjs';
import { billingRulesEditPath, modelEditPath, modelListPath, modelNewPath } from './modelPaths';
import { FORWARD_SOURCE, PLUGIN_FORWARD_META } from './ForwardRuleEditorModal';
import { tkeapiModelSourcePluginPath } from '../Channels/utils/channelHelpers';
import { useThemeStore } from '../../store/theme';
import SmartSvgIcon from '../../components/SmartSvgIcon';
import { Image as ImageIcon, Video, AudioLines, MessageSquare, Cuboid, ListOrdered, Wrench } from 'lucide-react';
import { featureKindFromTypeName, imageFeatureOptions, MEDIA_TOOL_ATTRS, normalizeImageFeatureAttrs } from '../Plugins/components/scheme/modelFeatures';


const { Title, Text } = Typography;

const renderTypeSystemIcon = (name: string, size = 18) => {
  const lowerName = (name || '').toLowerCase();
  if (lowerName.includes('媒体工具') || lowerName.includes('media tool')) return <Wrench size={size} />;
  if (lowerName.includes('图片') || lowerName.includes('image')) return <ImageIcon size={size} />;
  if (lowerName.includes('视频') || lowerName.includes('video')) return <Video size={size} />;
  if (lowerName.includes('音频') || lowerName.includes('audio')) return <AudioLines size={size} />;
  if (lowerName.includes('聊天') || lowerName.includes('chat') || lowerName.includes('text')) return <MessageSquare size={size} />;
  if (lowerName.includes('embedding') || lowerName.includes('向量')) return <Cuboid size={size} />;
  if (lowerName.includes('rerank') || lowerName.includes('排序')) return <ListOrdered size={size} />;
  return null;
}

function modelRowKey(record: ModelModel) {
  return record.library_kind ? `${record.library_kind}-${record.id}` : String(record.id);
}

type CacheHitPolicyParsed =
  | { mode: 'fixed'; maxPct: number }
  | { mode: 'range'; minPct: number; maxPct: number; refreshMinCalls: number; refreshMaxCalls: number };

const DEFAULT_CACHE_REFRESH_MIN_CALLS = 20;
const DEFAULT_CACHE_REFRESH_MAX_CALLS = 30;
const MS_PER_DAY = 86_400_000;

type ModelIdleTier = 'none' | 'mild' | 'warn' | 'danger';

interface ModelIdleInfo {
  hasCalled: boolean;
  lastUsedMs: number | null;
  effectiveRefMs: number | null;
  idleDays: number;
  tier: ModelIdleTier;
}

/** 计算模型最后调用与闲置天数（从未调用按添加时间起算闲置天数，仅随列表刷新快照计算、零定时器开销） */
function getModelIdleInfo(record: ModelModel, nowMs: number): ModelIdleInfo {
  const lastDate = parseApiTimeAsUtc(record.last_used_at);
  const createdDate = parseApiTimeAsUtc(record.created_at);
  const hasCalled = lastDate !== null;
  const lastUsedMs = lastDate ? lastDate.getTime() : null;
  const effectiveRefMs = lastUsedMs ?? (createdDate ? createdDate.getTime() : null);
  const idleDays = effectiveRefMs !== null
    ? Math.floor(Math.max(0, nowMs - effectiveRefMs) / MS_PER_DAY)
    : 0;
  const tier: ModelIdleTier =
    idleDays >= 30 ? 'danger' : idleDays >= 7 ? 'warn' : idleDays >= 1 ? 'mild' : 'none';
  return { hasCalled, lastUsedMs, effectiveRefMs, idleDays, tier };
}

/** 解析聊天模型缓存命中控制（兼容固定上限与动态区间随机），关闭或无效返回 null */
function parseCacheHitPolicy(raw?: string | null): CacheHitPolicyParsed | null {
  if (!raw) return null;
  try {
    const obj = JSON.parse(raw);
    const maxPct = typeof obj?.read_max_pct === 'number' && Number.isFinite(obj.read_max_pct)
      ? obj.read_max_pct
      : null;
    if (maxPct === null) return null;
    const minPct = typeof obj?.read_min_pct === 'number' && Number.isFinite(obj.read_min_pct)
      ? obj.read_min_pct
      : null;
    if (minPct !== null && minPct < maxPct) {
      const refreshMinCalls = typeof obj?.refresh_min_calls === 'number' && obj.refresh_min_calls >= 1
        ? Math.floor(obj.refresh_min_calls)
        : DEFAULT_CACHE_REFRESH_MIN_CALLS;
      const refreshMaxCalls = typeof obj?.refresh_max_calls === 'number' && obj.refresh_max_calls >= refreshMinCalls
        ? Math.floor(obj.refresh_max_calls)
        : Math.max(refreshMinCalls, DEFAULT_CACHE_REFRESH_MAX_CALLS);
      return { mode: 'range', minPct, maxPct, refreshMinCalls, refreshMaxCalls };
    }
    return { mode: 'fixed', maxPct };
  } catch {
    return null;
  }
}

const ResizableHeaderCell = (props: any) => {
  const { onResize, width: initialWidth, minWidth, ...restProps } = props;
  const thRef = useRef<HTMLTableCellElement>(null);

  const handleMouseDown = (e: React.MouseEvent) => {
    e.stopPropagation();
    e.preventDefault();
    if (!thRef.current) return;
    
    const startX = e.clientX;
    const startWidth = thRef.current.getBoundingClientRect().width;

    const doDrag = (moveEvent: MouseEvent) => {
      document.body.style.userSelect = 'none';
      document.body.style.cursor = 'col-resize';
      const deltaX = moveEvent.clientX - startX;
      const newWidth = Math.max(minWidth || 60, startWidth + deltaX);
      if (onResize) {
        onResize(null, { size: { width: newWidth } });
      }
    };

    const stopDrag = () => {
      document.body.style.userSelect = '';
      document.body.style.cursor = '';
      document.removeEventListener('mousemove', doDrag);
      document.removeEventListener('mouseup', stopDrag);
    };

    document.addEventListener('mousemove', doDrag);
    document.addEventListener('mouseup', stopDrag);
  };

  if (!initialWidth) {
    return <th {...restProps} />;
  }

  return (
    <th 
      {...restProps} 
      ref={thRef}
      style={{ 
        ...restProps.style, 
        width: initialWidth,
        position: 'relative',
        overflow: 'hidden',
        textOverflow: 'ellipsis',
        whiteSpace: 'nowrap'
      }}
    >
      <div style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', paddingRight: 10 }}>
        {restProps.children}
      </div>
      <div
        onMouseDown={handleMouseDown}
        onClick={(e) => e.stopPropagation()}
        style={{
          position: 'absolute',
          right: 0,
          top: 0,
          bottom: 0,
          width: 8,
          cursor: 'col-resize',
          zIndex: 100,
          userSelect: 'none'
        }}
        className="resizable-trigger"
      />
    </th>
  );
};
const { Option } = Select;
const { useBreakpoint } = Grid;

// ===== 生成模型组 GMID (6位数字，以5开头) =====
const getGmid = (originalId: string): string => {
  if (!originalId || originalId.trim() === '') return '';
  let hash = 0;
  for (let i = 0; i < originalId.length; i++) {
    hash = (hash << 5) - hash + originalId.charCodeAt(i);
    hash |= 0;
  }
  const suffix = (Math.abs(hash) % 100000).toString().padStart(5, '0');
  return `5${suffix}`;
};

// ===== 分组展示组件 =====
const GroupedModelTable: React.FC<{ group: { key: string; model_id: string; children: ModelModel[]; count: number }; columns: any[]; isLight: boolean; forceCollapsed?: boolean; onRefresh?: () => void; setModels?: React.Dispatch<React.SetStateAction<ModelModel[]>>; isBatchEditMode?: boolean; selectedRowKeys?: React.Key[]; setSelectedRowKeys?: React.Dispatch<React.SetStateAction<React.Key[]>>; isLibrary?: boolean }> = ({ group, columns, isLight, forceCollapsed, onRefresh, setModels, isBatchEditMode, selectedRowKeys = [], setSelectedRowKeys, isLibrary }) => {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(true);
  const [modalVisible, setModalVisible] = useState(false);
  const [desc, setDesc] = useState('');
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (forceCollapsed) {
      setExpanded(false);
    } else {
      setExpanded(true);
    }
  }, [forceCollapsed]);


  const firstChild = group.children[0];
  const [groupDesc, setGroupDesc] = useState(firstChild?.description || '');

  useEffect(() => {
    setGroupDesc(firstChild?.description || '');
  }, [firstChild?.description]);

  const handleOpenModal = (e: React.MouseEvent) => {
    e.stopPropagation();
    setDesc(firstChild?.description || '');
    setModalVisible(true);
  };

  const handleSaveDescription = async () => {
    // 1. 立即关闭弹窗并更新前端本地简介和父状态，提供即时无感响应
    setGroupDesc(desc);
    setModalVisible(false);
    if (setModels) {
      const childrenIds = new Set(group.children.map(c => c.id));
      setModels(prev => prev.map(m => {
        if (childrenIds.has(m.id)) {
          return { ...m, description: desc };
        }
        return m;
      }));
    }

    // 2. 后台异步调用 API 进行持久化，不让页面刷新或闪烁
    try {
      await Promise.all(
        group.children.map(m =>
          request.put(`/models/${m.id}`, { description: desc })
        )
      );
    } catch (err: any) {
      console.error('更新模型组简介失败:', err);
    }
  };

  const applyGroupPatch = async (patch: { is_active?: number; enable_log_content?: number }) => {
    const ids = group.children.map(c => c.id);
    setModels?.(prev => prev.map(m => (ids.includes(m.id) ? { ...m, ...patch } : m)));
    try {
      await Promise.all(ids.map(id => request.put(`/models/${id}`, patch)));
    } catch (err) {
      console.error(err);
      onRefresh?.();
    }
  };

  return (
    <div 
      style={{ 
        marginBottom: 16,
        borderRadius: 16,
        border: isLight ? '1px solid #d9d9d9' : '1px solid #303030',
        background: isLight ? '#ffffff' : '#141414',
        boxShadow: isLight ? '0 2px 8px rgba(0,0,0,0.04)' : '0 2px 8px rgba(0,0,0,0.2)',
        transition: 'all 0.4s cubic-bezier(0.175, 0.885, 0.32, 1.275)',
        transform: 'scale(1)',
        overflow: 'hidden',
        position: 'relative'
      }}
      onMouseEnter={(e) => {
        if (!expanded) {
          e.currentTarget.style.transform = 'translateY(-2px) scale(1.002)';
          e.currentTarget.style.boxShadow = isLight ? '0 12px 24px rgba(0,0,0,0.08)' : '0 12px 24px rgba(0,0,0,0.2)';
          e.currentTarget.style.borderColor = isLight ? '#d9d9d9' : '#404040';
        }
      }}
      onMouseLeave={(e) => {
        if (!expanded) {
          e.currentTarget.style.transform = 'scale(1)';
          e.currentTarget.style.boxShadow = '0 2px 8px rgba(0,0,0,0.04)';
          e.currentTarget.style.borderColor = isLight ? '#d9d9d9' : '#303030';
        }
      }}
    >
      <Modal
        title={t('models.group_desc_modal_title', '设置模型组简介说明')}
        open={modalVisible}
        onCancel={(e) => {
          e.stopPropagation();
          setModalVisible(false);
        }}
        footer={[
          <Button key="cancel" onClick={(e) => { e.stopPropagation(); setModalVisible(false); }}>
            {t('common.cancel', '取消')}
          </Button>,
          <Button key="submit" type="primary" loading={saving} onClick={(e) => { e.stopPropagation(); handleSaveDescription(); }}>
            {t('common.save', '保存')}
          </Button>
        ]}
        destroyOnClose
        centered
        width={500}
      >
        <div style={{ padding: '12px 0' }} onClick={(e) => e.stopPropagation()}>
          <div style={{ marginBottom: 8 }}>
            <Text type="secondary">
              {t('models.group_desc_sync_hint', {
                modelId: group.model_id,
                count: group.count,
                defaultValue: `此说明将同步应用到模型组 ${group.model_id} 下的所有模型变体 (${group.count} 个)：`,
              })}
            </Text>
          </div>
          <Input.TextArea
            rows={4}
            value={desc}
            onChange={(e) => setDesc(e.target.value)}
            placeholder={t('models.group_desc_placeholder', '请输入模型组的简介说明...')}
            maxLength={1000}
            showCount
          />
        </div>
      </Modal>

      {/* 组头 */}
      <div
        onClick={() => setExpanded(!expanded)}
        style={{
          display: 'flex', alignItems: 'center', gap: 12,
          padding: '10px 16px', cursor: 'pointer',
          background: expanded ? (isLight ? '#fafafa' : '#1a1a1a') : 'transparent',
          borderBottom: expanded ? (isLight ? '1px solid #f0f0f0' : '1px solid #303030') : '1px solid transparent',
          transition: 'all 0.3s ease',
          userSelect: 'none',
        }}
      >
        <span style={{ 
          color: expanded ? (isLight ? '#000' : '#fff') : '#8c8c8c', 
          fontSize: 14, 
          transition: 'all 0.4s cubic-bezier(0.68, -0.55, 0.265, 1.55)', 
          transform: expanded ? 'rotate(90deg)' : 'rotate(0deg)',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          width: 24, height: 24, borderRadius: '50%',
          background: expanded ? (isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.1)') : 'transparent',
        }}>
          <RightOutlined />
        </span>

        {/* Logo */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 16, flex: 1, minWidth: 0 }}>
          <div style={{ 
            padding: 4, borderRadius: 12, 
            background: isLight ? '#fff' : '#141414',
            boxShadow: isLight ? '0 2px 8px rgba(0,0,0,0.06)' : '0 2px 8px rgba(0,0,0,0.2)',
            border: isLight ? '1px solid #f0f0f0' : '1px solid #303030'
          }}>
            <ModelListLogo logo={group.children.find(m => m.logo)?.logo || firstChild.logo} fallbackName={firstChild.name || group.model_id} />
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ 
                fontFamily: 'var(--font-family, Inter, sans-serif)', 
                fontSize: 16, 
                fontWeight: 700, 
                color: 'var(--text-color, inherit)',
                letterSpacing: '-0.3px'
              }}>
                {group.model_id}
              </span>
              <span style={{
                fontSize: 12, fontWeight: 500, lineHeight: '20px',
                padding: '0 8px', borderRadius: 4,
                background: isLight ? '#f5f5f5' : '#1f1f1f', 
                color: isLight ? '#595959' : '#a6a6a6',
                border: isLight ? '1px solid #e8e8e8' : '1px solid #303030'
              }}>
                GMID: {getGmid(group.model_id)}
              </span>
              <span style={{
                fontSize: 12, fontWeight: 500, lineHeight: '20px',
                padding: '0 8px', borderRadius: 4,
                background: isLight ? '#f5f5f5' : '#1f1f1f', 
                color: isLight ? '#595959' : '#a6a6a6',
                border: isLight ? '1px solid #e8e8e8' : '1px solid #303030'
              }}>
                {t('models.group_variants_count', { count: group.count, defaultValue: `${group.count} 个变体` })}
              </span>
            </div>


            {groupDesc && (
              <div 
                style={{ 
                  fontSize: 12, 
                  color: 'var(--text-secondary, #8c8c8c)', 
                  marginTop: 4, 
                  whiteSpace: 'nowrap', 
                  overflow: 'hidden', 
                  textOverflow: 'ellipsis', 
                  maxWidth: '500px'
                }}
                title={groupDesc}
              >
                {t('models.group_desc_prefix', '简介:')} {groupDesc}
              </div>
            )}
          </div>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 10, paddingRight: 8, flexShrink: 0 }} onClick={(e) => e.stopPropagation()}>
          <Tooltip title={t('models.group_desc_modal_title', '设置模型组简介说明')}>
            <Button
              type="text"
              icon={<SettingOutlined style={{ fontSize: 16 }} />}
              onClick={handleOpenModal}
              style={{ 
                display: 'flex', 
                alignItems: 'center', 
                justifyContent: 'center',
                width: 28,
                height: 28,
                borderRadius: '50%',
                color: isLight ? '#8c8c8c' : '#8c8c8c',
              }}
            />
          </Tooltip>
          {!isLibrary && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Text type="secondary" style={{ fontSize: 12, lineHeight: '20px', whiteSpace: 'nowrap' }}>{t('models.enable_switch_label', '启用')}</Text>
              <Switch size="small" checked={group.children.every(m => m.is_active === 1)} onChange={(on) => applyGroupPatch({ is_active: on ? 1 : 0 })} />
            </div>
          )}
          {!isLibrary && (
            <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <Text type="secondary" style={{ fontSize: 12, lineHeight: '20px', whiteSpace: 'nowrap' }}>{t('models.context_label', '上下文')}</Text>
              <Switch size="small" checked={group.children.every(m => m.enable_log_content === 1)} onChange={(on) => applyGroupPatch({ enable_log_content: on ? 1 : 0 })} />
            </div>
          )}
        </div>
      </div>

      {/* 展开的子表 */}
      {expanded && (
        <div 
          className="slide-down-enter"
          style={{ 
            background: 'transparent',
            padding: 0,
            transformOrigin: 'top',
          }}
        >
          <style>{`
            @keyframes slideDownEnter {
              0% { opacity: 0; transform: translateY(-10px) scaleY(0.95); }
              100% { opacity: 1; transform: translateY(0) scaleY(1); }
            }
            .slide-down-enter {
              animation: slideDownEnter 0.4s cubic-bezier(0.16, 1, 0.3, 1) forwards;
            }
            .expanded-model-table .ant-table {
              background: transparent !important;
              border-radius: 0 !important;
            }
            .expanded-model-table .ant-table-container {
              background: transparent !important;
              border-radius: 0 !important;
              overflow: hidden;
            }
            .expanded-model-table .ant-table-cell {
              background: transparent;
            }

            .expanded-model-table .ant-table-tbody > tr:not(.ant-table-measure-row) > td {
              border-bottom: 1px solid ${isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.04)'} !important;
              transition: background 0.3s;
            }
            .expanded-model-table .ant-table-tbody > tr:not(.ant-table-measure-row):hover > td {
              background: ${isLight ? '#fafafa' : '#1f1f1f'} !important;
            }
            .expanded-model-table .ant-table-tbody > tr:not(.ant-table-measure-row):last-child > td {
              border-bottom: none !important;
            }
          `}</style>
          <Table
            className="expanded-model-table compact-table"
            dataSource={group.children}
            columns={columns}
            rowKey={modelRowKey}
            size="small"
            pagination={false}
            showHeader={false}
            tableLayout="fixed"
            style={{ marginBottom: 0 }}
            rowSelection={isBatchEditMode ? {
              selectedRowKeys,
              onChange: (newKeys: React.Key[]) => {
                if (setSelectedRowKeys) {
                  setSelectedRowKeys(prev => {
                    const currentGroupRowKeys = new Set(group.children.map(c => modelRowKey(c)));
                    const otherGroupKeys = prev.filter(k => !currentGroupRowKeys.has(String(k)));
                    return [...otherGroupKeys, ...newKeys];
                  });
                }
              }
            } : undefined}
          />
        </div>
      )}
    </div>
  );
};

const FeatureTagsSelect = ({ value = [], onChange, options = [] }: any) => {
  const { t } = useTranslation();
  const [inputValue, setInputValue] = useState('');
  
  const toggleOption = (opt: string) => {
    const next = value.includes(opt) ? value.filter((v: string) => v !== opt) : [...value, opt];
    onChange?.(next);
  };
  
  const handleAddCustom = (e: any) => {
    if (e.key === 'Enter' && inputValue.trim()) {
      e.preventDefault();
      const newTag = inputValue.trim();
      if (!value.includes(newTag)) {
        onChange?.([...value, newTag]);
      }
      setInputValue('');
    }
  };

  const removeCustom = (opt: string) => {
    onChange?.(value.filter((v: string) => v !== opt));
  };

  const customTags = value.filter((v: string) => !options.includes(v));

  return (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
      {options.map((opt: string) => (
        <Tag.CheckableTag 
          key={opt}
          checked={value.includes(opt)} 
          onChange={() => toggleOption(opt)}
          style={{ 
            border: '1px solid', 
            borderColor: value.includes(opt) ? 'transparent' : 'var(--border-color, rgba(128,128,128,0.2))', 
            padding: '4px 12px', 
            fontSize: 13,
            lineHeight: '22px'
          }}
        >
          {opt}
        </Tag.CheckableTag>
      ))}
      {customTags.map((opt: string) => (
        <Tag 
          key={opt} 
          closable 
          onClose={(e) => { e.preventDefault(); removeCustom(opt); }}
          color="blue"
          style={{ padding: '4px 12px', fontSize: 13, border: 'none', lineHeight: '22px' }}
        >
          {opt}
        </Tag>
      ))}
      <Input 
        size="small" 
        style={{ width: 140, height: 32, borderRadius: 6 }} 
        placeholder={t('models.custom_tag_placeholder', '+ 自定义并回车')} 
        value={inputValue}
        onChange={e => setInputValue(e.target.value)}
        onKeyDown={handleAddCustom}
      />
    </div>
  );
};

const Models: React.FC = () => {
  const { t, i18n } = useTranslation();
  const translateForwardCategory = (cat: string): string => {
    switch (cat) {
      case '视频': return t('forward_rules.cat_video', '视频');
      case '图片': return t('forward_rules.cat_image', '图片');
      case '聊天': return t('forward_rules.cat_chat', '聊天');
      case '音频': return t('forward_rules.cat_audio', '音频');
      case '语音': return t('forward_rules.cat_speech', '语音');
      case '媒体工具': return t('forward_rules.cat_media_tool', '媒体工具');
      case '通用': return t('forward_rules.cat_general', '通用');
      case '排序': return t('forward_rules.cat_rerank', '排序');
      case '向量': return t('forward_rules.cat_embedding', '向量');
      default: return cat;
    }
  };
  const tableContainerRef = useRef<HTMLDivElement>(null);
  const { page: currentPage, pageSize, setPage: setCurrentPage, onChange } = useListPager();
  const isEn = i18n.language === 'en';
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const operationTz = settings?.site?.default_timezone?.trim() || 'Asia/Shanghai';
  const adminTz = settings?.site?.admin_display_timezone?.trim() || operationTz;
  const navigate = useNavigate();
  const location = useLocation();
  const { id: routeParamId } = useParams<{ id?: string }>();
  const [searchParams, setSearchParams] = useSearchParams();
  const normalizedPath = location.pathname.replace(/\/$/, '');
  const isNewRoute = /\/models\/new$/.test(normalizedPath);
  const isLibraryEditRoute = /\/models\/library\/edit\/[^/]+$/.test(normalizedPath);
  const isEditRoute = /\/models\/edit\/[^/]+$/.test(normalizedPath);
  const routeEditId = (isEditRoute || isLibraryEditRoute) ? routeParamId : undefined;
  const isEditorOpen = isNewRoute || isEditRoute || isLibraryEditRoute;
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const auxiliaryCurrencies = useMemo(() => {
    const list = settings?.currency?.auxiliary_currencies;
    return Array.isArray(list) ? list.filter(c => c.enabled) : [];
  }, [settings?.currency?.auxiliary_currencies]);
  const [selectedCurrencyCode, setSelectedCurrencyCode] = useState<string>('');
  const [models, setModels] = useState<ModelModel[]>([]);
  const [loading, setLoading] = useState(true);
  const [showGroupsOnly, setShowGroupsOnly] = useState(false);
  const [editingModel, setEditingModel] = useState<ModelModel | null>(null);
  const [billingType, setBillingType] = useState('tokens');
  const [saving, setSaving] = useState(false);
  const [aliasEnabled, setAliasEnabled] = useState(false);  // 模型ID别名映射开关（本地UI状态）
  const [form] = Form.useForm();
  const screens = useBreakpoint();

  // Classification State
  const [allProviders, setAllProviders] = useState<any[]>([]);
  const [allApiProviders, setAllApiProviders] = useState<any[]>([]);
  const [allTypes, setAllTypes] = useState<any[]>([]);
  const [providersStats, setProvidersStats] = useState<any[]>([]);
  const [apiProvidersStats, setApiProvidersStats] = useState<any[]>([]);
  const [typesStats, setTypesStats] = useState<any[]>([]);
  const [allForwardRules, setAllForwardRules] = useState<any[]>([]);
  const [allBillingRules, setAllBillingRules] = useState<any[]>([]);
  const [selectedProvider, setSelectedProvider] = useState<number | null>(null);
  const [selectedApiProvider, setSelectedApiProvider] = useState<number | null>(null);
  const [selectedType, setSelectedType] = useState<number | null>(null);
  const [isProviderManagerVisible, setIsProviderManagerVisible] = useState(false);
  const [isApiProviderManagerVisible, setIsApiProviderManagerVisible] = useState(false);
  const [isTypeManagerVisible, setIsTypeManagerVisible] = useState(false);
  const [searchKeyword, setSearchKeyword] = useState('');
  const [sourceFilter, setSourceFilter] = useState<ModelSourceFilter>(() => (
    /\/models\/library\/edit\//.test(window.location.pathname) || new URLSearchParams(window.location.search).get('source') === 'library'
      ? 'library'
      : 'custom'
  ));
  const [publishingId, setPublishingId] = useState<string | null>(null);
  const [sourceCounts, setSourceCounts] = useState<{ custom: number; library: number } | null>(null);
  const isLibrary = sourceFilter === 'library';
  type ActiveRightPanel = 'billing' | 'forwarding' | 'provider' | 'api_provider' | 'type' | 'billing_rule' | 'forward_rules';
  const [activeRightPanel, setActiveRightPanel] = useState<ActiveRightPanel | null>('provider');
  const [billingTypeFilter, setBillingTypeFilter] = useState<string>('tokens');
  const [billingRuleFilter, setBillingRuleFilter] = useState<string>('all');
  const [billingSearchKeyword, setBillingSearchKeyword] = useState<string>('');
  const [forwardRuleSearchKeyword, setForwardRuleSearchKeyword] = useState<string>('');
  const [forwardRuleCategoryFilter, setForwardRuleCategoryFilter] = useState<string>('all');
  const [forwardRuleSourceFilter, setForwardRuleSourceFilter] = useState<'all' | 'system' | 'custom' | 'plugin'>('all');
  const [sortType, setSortType] = useState<string>('order_desc');
  const [recentlyAddedId, setRecentlyAddedId] = useState<number | null>(null);
  const [tableBillingTypeFilter, setTableBillingTypeFilter] = useState<string>('all');
  const [tableStatusFilter, setTableStatusFilter] = useState<'all' | 'active' | 'disabled'>('all');
  const [tableChannelFilter, setTableChannelFilter] = useState<'all' | 'unavailable' | 'available'>('all');
  const [tableContextFilter, setTableContextFilter] = useState<'all' | 'enabled' | 'disabled'>('all');
  const [tableIdleFilter, setTableIdleFilter] = useState<'all' | 'called_24h' | 'called_3d' | 'called_7d' | 'idle_7d' | 'idle_30d' | 'never'>('all');
  const [tkeapiSourceFilter, setTkeapiSourceFilter] = useState<'all' | 'site' | 'tkeapi_model_source'>('all');
  const [tableTaxModeFilter, setTableTaxModeFilter] = useState<'all' | 'included' | 'excluded' | 'none'>('all');
  const [tableTaxRateFilter, setTableTaxRateFilter] = useState<number | null>(null);
  const availableTaxRates = useMemo(() => {
    const rates = new Set<number>([1, 3, 6, 13]);
    allBillingRules.forEach((b: any) => {
      const meta = parseBillingTaxMeta(b.extended_config);
      if (meta && meta.rate !== null) rates.add(meta.rate);
    });
    return Array.from(rates).sort((a, b) => a - b);
  }, [allBillingRules]);
  const modelsQueryGuard = useRef(new QueryGuard());
  const statsQueryGuard = useRef(new QueryGuard());
  const newFormReadyRef = useRef(false);
  const hydratedEditKeyRef = useRef<string | null>(null);
  const logoManuallyEditedRef = useRef(false);
  const [classificationsReady, setClassificationsReady] = useState(false);
  const [activeMirror, setActiveMirror] = useState<{
    source_id: number;
    source_name: string;
    source_code: string;
  } | null>(null);

  // 列表只按分类拉 /models；关键词本地筛
  const fetchModels = async () => {
    const signal = modelsQueryGuard.current.begin();
    setLoading(true);
    try {
      const params = buildClassificationParams(selectedProvider, selectedApiProvider, selectedType, sourceFilter);
      const resp = await (request.get('/models', { params, signal }) as unknown as Promise<{
        data: ModelModel[];
        active_mirror?: { source_id: number; source_name: string; source_code: string } | null;
      }>);
      if (!modelsQueryGuard.current.isCurrent(signal)) return;
      setModels(Array.isArray(resp?.data) ? resp.data : []);
      setActiveMirror(resp?.active_mirror ?? null);
    } catch (e) {
      if (isRequestAborted(e)) return;
      console.error(e);
      if (modelsQueryGuard.current.isCurrent(signal)) setModels([]);
    } finally {
      if (modelsQueryGuard.current.isCurrent(signal)) setLoading(false);
    }
  };

  // 分类角标交叉计数
  const fetchClassificationsStats = async () => {
    const signal = statsQueryGuard.current.begin();
    try {
      const params = buildClassificationParams(selectedProvider, selectedApiProvider, selectedType, sourceFilter);
      const resp = await (request.get('/classifications/stats', { params, signal }) as any);
      if (!statsQueryGuard.current.isCurrent(signal)) return;
      setProvidersStats([...(resp.providers || []), unclassifiedChip(resp.unclassified_providers)]);
      setApiProvidersStats([...(resp.api_providers || []), unclassifiedChip(resp.unclassified_api_providers)]);
      setTypesStats([...(resp.types || []), unclassifiedChip(resp.unclassified_types)]);
      const counts = resp.source_counts;
      if (counts) {
        setSourceCounts({
          custom: Number(counts.custom) || 0,
          library: Number(counts.library) || 0,
        });
      }
    } catch (e) {
      if (isRequestAborted(e)) return;
      console.error(e);
    }
  };

  const fetchAllClassifications = async () => {
    try {
      const [provResp, apiProvResp, typeResp, rules, brs] = await Promise.all([
        request.get('/model-providers') as Promise<any>,
        request.get('/model-api-providers') as Promise<any>,
        request.get('/model-types') as Promise<any>,
        request.get('/forward-rules') as Promise<any>,
        request.get('/billing-rules') as Promise<any>
      ]);
      setAllProviders(Array.isArray(provResp) ? provResp.filter(p => p.is_active) : []);
      setAllApiProviders(Array.isArray(apiProvResp) ? apiProvResp.filter(p => p.is_active) : []);
      setAllTypes(Array.isArray(typeResp) ? typeResp.filter(t => t.is_active) : []);
      setAllForwardRules(Array.isArray(rules) ? rules.filter(r => r.is_active) : []);
      setAllBillingRules(Array.isArray(brs) ? brs.filter(b => b.is_active === 1) : []);
    } catch (e) {
      console.error(e);
    } finally {
      setClassificationsReady(true);
    }
  };

  useEffect(() => {
    fetchModels();
    fetchClassificationsStats();
  }, [selectedProvider, selectedApiProvider, selectedType, sourceFilter]);

  useEffect(() => {
    setCurrentPage(1);
  }, [selectedProvider, selectedApiProvider, selectedType, searchKeyword, sourceFilter, tkeapiSourceFilter, tableIdleFilter]);

  useEffect(() => {
    if (isLibrary && (sortType === 'last_used_desc' || sortType === 'idle_desc')) {
      setSortType('order_desc');
    }
  }, [isLibrary, sortType]);

  // 随列表数据加载捕捉一次快照时刻（不做实时定时器刷新，零前端轮询与重渲染开销）
  const modelsSnapshotNowMs = useMemo(() => Date.now(), [models]);

  const tkeapiModelCount = useMemo(
    () => models.filter(m => Array.isArray(m.tkeapi_sources) && m.tkeapi_sources.length > 0).length,
    [models],
  );

  useEffect(() => {
    if (tkeapiSourceFilter !== 'all' && tkeapiModelCount === 0) {
      setTkeapiSourceFilter('all');
    }
  }, [tkeapiModelCount, tkeapiSourceFilter]);

  const getSingleTkeapiRemoteModelId = (record?: ModelModel | null): string | null => {
    const sources = record?.tkeapi_sources;
    if (!Array.isArray(sources) || sources.length === 0) return null;
    const distinct = Array.from(
      new Set(sources.map((s) => (s.remote_model_id || '').trim()).filter(Boolean)),
    );
    return distinct.length === 1 ? distinct[0] : null;
  };

  const editingTkeapiRemoteModelId = useMemo(
    () => getSingleTkeapiRemoteModelId(editingModel),
    [editingModel],
  );

  const renderPluginSourceTag = (record: ModelModel) => {
    const src = record.plugin_source;
    if (!src) return null;
    const label = t('models.from_plugin', {
      plugin: src.plugin_title,
      defaultValue: `来源于 ${src.plugin_title}`,
    });
    return (
      <Tag
        color="purple"
        icon={<AppstoreOutlined />}
        onClick={(e) => {
          e.stopPropagation();
          navigate(`/${adminPath}/plugins/${src.plugin_name}/config`);
        }}
        style={{
          margin: 0,
          fontSize: 10,
          lineHeight: '16px',
          padding: '0 5px',
          width: 'fit-content',
          maxWidth: '100%',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          cursor: 'pointer',
        }}
      >
        {label}
      </Tag>
    );
  };

  const statusBadgeBaseStyle: React.CSSProperties = {
    display: 'inline-flex',
    alignItems: 'center',
    gap: 2,
    padding: '0 4px',
    borderRadius: 3,
    fontSize: 10,
    lineHeight: '16px',
    whiteSpace: 'nowrap',
  };

  const renderActiveBadge = (active: boolean | number) => {
    const on = Boolean(active);
    return (
      <span style={{
        ...statusBadgeBaseStyle,
        background: on ? 'rgba(128, 128, 128, 0.06)' : 'transparent',
        color: on ? 'var(--text-color, inherit)' : '#8c8c8c',
        border: on ? '1px solid rgba(128, 128, 128, 0.18)' : '1px dashed rgba(128, 128, 128, 0.32)',
      }}>
        {on ? t('common.active', '激活') : t('models.status_disabled_short', '禁用')}
      </span>
    );
  };

  const renderUnavailableBadge = () => (
    <span style={{
      ...statusBadgeBaseStyle,
      background: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(255, 255, 255, 0.08)',
      color: isLight ? '#6b7280' : 'rgba(255, 255, 255, 0.5)',
      border: `1px solid ${isLight ? 'rgba(24, 24, 27, 0.12)' : 'rgba(255, 255, 255, 0.14)'}`,
    }}>
      {t('models.status_unavailable', '暂不可用')}
    </span>
  );

  const renderContextBadge = () => (
    <span style={{
      ...statusBadgeBaseStyle,
      background: 'rgba(22, 119, 255, 0.08)',
      color: '#1677ff',
      border: '1px solid rgba(22, 119, 255, 0.2)',
    }}>
      {t('models.context_label', '上下文')}
    </span>
  );

  const renderLastUsedBlock = (record: ModelModel, compact = true) => {
    const info = getModelIdleInfo(record, modelsSnapshotNowMs);
    const timeText = info.hasCalled
      ? formatApiDateTime(record.last_used_at)
      : t('models.never_called', '从未调用');
    const idleTextColor =
      info.tier === 'danger'
        ? (isLight ? '#262626' : 'rgba(255, 255, 255, 0.88)')
        : info.tier === 'warn'
          ? (isLight ? '#595959' : 'rgba(255, 255, 255, 0.68)')
          : info.tier === 'mild'
            ? (isLight ? '#8c8c8c' : 'rgba(255, 255, 255, 0.48)')
            : null;
    const nativeTitle = `${t('models.last_used_tooltip_time', {
      time: timeText,
      defaultValue: '最后调用：{{time}}',
    })} · ${t('models.last_used_async_hint', '非实时刷新（约每 5 分钟异步同步）')}`;

    return (
      <div
        title={nativeTitle}
        style={{
          display: 'flex',
          flexDirection: compact ? 'column' : 'row',
          alignItems: compact ? 'flex-start' : 'center',
          flexWrap: compact ? 'nowrap' : 'wrap',
          gap: compact ? 2 : 6,
          maxWidth: '100%',
        }}
      >
        <span
          style={{
            fontSize: 11,
            lineHeight: '15px',
            color: info.hasCalled
              ? 'var(--text-secondary, #8c8c8c)'
              : isLight
                ? '#9ca3af'
                : 'rgba(255, 255, 255, 0.42)',
            fontVariantNumeric: 'tabular-nums',
            whiteSpace: 'nowrap',
          }}
        >
          {timeText}
        </span>
        {idleTextColor && (
          <span
            style={{
              fontSize: 11,
              lineHeight: '15px',
              color: idleTextColor,
              fontWeight: info.tier === 'danger' || info.tier === 'warn' ? 500 : 400,
              whiteSpace: 'nowrap',
            }}
          >
            {t('models.idle_days_badge', {
              days: info.idleDays,
              defaultValue: '闲置 {{days}} 天',
            })}
          </span>
        )}
      </div>
    );
  };

  const renderTkeapiSourceTag = (record: ModelModel) => {
    const sources = record.tkeapi_sources;
    if (!Array.isArray(sources) || sources.length === 0) return null;
    const label = sources.length === 1
      ? `${t('models.tkeapi_source_tag', 'TKEAPI模型源')} · ${sources[0].source_name}`
      : `${t('models.tkeapi_source_tag', 'TKEAPI模型源')} (${sources.length})`;
    return (
      <Tag
        color="cyan"
        icon={<ApiOutlined />}
        onClick={(e) => {
          e.stopPropagation();
          navigate(tkeapiModelSourcePluginPath(adminPath));
        }}
        style={{
          margin: 0,
          fontSize: 10,
          lineHeight: '16px',
          padding: '0 5px',
          width: 'fit-content',
          maxWidth: '100%',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          cursor: 'pointer',
        }}
      >
        {label}
      </Tag>
    );
  };

  const renderTkeapiAutoRaiseTag = (record: ModelModel) => {
    const sources = record.tkeapi_sources;
    if (!Array.isArray(sources) || sources.length === 0) return null;
    const syncSources = sources.filter((s) => s.price_sync);
    const enabledSources = sources.filter((s) => !s.price_sync && s.auto_raise_both);
    if (syncSources.length === 0 && enabledSources.length === 0) return null;
    const syncAllOff = syncSources.length > 0 && syncSources.every((s) => s.auto_sync_off);
    const raiseAllOff = enabledSources.length > 0 && enabledSources.every((s) => s.auto_sync_off);
    return (
      <>
        {syncSources.length > 0 ? (
          <Tooltip
            title={
              syncAllOff
                ? `TKEAPI模型源（${syncSources.map((s) => s.source_name).join('、')}）为「价格同步」模式，但此模型已例外关闭定时自动同步（仅手动刷新或保存时更新价格）`
                : `TKEAPI模型源（${syncSources.map((s) => s.source_name).join('、')}）已开启价格同步：本站销售价同步源站公开售价，本站限价同步源站生效拿货价保底防亏`
            }
          >
            <Tag
              color={syncAllOff ? 'orange' : 'cyan'}
              icon={syncAllOff ? <PauseCircleOutlined /> : <SyncOutlined />}
              style={{
                margin: 0,
                fontSize: 10,
                lineHeight: '16px',
                padding: '0 5px',
                width: 'fit-content',
                cursor: 'help',
              }}
            >
              {syncAllOff ? '价格同步(已关同步)' : '价格同步'}
            </Tag>
          </Tooltip>
        ) : null}
        {enabledSources.length > 0 ? (
          <Tooltip
            title={
              raiseAllOff
                ? `TKEAPI模型源（${enabledSources.map((s) => s.source_name).join('、')}）为跟随加价公式，但此模型已例外关闭定时自动同步，变动跟随暂不生效（仅手动刷新单模型或编辑保存时重算）`
                : `TKEAPI模型源（${enabledSources.map((s) => s.source_name).join('、')}）已开启自动提底价和销售价，上游涨价时按加点/系数公式同步抬升底价与销售价`
            }
          >
            <Tag
              color={raiseAllOff ? 'orange' : 'blue'}
              icon={raiseAllOff ? <PauseCircleOutlined /> : <SyncOutlined />}
              style={{
                margin: 0,
                fontSize: 10,
                lineHeight: '16px',
                padding: '0 5px',
                width: 'fit-content',
                cursor: 'help',
              }}
            >
              {raiseAllOff ? '跟随加价(已关同步)' : '自动提底价+售价'}
            </Tag>
          </Tooltip>
        ) : null}
      </>
    );
  };

  useEffect(() => {
    fetchAllClassifications();
    return () => {
      modelsQueryGuard.current.dispose();
      statsQueryGuard.current.dispose();
    };
  }, []);

  useEffect(() => {
    if (isEditorOpen) return;
    const src = searchParams.get('source') === 'library' ? 'library' : 'custom';
    setSourceFilter(src);
  }, [isEditorOpen, searchParams]);

  useEffect(() => {
    if (isLibraryEditRoute || (isEditRoute && searchParams.get('source') === 'library')) {
      setSourceFilter('library');
    }
  }, [isLibraryEditRoute, isEditRoute, searchParams]);


  const formatPrice = (price: number | string | undefined | null) => {
    if (price === undefined || price === null || price === '') return '-';
    const num = Number(price);
    if (isNaN(num)) return String(price);
    if (selectedCurrencyCode === '') {
      return `${currencySymbol}${num}`;
    }
    const curr = auxiliaryCurrencies.find(c => c.code === selectedCurrencyCode);
    if (curr) {
      return `${curr.symbol}${(num * curr.exchange_rate).toFixed(6).replace(/\\.?0+$/, '')}`;
    }
    return `${currencySymbol}${num}`;
  };

  const handleCloseEditor = () => {
    navigate(modelListPath(adminPath, sourceFilter));
  };

  const isChatCacheReadModel = (typeId?: number | null, billingRuleId?: number | null): boolean => {
    const typeName = allTypes.find((item) => item.id === typeId)?.name || '';
    if (!typeName.includes('聊天')) return false;
    const br = allBillingRules.find((item) => item.id === billingRuleId);
    return billingRuleHasCacheRead(br);
  };

  const formatCacheReadBadgeSuffix = (
    record: ModelModel,
    regularVal: number | undefined,
    cacheReadVal: number | undefined,
    cacheReadEnabled: number | undefined,
  ): string => {
    if (cacheReadEnabled !== 1 || !isChatCacheReadModel(record.type_id, record.billing_rule_id)) return '';
    const reg = Number(regularVal || 1);
    const cr = cacheReadVal != null && Number(cacheReadVal) > 0 ? Number(cacheReadVal) : reg;
    if (Math.abs(cr - reg) <= 1e-6) return '';
    return ` · ${t('models.badge_cache_read_short', { rate: formatRate(cr), defaultValue: `读缓X${formatRate(cr)}` })}`;
  };

  const initNewModelForm = () => {
    setEditingModel(null);
    setBillingType('tokens');
    setBillingTypeFilter('tokens');
    setBillingRuleFilter('all');
    setForwardRuleCategoryFilter('all');
    setForwardRuleSourceFilter('all');
    setForwardRuleSearchKeyword('');
    setSaving(false);
    setAliasEnabled(false);
    setActiveRightPanel('provider');
    logoManuallyEditedRef.current = false;
    form.resetFields();
    form.setFieldsValue({
      is_active: true,
      enable_log_content: false,
      pre_deduction: 1,
      sort_order: 0,
      site_discount_enabled: true,
      site_discount: 1.0,
      limited_site_discount: 1.0,
      voucher_site_discount_enabled: false,
      voucher_site_discount: 1.0,
      global_discount_enabled: false,
      global_discount: 1.0,
      cache_read_site_discount_enabled: false,
      cache_read_site_discount: 1.0,
      cache_read_voucher_site_discount_enabled: false,
      cache_read_voucher_site_discount: 1.0,
      cache_read_global_discount_enabled: false,
      cache_read_global_discount: 1.0,
      cache_hit_enabled: false,
      cache_hit_mode: 'fixed',
      cache_read_min_pct: null,
      cache_read_range_max_pct: null,
      cache_read_max_pct: null,
      cache_refresh_min_calls: DEFAULT_CACHE_REFRESH_MIN_CALLS,
      cache_refresh_max_calls: DEFAULT_CACHE_REFRESH_MAX_CALLS,
    });
  };

  const handleAdd = () => {
    navigate(modelNewPath(adminPath));
  };

  const hydrateModelEditor = (record: ModelModel) => {
    setEditingModel(record);
    setBillingType('tokens');
    const matchedBr = allBillingRules.find((item) => item.id === record.billing_rule_id);
    setBillingTypeFilter(matchedBr?.billing_type || 'tokens');
    setBillingRuleFilter('all');
    setForwardRuleCategoryFilter('all');
    setForwardRuleSourceFilter('all');
    setForwardRuleSearchKeyword('');
    setSaving(false);
    setActiveRightPanel('provider');
    const currentProvider = allProviders.find((item) => item.id === record.provider_id);
    logoManuallyEditedRef.current = Boolean(record.logo && (!currentProvider || currentProvider.logo !== record.logo));

    let ruleIds: number[] = [];
    try {
      if (record.forward_rule_ids) {
        const parsed = JSON.parse(record.forward_rule_ids);
        // 保留所有有效规则 ID（含未启用插件或已停用规则，防止编辑其他字段时静默丢失原绑定）
        ruleIds = Array.isArray(parsed)
          ? parsed.filter((id: unknown): id is number => typeof id === 'number' && Number.isFinite(id))
          : [];
      }
    } catch (e) { }

    let featureAttributes: string[] = [];
    try {
      if (record.feature_attributes) {
        const parsed = JSON.parse(record.feature_attributes);
        featureAttributes = Array.isArray(parsed) ? parsed.filter((item) => typeof item === 'string') : [];
      }
    } catch (e) { }
    const typeName = allTypes.find((item) => item.id === record.type_id)?.name || '';
    if (typeName.includes('图片')) featureAttributes = normalizeImageFeatureAttrs(featureAttributes);

    const discountSchedule = unpackDiscountSchedule(record.discount_schedule);
    const cachePolicy = parseCacheHitPolicy(record.cache_hit_policy);
    const hydratedSiteDiscount = record.site_discount != null && Number(record.site_discount) > 0 ? Number(record.site_discount) : 1.0;
    const hydratedVoucherSiteDiscount = record.voucher_site_discount != null && Number(record.voucher_site_discount) > 0 ? Number(record.voucher_site_discount) : 1.0;
    const hydratedGlobalDiscount = record.global_discount != null && Number(record.global_discount) > 0 ? Number(record.global_discount) : 1.0;
    const isSeedance2Record = matchedBr?.billing_rule === 'seedance2.0';
    const hydratedResSiteDiscounts: Record<string, number> = { ...discountSchedule.limited.resolution_site_discounts };
    if (isSeedance2Record) {
      const legacyLimitedFloor = discountSchedule.limited.site_discount ?? hydratedSiteDiscount;
      getSeedance2Resolutions(matchedBr).forEach((rk) => {
        if (hydratedResSiteDiscounts[rk] === undefined) {
          hydratedResSiteDiscounts[rk] = legacyLimitedFloor;
        }
      });
    }
    const singleTkeapiRemoteId = getSingleTkeapiRemoteModelId(record);
    const hydratedAlias =
      (record.model_id_alias || '').trim() ||
      (singleTkeapiRemoteId && (record.model_id || '').trim() !== singleTkeapiRemoteId
        ? singleTkeapiRemoteId
        : '');
    form.setFieldsValue({
      ...record,
      model_id_alias: hydratedAlias,
      forward_rule_ids: ruleIds,
      feature_attributes: featureAttributes,
      sort_order: record.sort_order ?? 0,
      is_active: record.is_active === 1,
      enable_log_content: record.enable_log_content === 1,
      site_discount_enabled: record.site_discount_enabled === 1,
      voucher_site_discount_enabled: record.voucher_site_discount_enabled === 1,
      pre_deduction: record.pre_deduction != null && Number(record.pre_deduction) > 0 ? Number(record.pre_deduction) : 1,
      site_discount: hydratedSiteDiscount,
      voucher_site_discount: hydratedVoucherSiteDiscount,
      global_discount_enabled: record.global_discount_enabled === 1,
      global_discount: hydratedGlobalDiscount,
      cache_read_site_discount_enabled: record.cache_read_site_discount_enabled === 1,
      cache_read_site_discount: record.cache_read_site_discount_enabled === 1 && record.cache_read_site_discount != null && Number(record.cache_read_site_discount) > 0
        ? Number(record.cache_read_site_discount)
        : hydratedSiteDiscount,
      cache_read_voucher_site_discount_enabled: record.cache_read_voucher_site_discount_enabled === 1,
      cache_read_voucher_site_discount: record.cache_read_voucher_site_discount_enabled === 1 && record.cache_read_voucher_site_discount != null && Number(record.cache_read_voucher_site_discount) > 0
        ? Number(record.cache_read_voucher_site_discount)
        : hydratedVoucherSiteDiscount,
      cache_read_global_discount_enabled: record.cache_read_global_discount_enabled === 1,
      cache_read_global_discount: record.cache_read_global_discount_enabled === 1 && record.cache_read_global_discount != null && Number(record.cache_read_global_discount) > 0
        ? Number(record.cache_read_global_discount)
        : hydratedGlobalDiscount,
      limited_discount_enabled: discountSchedule.limited.enabled,
      limited_discount_rate: discountSchedule.limited.discount,
      limited_site_discount: discountSchedule.limited.site_discount ?? hydratedSiteDiscount,
      limited_resolution_discounts: discountSchedule.limited.resolution_discounts,
      limited_resolution_site_discounts: hydratedResSiteDiscounts,
      limited_discount_has_end: discountSchedule.limited.has_end,
      limited_discount_input_tz: discountSchedule.limited.edit_tz,
      limited_discount_end_at: discountSchedule.limited.has_end
        ? dayjs(convertWallDateTime(
          discountSchedule.limited.end_at_raw,
          operationTz,
          scheduleInputTzName(discountSchedule.limited.edit_tz, operationTz, adminTz),
        ))
        : null,
      discount_schedule_enabled: discountSchedule.enabled,
      discount_schedule_input_tz: discountSchedule.edit_tz,
      discount_schedule_has_end: !!discountSchedule.end_at_raw,
      discount_schedule_end_at: discountSchedule.end_at_raw
        ? dayjs(convertWallDateTime(
          discountSchedule.end_at_raw,
          operationTz,
          scheduleInputTzName(discountSchedule.edit_tz, operationTz, adminTz),
        ))
        : null,
      discount_slots: convertScheduleSlots(
        discountSchedule.slots,
        operationTz,
        scheduleInputTzName(discountSchedule.edit_tz, operationTz, adminTz),
      ),
      logo: record.logo || undefined,
      remark: record.remark,
      description: record.description,
      cache_hit_enabled: cachePolicy !== null,
      cache_hit_mode: cachePolicy?.mode ?? 'fixed',
      cache_read_min_pct: cachePolicy?.mode === 'range' ? cachePolicy.minPct : null,
      cache_read_range_max_pct: cachePolicy?.maxPct ?? null,
      cache_read_max_pct: cachePolicy?.maxPct ?? null,
      cache_refresh_min_calls: cachePolicy?.mode === 'range' ? cachePolicy.refreshMinCalls : DEFAULT_CACHE_REFRESH_MIN_CALLS,
      cache_refresh_max_calls: cachePolicy?.mode === 'range' ? cachePolicy.refreshMaxCalls : DEFAULT_CACHE_REFRESH_MAX_CALLS,
    });
    setAliasEnabled(hydratedAlias.length > 0);
  };

  const handleEdit = (record: ModelModel) => {
    navigate(modelEditPath(adminPath, record.mid || record.id, record.library_kind));
  };

  useEffect(() => {
    if (!isNewRoute) {
      newFormReadyRef.current = false;
      return;
    }
    if (newFormReadyRef.current) return;
    newFormReadyRef.current = true;
    initNewModelForm();
  }, [isNewRoute]);

  useEffect(() => {
    if (!routeEditId) {
      hydratedEditKeyRef.current = null;
      return;
    }
    if (loading || !classificationsReady) return;
    if (isLibraryEditRoute && sourceFilter !== 'library') return;
    if (isEditRoute && searchParams.get('source') === 'library' && sourceFilter !== 'library') return;
    const found = models.find((m) => {
      if (isLibraryEditRoute && m.library_kind !== 'catalog') return false;
      if (!isLibraryEditRoute && m.library_kind === 'catalog') return false;
      return m.mid && String(m.mid) === String(routeEditId);
    }) || models.find((m) => {
      if (isLibraryEditRoute && m.library_kind !== 'catalog') return false;
      if (!isLibraryEditRoute && m.library_kind === 'catalog') return false;
      return String(m.id) === String(routeEditId);
    });
    if (found) {
      const key = `${found.library_kind || 'listed'}-${found.mid || found.id}`;
      if (hydratedEditKeyRef.current === key) return;
      hydratedEditKeyRef.current = key;
      hydrateModelEditor(found);
    } else {
      message.error(t('models.not_found', '未找到指定模型'));
      handleCloseEditor();
    }
  }, [routeEditId, models, loading, classificationsReady, isLibraryEditRoute, isEditRoute, sourceFilter, searchParams]);

  const isFromLibrary = (record: ModelModel) =>
    typeof record.library_mid === 'string' && record.library_mid.trim() !== '';

  const isSystemPluginModel = (record: ModelModel) => Boolean(record.plugin_source);

  // 源自 TKEAPI 模型源（且非模型仓库预置）的模型不进入模型仓库，下架等价于直接删除站点模型
  const isFromTkeapiSource = (record: ModelModel) =>
    Array.isArray(record.tkeapi_sources) && record.tkeapi_sources.length > 0 && !isFromLibrary(record);

  // 源自 TKEAPI 模型源的模型固定使用托管直通转发规则，编辑页中「挂载转发规则组合」只读锁定
  const isEditingTkeapiForwardLocked = Boolean(
    editingModel && editingModel.library_kind !== 'catalog' && isFromTkeapiSource(editingModel),
  );

  const handleDelete = async (record: ModelModel) => {
    try {
      const url = record.library_kind === 'catalog' ? `/models/library/${record.id}` : `/models/${record.id}`;
      await request.delete(url);
      message.success(t('common.success'));
      fetchModels();
      fetchClassificationsStats();
      fetchAllClassifications();
    } catch (e) {
      console.error(e);
    }
  };

  const handlePublish = async (record: ModelModel) => {
    const isUnlisted = record.library_kind === 'unlisted';
    setPublishingId(modelRowKey(record));
    try {
      if (isUnlisted) {
        await request.post(`/models/${record.id}/relist`);
      } else {
        await request.post(`/models/library/${record.id}/publish`);
      }
      fetchModels();
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
    } finally {
      setPublishingId(null);
    }
  };

  const handleUnlist = async (record: ModelModel) => {
    setPublishingId(modelRowKey(record));
    try {
      await request.post(`/models/${record.id}/unlist`);
      fetchModels();
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
    } finally {
      setPublishingId(null);
    }
  };

  const [copyTarget, setCopyTarget] = useState<ModelModel | null>(null);
  const [copyName, setCopyName] = useState('');
  const [copying, setCopying] = useState(false);

  const openCopyModal = (record: ModelModel) => {
    setCopyTarget(record);
    const copySuffix = t('forward_rules.copy_suffix', '副本');
    setCopyName(record.name ? `${record.name} ${copySuffix}` : copySuffix);
  };

  const handleCopy = async () => {
    if (!copyTarget || copying) return;
    setCopying(true);
    try {
      const url = copyTarget.library_kind === 'catalog'
        ? `/models/library/${copyTarget.id}/copy`
        : `/models/${copyTarget.id}/copy`;
      await request.post(url, { name: copyName.trim() });
      message.success(t('models.copy_ok'));
      setCopyTarget(null);
      fetchModels();
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
    } finally {
      setCopying(false);
    }
  };

  const handleSave = async (values: any) => {
    try {
      const preDeductionNum = Number(values.pre_deduction);
      if (
        values.pre_deduction === undefined ||
        values.pre_deduction === null ||
        values.pre_deduction === '' ||
        !Number.isFinite(preDeductionNum) ||
        preDeductionNum <= 0
      ) {
        message.error(t('models.err_pre_deduction_positive', '预扣费必须大于 0'));
        return;
      }
      values.pre_deduction = preDeductionNum;
      // Cleanup arrays internally managed
      values.is_active = values.is_active ? 1 : 0;
      values.enable_log_content = values.enable_log_content ? 1 : 0;
      // 统一折扣限价 / 全站折扣：必须大于 0，不填跟随计费规则原价 1.0（免费只能在高级设置里配置）
      const positiveRate = (v: unknown): number | null => {
        if (v == null || v === '') return null;
        const n = Number(v);
        return Number.isFinite(n) && n > 0 ? n : null;
      };
      const prevSiteDiscount = positiveRate(editingModel?.site_discount) ?? 1.0;
      const prevVoucherSiteDiscount = positiveRate(editingModel?.voucher_site_discount) ?? 1.0;
      const prevGlobalDiscount = positiveRate(editingModel?.global_discount) ?? 1.0;
      values.site_discount = positiveRate(values.site_discount) ?? (values.site_discount_enabled ? 1.0 : prevSiteDiscount);
      values.voucher_site_discount = positiveRate(values.voucher_site_discount) ?? (values.voucher_site_discount_enabled ? 1.0 : prevVoucherSiteDiscount);
      values.global_discount = positiveRate(values.global_discount) ?? (values.global_discount_enabled ? 1.0 : prevGlobalDiscount);
      const isChatCacheRead = isChatCacheReadModel(values.type_id, values.billing_rule_id);
      if (isChatCacheRead) {
        values.cache_read_site_discount_enabled = values.site_discount_enabled && values.cache_read_site_discount_enabled ? 1 : 0;
        values.cache_read_voucher_site_discount_enabled = values.voucher_site_discount_enabled && values.cache_read_voucher_site_discount_enabled ? 1 : 0;
        values.cache_read_global_discount_enabled = values.global_discount_enabled && values.cache_read_global_discount_enabled ? 1 : 0;
        values.cache_read_site_discount = values.cache_read_site_discount_enabled
          ? (positiveRate(values.cache_read_site_discount) ?? values.site_discount)
          : values.site_discount;
        values.cache_read_voucher_site_discount = values.cache_read_voucher_site_discount_enabled
          ? (positiveRate(values.cache_read_voucher_site_discount) ?? values.voucher_site_discount)
          : values.voucher_site_discount;
        values.cache_read_global_discount = values.cache_read_global_discount_enabled
          ? (positiveRate(values.cache_read_global_discount) ?? values.global_discount)
          : values.global_discount;
        if (values.site_discount_enabled && values.global_discount_enabled && values.cache_read_global_discount_enabled) {
          const effCacheSite = values.cache_read_site_discount_enabled ? values.cache_read_site_discount : values.site_discount;
          if (values.cache_read_global_discount < effCacheSite - 1e-9) {
            message.error(t('models.err_cache_read_global_below_floor', {
              global: formatRate(values.cache_read_global_discount),
              floor: formatRate(effCacheSite),
              defaultValue: `缓存读取全站折扣 ${formatRate(values.cache_read_global_discount)} 低于${values.cache_read_site_discount_enabled ? '缓存读取 API 限价' : 'API 折扣限价'} ${formatRate(effCacheSite)}，请调整`,
            }));
            return;
          }
        }
      } else if (!editingModel) {
        values.cache_read_site_discount_enabled = 0;
        values.cache_read_voucher_site_discount_enabled = 0;
        values.cache_read_global_discount_enabled = 0;
        values.cache_read_site_discount = values.site_discount;
        values.cache_read_voucher_site_discount = values.voucher_site_discount;
        values.cache_read_global_discount = values.global_discount;
      } else {
        delete values.cache_read_site_discount_enabled;
        delete values.cache_read_voucher_site_discount_enabled;
        delete values.cache_read_global_discount_enabled;
        delete values.cache_read_site_discount;
        delete values.cache_read_voucher_site_discount;
        delete values.cache_read_global_discount;
      }
      const br = allBillingRules.find(b => b.id === values.billing_rule_id);
      const isSeedance2 = br?.billing_rule === 'seedance2.0';
      const activeSd2Res = isSeedance2 ? getSeedance2Resolutions(br) : [];
      const filteredResDiscounts: Record<string, number | null | undefined> = {};
      const filteredResSiteDiscounts: Record<string, number | null | undefined> = {};
      if (isSeedance2 && values.limited_resolution_discounts && typeof values.limited_resolution_discounts === 'object') {
        activeSd2Res.forEach((k) => {
          if (values.limited_resolution_discounts[k] !== undefined) {
            filteredResDiscounts[k] = values.limited_resolution_discounts[k];
          }
        });
      }
      if (isSeedance2 && values.site_discount_enabled && values.limited_resolution_site_discounts && typeof values.limited_resolution_site_discounts === 'object') {
        activeSd2Res.forEach((k) => {
          if (values.limited_resolution_site_discounts[k] !== undefined) {
            filteredResSiteDiscounts[k] = values.limited_resolution_site_discounts[k];
          }
        });
      }
      const limitedOn = !!values.global_discount_enabled && !!values.limited_discount_enabled;
      const rawLimitedSite = values.limited_site_discount;
      const limitedSiteDiscount = isSeedance2 || rawLimitedSite == null || rawLimitedSite === '' ? null : Number(rawLimitedSite);
      if (limitedOn && limitedSiteDiscount != null && !(Number.isFinite(limitedSiteDiscount) && limitedSiteDiscount >= 0)) {
        message.error(t('models.err_limited_site_non_negative', '限时折扣期间API折扣限价必须大于等于 0（0 为免费）'));
        return;
      }
      const effectiveLimitedFloor = limitedSiteDiscount ?? values.site_discount;
      const limitedError = validateLimitedDiscountForm(
        limitedOn,
        !!values.global_discount_enabled,
        isSeedance2,
        values.limited_discount_rate,
        filteredResDiscounts,
        !!values.limited_discount_has_end,
        values.limited_discount_end_at,
        !!values.site_discount_enabled,
        effectiveLimitedFloor,
        filteredResSiteDiscounts,
        values.global_discount,
      );
      if (limitedError) {
        message.error(limitedError);
        return;
      }
      // 倍率大于 1 即高于原价收费：新出现的项需二次确认（已保存过的同样配置不重复弹）
      {
        const prevSchedule = editingModel ? unpackDiscountSchedule(editingModel.discount_schedule) : null;
        const overNow = discountOverOneItems({
          siteOn: !!values.site_discount_enabled,
          voucherSiteOn: !!values.voucher_site_discount_enabled,
          globalOn: !!values.global_discount_enabled,
          site: values.site_discount,
          voucherSite: values.voucher_site_discount,
          global: values.global_discount,
          cacheReadSite: isChatCacheRead && values.cache_read_site_discount_enabled === 1 ? values.cache_read_site_discount : undefined,
          cacheReadVoucherSite: isChatCacheRead && values.cache_read_voucher_site_discount_enabled === 1 ? values.cache_read_voucher_site_discount : undefined,
          cacheReadGlobal: isChatCacheRead && values.cache_read_global_discount_enabled === 1 ? values.cache_read_global_discount : undefined,
          limitedOn,
          isSeedance2,
          limitedRate: values.limited_discount_rate,
          limitedSite: limitedSiteDiscount,
          resolutionDiscounts: filteredResDiscounts,
          resolutionSiteDiscounts: filteredResSiteDiscounts,
          scheduleOn: !limitedOn && !!values.global_discount_enabled && !!values.discount_schedule_enabled,
          slots: values.discount_slots,
        });
        const prevIsChatCacheRead = editingModel ? isChatCacheReadModel(editingModel.type_id, editingModel.billing_rule_id) : false;
        const overPrev = editingModel && prevSchedule
          ? discountOverOneItems({
            siteOn: editingModel.site_discount_enabled === 1,
            voucherSiteOn: editingModel.voucher_site_discount_enabled === 1,
            globalOn: editingModel.global_discount_enabled === 1,
            site: editingModel.site_discount,
            voucherSite: editingModel.voucher_site_discount,
            global: editingModel.global_discount,
            cacheReadSite: prevIsChatCacheRead && editingModel.cache_read_site_discount_enabled === 1 ? editingModel.cache_read_site_discount : undefined,
            cacheReadVoucherSite: prevIsChatCacheRead && editingModel.cache_read_voucher_site_discount_enabled === 1 ? editingModel.cache_read_voucher_site_discount : undefined,
            cacheReadGlobal: prevIsChatCacheRead && editingModel.cache_read_global_discount_enabled === 1 ? editingModel.cache_read_global_discount : undefined,
            limitedOn: editingModel.global_discount_enabled === 1 && prevSchedule.limited.enabled,
            isSeedance2,
            limitedRate: prevSchedule.limited.discount,
            limitedSite: prevSchedule.limited.site_discount,
            resolutionDiscounts: prevSchedule.limited.resolution_discounts,
            resolutionSiteDiscounts: prevSchedule.limited.resolution_site_discounts,
            scheduleOn: prevSchedule.enabled,
            slots: prevSchedule.slots,
          })
          : [];
        const newOver = overNow.filter((item) => !overPrev.includes(item));
        if (newOver.length > 0) {
          const confirmed = await new Promise<boolean>((resolve) => {
            Modal.confirm({
              title: t('models.confirm_over_one_title', '确认高于原价的倍率'),
              content: (
                <div>
                  <div style={{ marginBottom: 6 }}>{t('models.confirm_over_one_desc', '以下倍率大于 1，将按高于计费规则原价向用户收费，请确认不是误填（如 0.1 填成 10）：')}</div>
                  {newOver.map((item) => (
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
      }
      if (limitedOn) {
        const prev = editingModel ? unpackDiscountSchedule(editingModel.discount_schedule).limited : null;
        const riskItems = limitedDiscountRiskItems(isSeedance2, values.limited_discount_rate, filteredResDiscounts);
        // 已保存过的同样配置不再重复确认
        const prevItems = prev?.enabled
          ? limitedDiscountRiskItems(isSeedance2, prev.discount, prev.resolution_discounts)
          : [];
        const newItems = riskItems.filter((item) => !prevItems.includes(item));
        if (newItems.length > 0) {
          const confirmed = await new Promise<boolean>((resolve) => {
            Modal.confirm({
              title: t('models.confirm_limited_risk_title', '确认限时折扣倍率'),
              content: (
                <div>
                  <div style={{ marginBottom: 6 }}>{t('models.confirm_limited_risk_desc', '以下限时折扣设置为免费，生效期间所有调用将按免费结算：')}</div>
                  {newItems.map((item) => (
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
      }
      const scheduleOn = !limitedOn && !!values.global_discount_enabled && !!values.discount_schedule_enabled;
      const scheduleError = validateDiscountScheduleForm(
        scheduleOn,
        values.discount_slots,
        !!values.site_discount_enabled,
        true,
        values.site_discount,
        values.global_discount,
      );
      if (scheduleError) {
        message.error(scheduleError);
        return;
      }
      const editTz = values.discount_schedule_input_tz === 'admin_display' ? 'admin_display' : 'operation';
      const storedSlots = convertScheduleSlots(
        values.discount_slots,
        scheduleInputTzName(editTz, operationTz, adminTz),
        operationTz,
      );
      const storedError = validateDiscountScheduleForm(
        scheduleOn,
        storedSlots,
        !!values.site_discount_enabled,
        true,
        values.site_discount,
        values.global_discount,
      );
      if (storedError) {
        message.error(t('models.err_schedule_stored_invalid', { err: storedError, defaultValue: `时段折算到站点运营时区后无效：${storedError}` }));
        return;
      }
      // 按天规划结束时间与时段共用所选时区，落库统一折算为站点运营时区
      const rawScheduleEnd = values.discount_schedule_has_end ? values.discount_schedule_end_at : null;
      const scheduleEndInput = wallDateTimeString(rawScheduleEnd);
      if (scheduleOn && values.discount_schedule_has_end && (!scheduleEndInput || !dayjs(scheduleEndInput).isValid())) {
        message.error(t('models.err_schedule_end_invalid', '请选择有效的时段折扣结束时间，或切换为长期有效'));
        return;
      }
      const scheduleEndStored = scheduleEndInput
        ? convertWallDateTime(scheduleEndInput, scheduleInputTzName(editTz, operationTz, adminTz), operationTz)
        : '';
      // 限时折扣结束时间按所选时区填写，落库统一折算为站点运营时区
      const limitedTzMode = values.limited_discount_input_tz === 'admin_display' ? 'admin_display' : 'operation';
      const rawLimitedEnd = values.limited_discount_has_end ? values.limited_discount_end_at : null;
      const limitedEndInput = wallDateTimeString(rawLimitedEnd);
      const limitedEndStored = limitedEndInput
        ? convertWallDateTime(limitedEndInput, scheduleInputTzName(limitedTzMode, operationTz, adminTz), operationTz)
        : '';
      values.discount_schedule = packDiscountSchedule(
        scheduleOn,
        storedSlots,
        editTz,
        {
          enabled: limitedOn,
          isSeedance2,
          discount: values.limited_discount_rate,
          siteDiscount: values.site_discount_enabled ? limitedSiteDiscount : null,
          resolutionDiscounts: filteredResDiscounts,
          resolutionSiteDiscounts: values.site_discount_enabled ? filteredResSiteDiscounts : undefined,
          hasEnd: !!values.limited_discount_has_end,
          endAt: limitedEndStored,
          editTz: limitedTzMode,
        },
        values.site_discount,
        values.global_discount,
        scheduleEndStored,
      );
      delete values.limited_discount_enabled;
      delete values.limited_discount_rate;
      delete values.limited_site_discount;
      delete values.limited_resolution_discounts;
      delete values.limited_resolution_site_discounts;
      delete values.limited_discount_has_end;
      delete values.limited_discount_end_at;
      delete values.limited_discount_input_tz;
      delete values.discount_schedule_enabled;
      delete values.discount_schedule_input_tz;
      delete values.discount_schedule_has_end;
      delete values.discount_schedule_end_at;
      delete values.discount_slots;
      if (editingModel?.library_kind !== 'catalog') {
        const saveTypeName = allTypes.find((item) => item.id === values.type_id)?.name || '';
        const isChatModel = saveTypeName.includes('聊天');
        if (isChatModel && values.cache_hit_enabled) {
          if (values.cache_hit_mode === 'range' && values.cache_read_min_pct != null && values.cache_read_range_max_pct != null) {
            values.cache_hit_policy = JSON.stringify({
              read_min_pct: values.cache_read_min_pct,
              read_max_pct: values.cache_read_range_max_pct,
              refresh_min_calls: values.cache_refresh_min_calls ?? DEFAULT_CACHE_REFRESH_MIN_CALLS,
              refresh_max_calls: values.cache_refresh_max_calls ?? DEFAULT_CACHE_REFRESH_MAX_CALLS,
            });
          } else if (values.cache_hit_mode !== 'range' && values.cache_read_max_pct != null) {
            values.cache_hit_policy = JSON.stringify({ read_max_pct: values.cache_read_max_pct });
          } else {
            values.cache_hit_policy = '';
          }
        } else {
          values.cache_hit_policy = '';
        }
      }
      delete values.cache_hit_enabled;
      delete values.cache_hit_mode;
      delete values.cache_read_min_pct;
      delete values.cache_read_range_max_pct;
      delete values.cache_read_max_pct;
      delete values.cache_refresh_min_calls;
      delete values.cache_refresh_max_calls;
      values.site_discount_enabled = values.site_discount_enabled ? 1 : 0;
      values.voucher_site_discount_enabled = values.voucher_site_discount_enabled ? 1 : 0;
      values.global_discount_enabled = values.global_discount_enabled ? 1 : 0;
      values.feature_attributes = JSON.stringify(values.feature_attributes || []);
      values.sort_order = typeof values.sort_order === 'number' ? values.sort_order : (Number(values.sort_order) || 0);
      // 模型ID别名映射：开关关闭时清空值
      if (!aliasEnabled) {
        values.model_id_alias = '';
      }
      // 源自 TKEAPI 模型源的模型不提交 forward_rule_ids，防止覆盖受管直通规则
      if (isEditingTkeapiForwardLocked) {
        delete values.forward_rule_ids;
      }

      if (editingModel) {
        if (editingModel.library_kind === 'catalog') {
          await request.put(`/models/library/${editingModel.id}`, values);
        } else {
          await request.put(`/models/${editingModel.id}`, values);
        }
      } else {
        const created = await request.post('/models', values) as ModelModel;
        setRecentlyAddedId(created?.id ?? null);
        setCurrentPage(1);
      }
      message.success(t('common.success'));
      handleCloseEditor();
      fetchModels();
      fetchClassificationsStats();
      fetchAllClassifications();
    } catch (e) {
      console.error(e);
    } finally {
      setSaving(false);
    }
  };

  const handleUpdateRemark = async (id: number, remark: string) => {
    // 乐观更新：本地状态立刻变更，达到瞬时生效且页面绝无闪烁的绝佳体验
    setModels(prev => prev.map(m => m.id === id ? { ...m, remark } : m));
    try {
      await request.put(`/models/${id}`, { remark });
    } catch (e) {
      console.error(e);
      fetchModels();
    }
  };

  const handleUpdateSortOrder = async (id: number, sort_order: number) => {
    // 乐观更新：本地状态立刻变更，瞬时生效
    setModels(prev => prev.map(m => m.id === id ? { ...m, sort_order } : m));
    try {
      await request.put(`/models/${id}`, { sort_order });
    } catch (e) {
      console.error(e);
      fetchModels();
    }
  };

  // ===== 批量选择与编辑状态 Handler =====
  const [isBatchEditMode, setIsBatchEditMode] = useState<boolean>(false);
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchLoading, setBatchLoading] = useState<boolean>(false);
  const [batchDiscountOpen, setBatchDiscountOpen] = useState<boolean>(false);

  const getSelectedModels = (): ModelModel[] => {
    const keySet = new Set(selectedRowKeys.map(String));
    return models.filter(m => keySet.has(modelRowKey(m)) || keySet.has(String(m.id)));
  };

  const handleBatchUnlist = async () => {
    const targetModels = getSelectedModels();
    const unlistable = targetModels.filter(m => !isFromTkeapiSource(m));
    const skipped = targetModels.length - unlistable.length;
    if (unlistable.length === 0) {
      if (skipped > 0) {
        message.warning(t('models.batch_unlist_tkeapi_warning', '模型源模型不可下架到仓库，请直接删除'));
      }
      return;
    }
    setBatchLoading(true);
    try {
      await Promise.all(
        unlistable.map(m => request.post(`/models/${m.id}/unlist`))
      );
      message.success(
        skipped > 0
          ? t('models.batch_unlist_partial_success', {
              unlisted: unlistable.length,
              skipped,
              defaultValue: `已下架 ${unlistable.length} 个模型，跳过 ${skipped} 个模型源模型（请直接删除）`,
            })
          : t('models.unlist_ok', '已下架到模型仓库'),
      );
      setSelectedRowKeys([]);
      fetchModels();
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
      fetchModels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchPublish = async () => {
    const targetModels = getSelectedModels();
    if (targetModels.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(
        targetModels.map(m => {
          if (m.library_kind === 'unlisted') {
            return request.post(`/models/${m.id}/relist`);
          } else {
            return request.post(`/models/library/${m.id}/publish`);
          }
        })
      );
      setSelectedRowKeys([]);
      fetchModels();
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
      fetchModels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchChangeStatus = async (active: number) => {
    const targetModels = getSelectedModels();
    if (targetModels.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(
        targetModels.map(m => {
          const url = m.library_kind === 'catalog' ? `/models/library/${m.id}` : `/models/${m.id}`;
          return request.put(url, { is_active: active });
        })
      );
      message.success(
        active === 1
          ? t('models.batch_enable_success', { count: targetModels.length, defaultValue: `已成功启用 ${targetModels.length} 个模型` })
          : t('models.batch_disable_success', { count: targetModels.length, defaultValue: `已成功禁用 ${targetModels.length} 个模型` }),
      );
      const targetRowKeySet = new Set(targetModels.map(modelRowKey));
      setModels(prev => prev.map(m => targetRowKeySet.has(modelRowKey(m)) ? { ...m, is_active: active } : m));
      fetchClassificationsStats();
    } catch (e) {
      console.error(e);
      fetchModels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchChangeLogContent = async (enable: number) => {
    const targetModels = getSelectedModels();
    if (targetModels.length === 0) return;
    setBatchLoading(true);
    try {
      await Promise.all(
        targetModels.map(m => {
          const url = m.library_kind === 'catalog' ? `/models/library/${m.id}` : `/models/${m.id}`;
          return request.put(url, { enable_log_content: enable });
        })
      );
      message.success(
        enable === 1
          ? t('models.batch_log_enable_success', { count: targetModels.length, defaultValue: `已成功开启 ${targetModels.length} 个模型的日志记录` })
          : t('models.batch_log_disable_success', { count: targetModels.length, defaultValue: `已成功关闭 ${targetModels.length} 个模型的日志记录` }),
      );
      const targetRowKeySet = new Set(targetModels.map(modelRowKey));
      setModels(prev => prev.map(m => targetRowKeySet.has(modelRowKey(m)) ? { ...m, enable_log_content: enable } : m));
    } catch (e) {
      console.error(e);
      fetchModels();
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchApplyDiscounts = async (payload: Record<string, number>) => {
    const targetModels = getSelectedModels();
    if (targetModels.length === 0) return;
    setBatchLoading(true);
    try {
      const updatedByKey = new Map<string, ModelModel>();
      const failed: Array<{ name: string; reason: string }> = [];
      const fallbackErr = t('models.batch_discount_item_failed', '更新失败');

      // 分片并发提交，避免大批量勾选时瞬时打满连接池，并精准收集单个模型的校验拒绝原因
      for (let i = 0; i < targetModels.length; i += 8) {
        const chunk = targetModels.slice(i, i + 8);
        const results = await Promise.allSettled(
          chunk.map((m) => {
            const url = m.library_kind === 'catalog' ? `/models/library/${m.id}` : `/models/${m.id}`;
            const eligibleForCacheRead = isChatCacheReadModel(m.type_id, m.billing_rule_id);
            const itemPayload = eligibleForCacheRead
              ? payload
              : Object.fromEntries(
                Object.entries(payload).filter(([k]) => !k.startsWith('cache_read_'))
              );
            return request.put(url, itemPayload, SKIP_ERR as any) as unknown as Promise<ModelModel>;
          })
        );
        results.forEach((res, idx) => {
          const model = chunk[idx];
          if (res.status === 'fulfilled') {
            const saved = res.value;
            const eligibleForCacheRead = isChatCacheReadModel(model.type_id, model.billing_rule_id);
            updatedByKey.set(modelRowKey(model), {
              ...model,
              site_discount: saved?.site_discount ?? (payload.site_discount ?? model.site_discount),
              site_discount_enabled: saved?.site_discount_enabled ?? (payload.site_discount_enabled ?? model.site_discount_enabled),
              global_discount: saved?.global_discount ?? (payload.global_discount ?? model.global_discount),
              global_discount_enabled: saved?.global_discount_enabled ?? (payload.global_discount_enabled ?? model.global_discount_enabled),
              cache_read_site_discount: saved?.cache_read_site_discount ?? (eligibleForCacheRead && payload.cache_read_site_discount !== undefined ? payload.cache_read_site_discount : model.cache_read_site_discount),
              cache_read_site_discount_enabled: saved?.cache_read_site_discount_enabled ?? (eligibleForCacheRead && payload.cache_read_site_discount_enabled !== undefined ? payload.cache_read_site_discount_enabled : model.cache_read_site_discount_enabled),
              cache_read_global_discount: saved?.cache_read_global_discount ?? (eligibleForCacheRead && payload.cache_read_global_discount !== undefined ? payload.cache_read_global_discount : model.cache_read_global_discount),
              cache_read_global_discount_enabled: saved?.cache_read_global_discount_enabled ?? (eligibleForCacheRead && payload.cache_read_global_discount_enabled !== undefined ? payload.cache_read_global_discount_enabled : model.cache_read_global_discount_enabled),
            });
          } else {
            failed.push({
              name: model.name || model.model_id,
              reason: apiErrMsg(res.reason, fallbackErr),
            });
          }
        });
      }

      if (updatedByKey.size > 0) {
        setModels((prev) => prev.map((m) => updatedByKey.get(modelRowKey(m)) ?? m));
      }

      if (failed.length === 0) {
        message.success(
          t('models.batch_discount_success', {
            count: updatedByKey.size,
            defaultValue: `已成功更新 ${updatedByKey.size} 个模型的限价折扣`,
          })
        );
        setBatchDiscountOpen(false);
      } else {
        if (updatedByKey.size > 0) {
          setBatchDiscountOpen(false);
        }
        Modal.warning({
          title: updatedByKey.size > 0
            ? t('models.batch_discount_partial_title', {
                succeeded: updatedByKey.size,
                failed: failed.length,
                defaultValue: `已更新 ${updatedByKey.size} 个模型，${failed.length} 个未更新`,
              })
            : t('models.batch_discount_failed_title', {
                failed: failed.length,
                defaultValue: `${failed.length} 个模型更新失败`,
              }),
          content: (
            <div style={{ maxHeight: 240, overflowY: 'auto', marginTop: 8 }}>
              {failed.map((item, idx) => (
                <div key={`${item.name}-${idx}`} style={{ fontSize: 12.5, marginBottom: 4 }}>
                  <strong>{item.name}</strong>：{item.reason}
                </div>
              ))}
            </div>
          ),
          okText: t('common.confirm', '确定'),
          centered: true,
        });
      }
    } finally {
      setBatchLoading(false);
    }
  };

  const handleBatchDelete = async () => {
    const targetModels = getSelectedModels();
    const deletable = targetModels.filter(m => !isSystemPluginModel(m) && (isLibrary || !isFromLibrary(m)));
    const keptPlugin = targetModels.filter(m => isSystemPluginModel(m)).length;
    const kept = targetModels.length - deletable.length;
    if (deletable.length === 0) {
      if (kept > 0) {
        message.warning(
          keptPlugin === kept
            ? t('models.batch_delete_plugin_warning', '系统插件模型不能删除')
            : keptPlugin > 0
              ? t('models.batch_delete_protected_warning', '系统插件模型不能删除，来自模型仓库的模型请下架')
              : t('models.batch_delete_library_warning', '来自模型仓库的模型不能删除，请下架')
        );
      }
      return;
    }
    setBatchLoading(true);
    try {
      await Promise.all(
        deletable.map(m => {
          const url = m.library_kind === 'catalog' ? `/models/library/${m.id}` : `/models/${m.id}`;
          return request.delete(url);
        })
      );
      message.success(
        kept > 0
          ? keptPlugin === kept
            ? t('models.batch_delete_partial_plugin_success', { deleted: deletable.length, kept, defaultValue: `已删除 ${deletable.length} 个模型，${kept} 个系统插件模型不可删除已保留` })
            : t('models.batch_delete_partial_success', { deleted: deletable.length, kept, defaultValue: `已删除 ${deletable.length} 个模型，${kept} 个来自模型仓库的模型已保留，请下架` })
          : t('models.batch_delete_success', { count: deletable.length, defaultValue: `已成功删除 ${deletable.length} 个模型` })
      );
      const targetRowKeySet = new Set(deletable.map(modelRowKey));
      setModels(prev => prev.filter(m => !targetRowKeySet.has(modelRowKey(m))));
      setSelectedRowKeys([]);
      fetchClassificationsStats();
      fetchAllClassifications();
    } catch (e) {
      console.error(e);
      fetchModels();
    } finally {
      setBatchLoading(false);
    }
  };

  const getProviderName = (id?: number) => {
    const p = providersStats.find(p => p.id === id);
    return p ? (isEn && p.name_en ? p.name_en : p.name) : null;
  };

  const getApiProviderName = (id?: number) => {
    const p = apiProvidersStats.find(p => p.id === id);
    return p ? (isEn && p.name_en ? p.name_en : p.name) : null;
  };

  const getTypeName = (id?: number) => {
    const t = typesStats.find(t => t.id === id);
    return t ? (isEn && t.name_en ? t.name_en : t.name) : null;
  };

  const colWidths = isLibrary
    ? [100, 200, 240, 130, 250, 80, 128]
    : [100, 200, 240, 130, 250, 80, 188, 128];
  const currentWidthsRef = useRef([...colWidths]);
  const libraryLayoutRef = useRef(isLibrary);
  if (libraryLayoutRef.current !== isLibrary) {
    libraryLayoutRef.current = isLibrary;
    currentWidthsRef.current = [...colWidths];
  }

  const handleResize = useMemo(() => {
    let animationFrameId: number | null = null;
    return (index: number, newWidth: number) => {
      if (animationFrameId !== null) {
        cancelAnimationFrame(animationFrameId);
      }
      animationFrameId = requestAnimationFrame(() => {
        const minWidth = index === 0 ? 60 : index === 5 ? 60 : (!isLibrary && index === 6) ? 176 : 80;
        const validWidth = Math.max(minWidth, newWidth);
        
        currentWidthsRef.current[index] = validWidth;
        const total = currentWidthsRef.current.reduce((a, b) => a + b, 0);

        if (tableContainerRef.current) {
          tableContainerRef.current.style.setProperty(`--col-width-${index}`, `${validWidth}px`);
          tableContainerRef.current.style.setProperty('--table-scroll-x', `${total}px`);
        }
      });
    };
  }, []);

  const tableComponents = useMemo(() => ({
    header: {
      cell: ResizableHeaderCell,
    },
  }), []);

  // ===== PC端鼠标左键按下拖拽滚动表格功能 =====
  useEffect(() => {
    const container = tableContainerRef.current;
    if (!container) return;

    let isDown = false;
    let startX: number;
    let scrollLeft: number;

    const handleMouseDown = (e: MouseEvent) => {
      // 避开可操作性子项（按钮、表单、复制图标、下拉菜单、拉伸触碰区、备注编辑按钮等）
      const target = e.target as HTMLElement;
      if (
        target.closest('button') || 
        target.closest('a') || 
        target.closest('input') || 
        target.closest('textarea') ||
        target.closest('.ant-typography-copy') ||
        target.closest('.resizable-trigger') ||
        target.closest('.ant-select') ||
        target.closest('.ant-table-filter-trigger') ||
        target.closest('.ant-typography-edit') ||
        target.closest('.ant-typography-editable-single-line') ||
        target.closest('.model-remark-text') ||
        target.closest('.ant-switch') ||
        window.getSelection()?.toString()
      ) {
        return;
      }

      isDown = true;
      startX = e.pageX - container.offsetLeft;
      scrollLeft = container.scrollLeft;
    };

    const handleMouseLeave = () => {
      isDown = false;
    };

    const handleMouseUp = () => {
      isDown = false;
    };

    const handleMouseMove = (e: MouseEvent) => {
      if (!isDown) return;
      e.preventDefault();
      const x = e.pageX - container.offsetLeft;
      const walk = (x - startX) * 1.5; // 滚动速度倍率
      container.scrollLeft = scrollLeft - walk;
    };

    container.addEventListener('mousedown', handleMouseDown);
    container.addEventListener('mouseleave', handleMouseLeave);
    container.addEventListener('mouseup', handleMouseUp);
    container.addEventListener('mousemove', handleMouseMove);

    return () => {
      container.removeEventListener('mousedown', handleMouseDown);
      container.removeEventListener('mouseleave', handleMouseLeave);
      container.removeEventListener('mouseup', handleMouseUp);
      container.removeEventListener('mousemove', handleMouseMove);
    };
  }, [loading]);

  const columns = [
    {
      title: t('models.col_mid', '模型(MID)'),
      dataIndex: 'mid',
      key: 'mid',
      width: 100,
      render: (text: string, record: ModelModel) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0, maxWidth: '100%' }}>
          <div style={{ display: 'flex', alignItems: 'center', minWidth: 0, maxWidth: '100%' }}>
            <Text 
              className="monochrome-copy" 
              copyable={text ? { text: String(text) } : false} 
              style={{ 
                fontFamily: 'monospace', 
                fontSize: 12, 
                lineHeight: 1.2, 
                color: 'var(--text-secondary, #8c8c8c)',
                display: 'inline-flex',
                alignItems: 'center',
              }}
            >
              {text || '-'}
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', minWidth: 0, maxWidth: '100%' }}>
            <Text
              className="model-remark-text"
              type="secondary"
              style={{ 
                fontSize: 12, 
                width: '100%',
                color: record.remark ? undefined : 'var(--text-tertiary, #8c8c8c)',
                cursor: isLibrary ? 'default' : 'pointer',
              }}
              ellipsis={{ tooltip: record.remark || false }}
              editable={isLibrary ? undefined : {
                tooltip: false,
                text: record.remark || '',
                triggerType: ['icon', 'text'],
                onChange: (val) => handleUpdateRemark(record.id, val),
              }}
            >
              {record.remark || (isLibrary ? '-' : t('redemptions.add_remark', '添加备注'))}
            </Text>
          </div>
        </div>
      ),
    },
    {
      title: t('models.model_name'),
      dataIndex: 'name',
      key: 'name',
      width: 200,
      filterDropdown: ({ setSelectedKeys, confirm }: any) => (
        <div style={{ padding: 8 }}>
          <Radio.Group 
            onChange={(e) => {
              setRecentlyAddedId(null);
              setSortType(e.target.value);
              setSelectedKeys([e.target.value]);
              confirm();
            }} 
            value={sortType}
            style={{ display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <Radio value="order_desc">{t('models.sort_order_desc', '按排序权重 (从大到小)')}</Radio>
            <Radio value="name_asc">{t('models.sort_name_asc', '按名称 (A-Z)')}</Radio>
            <Radio value="name_desc">{t('models.sort_name_desc', '按名称 (Z-A)')}</Radio>
            <Radio value="time_desc">{t('models.sort_time_desc', '按添加时间 (最新)')}</Radio>
            <Radio value="time_asc">{t('models.sort_time_asc', '按添加时间 (最早)')}</Radio>
            {!isLibrary && (
              <>
                <Radio value="last_used_desc">{t('models.sort_last_used_desc', '按最后调用 (最近)')}</Radio>
                <Radio value="idle_desc">{t('models.sort_idle_desc', '按闲置时长 (最久)')}</Radio>
              </>
            )}
          </Radio.Group>
        </div>
      ),
      filterIcon: () => (
        <FilterOutlined style={{ color: sortType !== 'order_desc' ? '#1677ff' : undefined }} />
      ),
      render: (text: string, record: ModelModel) => {
        const providerName = record.provider_id ? getProviderName(record.provider_id) : null;
        const apiProviderName = record.api_provider_id ? getApiProviderName(record.api_provider_id) : null;
        const typeName = record.type_id ? getTypeName(record.type_id) : null;
        const parts = [providerName, apiProviderName, typeName].filter(Boolean);

        return (
          <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
            <ModelListLogo logo={record.logo} fallbackName={text || record.model_id} />
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0, flex: 1 }}>
              <span 
                title={text}
                onClick={() => handleEdit(record)}
                style={{ fontWeight: 600, color: 'var(--text-color, inherit)', fontSize: 13, lineHeight: 1.2, wordBreak: 'break-all', cursor: 'pointer' }}
              >
                {text}
              </span>
              {(record.plugin_source || (!isLibrary && record.library_mid) || (record.tkeapi_sources && record.tkeapi_sources.length > 0)) && (
                <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                  {renderPluginSourceTag(record)}
                  {!record.plugin_source && !isLibrary && record.library_mid && (
                    <Tag color="blue" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', width: 'fit-content' }}>
                      {t('models.from_library')}
                    </Tag>
                  )}
                  {renderTkeapiSourceTag(record)}
                  {renderTkeapiAutoRaiseTag(record)}
                </div>
              )}
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, fontSize: 11, lineHeight: 1.2, color: 'var(--text-secondary, #8c8c8c)', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {parts.map((part, idx) => (
                  <React.Fragment key={idx}>
                    {idx > 0 && <span style={{ opacity: 0.3 }}>•</span>}
                    <span>{part}</span>
                  </React.Fragment>
                ))}
              </div>
            </div>
          </div>
        );
      },
    },
    {
      title: t('models.model_id'),
      dataIndex: 'model_id',
      key: 'model_id',
      width: 240,
      render: (text: string, record: ModelModel) => {
        let rules: { name: string; eid?: string }[] = [];
        try {
          if (record.forward_rule_ids) {
            const ruleIds = JSON.parse(record.forward_rule_ids);
            if (Array.isArray(ruleIds)) {
              rules = ruleIds.map((id: number) => {
                const r = allForwardRules.find(rule => rule.id === id);
                return r ? { name: r.name, eid: r.eid } : null;
              }).filter(Boolean) as { name: string; eid?: string }[];
            }
          }
        } catch (e) { }

        return <ModelIdCell modelId={text} rules={rules} alias={record.model_id_alias} />;
      },
    },
    {
      title: t('models.billing_type'),
      key: 'billing_type',
      width: 130,
      filterDropdown: ({ setSelectedKeys, confirm }: any) => (
        <div style={{ padding: 8 }}>
          <Radio.Group 
            onChange={(e) => {
              setTableBillingTypeFilter(e.target.value);
              setSelectedKeys([e.target.value]);
              confirm();
            }} 
            value={tableBillingTypeFilter}
            style={{ display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <Radio value="all">{t('common.all', '全部')}</Radio>
            <Radio value="tokens">{t('models.filter_billing_tokens', '按量 (Tokens)')}</Radio>
            <Radio value="requests">{t('models.filter_billing_requests', '按次 (Requests)')}</Radio>
            <Radio value="duration">{t('models.filter_billing_duration', '按时 (Duration)')}</Radio>
          </Radio.Group>
        </div>
      ),
      filterIcon: () => (
        <FilterOutlined style={{ color: tableBillingTypeFilter !== 'all' ? '#1677ff' : undefined }} />
      ),
      render: (_: any, record: ModelModel) => {
        const br = allBillingRules.find(b => b.id === record.billing_rule_id);
        const type = br ? br.billing_type : 'tokens';
        return (
          <Space direction="vertical" size={0} style={{ width: '100%', overflow: 'hidden' }}>
            <span style={{ fontSize: '11px', lineHeight: 1.2, margin: 0, color: 'var(--text-secondary, #595959)' }}>{t(`models.type_${type}`)}</span>
            {br && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 0, width: '100%', overflow: 'hidden' }}>
                <a
                  href={billingRulesEditPath(adminPath, br.pid || br.id)}
                  target="_blank"
                  rel="noreferrer"
                  title={br.name}
                  style={{
                    fontSize: '11px',
                    lineHeight: 1.2,
                    color: 'var(--text-secondary, #8c8c8c)',
                    textDecoration: 'underline',
                    display: 'block',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    maxWidth: '100%'
                  }}
                >
                  {br.name}
                </a>
                {br.pid && <Text type="secondary" style={{ fontSize: '11px', lineHeight: 1.2 }}>PID: {br.pid}</Text>}
              </div>
            )}
          </Space>
        );
      },
    },
    {
      title: t('models.rates'),
      key: 'rates',
      width: 250,
      filterDropdown: ({ confirm }: any) => (
        <div style={{ padding: 10, minWidth: 170 }}>
          <div style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)', marginBottom: 6 }}>{t('models.tax_status_label', '含税状态')}</div>
          <Radio.Group
            onChange={(e) => {
              const val = e.target.value;
              setTableTaxModeFilter(val);
              if (val === 'none') {
                setTableTaxRateFilter(null);
              }
            }}
            value={tableTaxModeFilter}
            style={{ display: 'flex', flexDirection: 'column', gap: 6 }}
          >
            <Radio value="all">{t('common.all', '全部')}</Radio>
            <Radio value="included">{t('billing_rules.tax_included', '含税')}</Radio>
            <Radio value="excluded">{t('billing_rules.tax_excluded', '不含税')}</Radio>
            <Radio value="none">{t('billing_rules.tax_none', '未标注')}</Radio>
          </Radio.Group>
          <div style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)', margin: '10px 0 6px' }}>{t('billing_rules.tax_rate_label', 'TAX税率')}</div>
          <Select
            allowClear
            size="small"
            placeholder={t('billing_rules.all_tax_rates', '全部税率')}
            disabled={tableTaxModeFilter === 'none'}
            value={tableTaxRateFilter}
            onChange={(val) => setTableTaxRateFilter(val ?? null)}
            getPopupContainer={(trigger) => trigger.parentElement || document.body}
            style={{ width: '100%' }}
            options={availableTaxRates.map((r) => ({ value: r, label: `${r}%` }))}
          />
          <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 10 }}>
            <Button
              type="link"
              size="small"
              style={{ padding: 0 }}
              disabled={tableTaxModeFilter === 'all' && tableTaxRateFilter === null}
              onClick={() => {
                setTableTaxModeFilter('all');
                setTableTaxRateFilter(null);
                confirm();
              }}
            >
              {t('models.btn_reset', '重置')}
            </Button>
            <Button type="primary" size="small" onClick={() => confirm()}>
              {t('common.ok', '确定')}
            </Button>
          </div>
        </div>
      ),
      filterIcon: () => (
        <FilterOutlined style={{ color: (tableTaxModeFilter !== 'all' || tableTaxRateFilter !== null) ? '#1677ff' : undefined }} />
      ),
      render: (_: any, record: ModelModel) => {
        const br = allBillingRules.find((b: any) => b.id === record.billing_rule_id);
        if (!br) return <Text type="secondary" italic>{t('models.unmounted_billing_rule', '未挂载费用模板')}</Text>;
        const taxMeta = parseBillingTaxMeta(br.extended_config);

        return (
          <Space direction="vertical" size={0}>
            <RateDisplay rule={br} currencySymbol={currencySymbol} formatPrice={formatPrice} />
            {(record.pre_deduction ?? 0) > 0 && (
              <Text style={{ fontSize: '11px', lineHeight: 1.2, color: 'var(--text-secondary, #8c8c8c)' }}>
                {t('models.pre_deduction_prefix', '预扣:')} {formatPrice(record.pre_deduction)}{record.type_id && getTypeName(record.type_id)?.includes('视频') ? t('models.pre_deduction_per_sec_suffix', '/秒 (按秒预扣)') : ''}
              </Text>
            )}
            {(taxMeta || record.site_discount_enabled === 1 || record.voucher_site_discount_enabled === 1 || record.global_discount_enabled === 1 || discountScheduleOn(record.discount_schedule) || limitedDiscountOn(record.discount_schedule)) && (
              <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
                {taxMeta && (
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 2,
                      padding: '0 4px',
                      borderRadius: 3,
                      fontSize: 10,
                      background: taxMeta.included ? 'rgba(22, 119, 255, 0.08)' : 'rgba(250, 173, 20, 0.1)',
                      color: taxMeta.included ? '#1677ff' : '#d48806',
                      border: taxMeta.included ? '1px solid rgba(22, 119, 255, 0.25)' : '1px solid rgba(250, 173, 20, 0.28)',
                      lineHeight: '16px',
                    }}
                  >
                    {taxMeta.label}
                  </span>
                )}
                {record.site_discount_enabled === 1 && (
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, padding: '0 4px', borderRadius: 3, fontSize: 10, background: 'rgba(250, 84, 28, 0.08)', color: '#fa541c', border: '1px solid rgba(250, 84, 28, 0.2)', lineHeight: '16px' }}>
                    {t('models.badge_api_floor', { rate: formatRate(Number(record.site_discount || 1)), defaultValue: `API限价X${formatRate(Number(record.site_discount || 1))}` })}
                    {formatCacheReadBadgeSuffix(record, record.site_discount, record.cache_read_site_discount, record.cache_read_site_discount_enabled)}
                  </span>
                )}
                {record.voucher_site_discount_enabled === 1 && (
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, padding: '0 4px', borderRadius: 3, fontSize: 10, background: 'rgba(250, 140, 22, 0.08)', color: '#fa8c16', border: '1px solid rgba(250, 140, 22, 0.2)', lineHeight: '16px' }}>
                    {t('models.badge_voucher_floor', { rate: formatRate(Number(record.voucher_site_discount || 1)), defaultValue: `卡券限价X${formatRate(Number(record.voucher_site_discount || 1))}` })}
                    {formatCacheReadBadgeSuffix(record, record.voucher_site_discount, record.cache_read_voucher_site_discount, record.cache_read_voucher_site_discount_enabled)}
                  </span>
                )}
                {record.global_discount_enabled === 1 && (
                  <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, padding: '0 4px', borderRadius: 3, fontSize: 10, background: 'rgba(114, 46, 209, 0.08)', color: '#722ed1', border: '1px solid rgba(114, 46, 209, 0.2)', lineHeight: '16px' }}>
                    {t('models.badge_global_discount', { rate: formatRate(Number(record.global_discount || 1)), defaultValue: `全站折扣X${formatRate(Number(record.global_discount || 1))}` })}
                    {formatCacheReadBadgeSuffix(record, record.global_discount, record.cache_read_global_discount, record.cache_read_global_discount_enabled)}
                  </span>
                )}
                {record.global_discount_enabled === 1 && limitedDiscountOn(record.discount_schedule) && (() => {
                  const lim = readDiscountSchedule(record.discount_schedule).limited;
                  const resKeys = sortResolutionKeys(Object.keys(lim.resolution_discounts || {}));
                  const resSiteKeys = sortResolutionKeys(Object.keys(lim.resolution_site_discounts || {}));
                  const baseDesc = resKeys.length > 0
                    ? resKeys.map((k) => `${k}:${formatRate(Number(lim.resolution_discounts[k]))}`).join(' / ')
                    : (lim.discount != null ? `${formatRate(Number(lim.discount))} ${t('rate_display.times', '倍')}` : '');
                  const siteDesc = record.site_discount_enabled === 1
                    ? (resSiteKeys.length > 0
                      ? `${t('models.limited_site_addon', '限价')} ${resSiteKeys.map((k) => `${k}:${lim.resolution_site_discounts[k] === 0 ? t('rate_display.free', '免费') : formatRate(lim.resolution_site_discounts[k])}`).join(' / ')}`
                      : (lim.site_discount != null
                        ? `${t('models.limited_site_addon', '限价')} ${lim.site_discount === 0 ? t('rate_display.free', '免费') : formatRate(lim.site_discount)}`
                        : ''))
                    : '';
                  const desc = siteDesc ? `${baseDesc}${baseDesc ? ' · ' : ''}${siteDesc}` : baseDesc;
                  const isExpired = isLimitedDiscountExpired(record.discount_schedule, operationTz);
                  const endText = lim.end_at_raw
                    ? (isExpired
                      ? t('models.expired_at_text', { time: lim.end_at_raw, defaultValue: `已于 ${lim.end_at_raw} 到期` })
                      : t('models.valid_until_text', { time: lim.end_at_raw, defaultValue: `截止 ${lim.end_at_raw}` }))
                    : t('redemptions.permanent', '长期有效');
                  return (
                    <Tooltip title={isExpired
                      ? t('models.limited_expired_tooltip', { endText, defaultValue: `限时折扣已到期 (${endText})，当前已恢复全站折扣倍率` })
                      : t('models.limited_active_tooltip', { detail: `${desc ? `${desc} · ` : ''}${endText}`, defaultValue: `已启用限时折扣 (${desc ? `${desc} · ` : ''}${endText})` })}
                    >
                      <span style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 2,
                        padding: '0 4px',
                        borderRadius: 3,
                        fontSize: 10,
                        background: isExpired ? 'rgba(140, 140, 140, 0.08)' : 'rgba(235, 47, 150, 0.08)',
                        color: isExpired ? '#8c8c8c' : '#eb2f96',
                        border: isExpired ? '1px solid rgba(140, 140, 140, 0.25)' : '1px solid rgba(235, 47, 150, 0.25)',
                        lineHeight: '16px',
                        cursor: 'default',
                      }}>
                        {isExpired ? t('models.badge_limited_expired', '限时折扣已到期') : t('models.limited_discount_label', '限时折扣')}
                      </span>
                    </Tooltip>
                  );
                })()}
                {record.global_discount_enabled === 1 && discountScheduleOn(record.discount_schedule) && (() => {
                  const expired = isDiscountScheduleExpired(record.discount_schedule, operationTz);
                  const endRaw = readDiscountSchedule(record.discount_schedule).end_at_raw;
                  const endText = endRaw
                    ? (expired
                      ? t('models.expired_at_text', { time: endRaw, defaultValue: `已于 ${endRaw} 到期` })
                      : t('models.valid_until_text', { time: endRaw, defaultValue: `截止 ${endRaw}` }))
                    : t('redemptions.permanent', '长期有效');
                  return (
                    <Tooltip title={expired
                      ? t('models.schedule_expired_tooltip', { endText, defaultValue: `分时段折扣已到期 (${endText})，当前已恢复全站折扣倍率` })
                      : t('models.schedule_active_tooltip', { endText, defaultValue: `已启用模型分时段折扣规划 (${endText})` })}
                    >
                      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 2, padding: '0 4px', borderRadius: 3, fontSize: 10, background: expired ? 'rgba(140, 140, 140, 0.08)' : 'rgba(19, 194, 194, 0.08)', color: expired ? '#8c8c8c' : '#13c2c2', border: expired ? '1px solid rgba(140, 140, 140, 0.25)' : '1px solid rgba(19, 194, 194, 0.25)', lineHeight: '16px', cursor: 'default' }}>
                        {expired ? t('models.badge_schedule_expired', '分时段折扣已到期') : t('models.badge_schedule_active', '分时段折扣')}
                      </span>
                    </Tooltip>
                  );
                })()}
              </div>
            )}
          </Space>
        );
      }
    },
    {
      title: t('models.col_sort_order', '页面排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 80,
      align: 'center' as const,
      sorter: (a: ModelModel, b: ModelModel) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (val: number, record: ModelModel) => {
        const order = record.sort_order ?? 0;
        return (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
            <Text
              editable={isLibrary ? undefined : {
                tooltip: false,
                text: String(order),
                onChange: (newVal) => {
                  const num = parseInt(newVal.trim(), 10);
                  handleUpdateSortOrder(record.id, isNaN(num) ? 0 : num);
                },
              }}
              style={{
                fontFamily: 'monospace',
                fontSize: 12,
                fontWeight: 600,
                padding: '2px 8px',
                borderRadius: 6,
                background: order > 0 ? 'rgba(59, 130, 246, 0.08)' : 'rgba(128, 128, 128, 0.06)',
                color: order > 0 ? '#2563eb' : 'var(--text-secondary, #8c8c8c)',
                border: order > 0 ? '1px solid rgba(59, 130, 246, 0.2)' : '1px solid rgba(128, 128, 128, 0.15)',
                cursor: 'pointer',
                transition: 'all 0.2s',
              }}
            >
              {order}
            </Text>
          </div>
        );
      },
    },
    ...(isLibrary ? [] : [{
      title: t('models.col_status', '模型状态'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 188,
      filterDropdown: ({ confirm }: any) => {
        const hasStatusFilter =
          tableStatusFilter !== 'all' ||
          tableChannelFilter !== 'all' ||
          tableContextFilter !== 'all' ||
          tableIdleFilter !== 'all';
        const filterLabelStyle: React.CSSProperties = {
          fontSize: 12,
          lineHeight: '18px',
          color: 'var(--text-secondary, #8c8c8c)',
          marginBottom: 6,
        };
        const filterRadioStyle: React.CSSProperties = {
          marginInlineEnd: 0,
          fontSize: 13,
          lineHeight: '20px',
          whiteSpace: 'nowrap',
          display: 'inline-flex',
          alignItems: 'center',
        };
        const filterGrid3Style: React.CSSProperties = {
          display: 'grid',
          gridTemplateColumns: 'repeat(3, minmax(0, 1fr))',
          gap: '6px 8px',
          width: '100%',
        };
        const filterGrid2Style: React.CSSProperties = {
          display: 'grid',
          gridTemplateColumns: 'repeat(2, minmax(0, 1fr))',
          gap: '8px 12px',
          width: '100%',
        };
        return (
          <div style={{ padding: '12px 14px', width: 304, maxWidth: 'calc(100vw - 32px)' }}>
            <div style={filterLabelStyle}>
              {t('models.filter_active_status', '启用状态')}
            </div>
            <Radio.Group
              value={tableStatusFilter}
              onChange={(e) => setTableStatusFilter(e.target.value)}
              style={filterGrid3Style}
            >
              <Radio value="all" style={filterRadioStyle}>{t('common.all', '全部')}</Radio>
              <Radio value="active" style={filterRadioStyle}>{t('common.active', '激活')}</Radio>
              <Radio value="disabled" style={filterRadioStyle}>{t('models.status_disabled_short', '禁用')}</Radio>
            </Radio.Group>

            <div style={{ ...filterLabelStyle, marginTop: 12 }}>
              {t('models.filter_channel_status', '渠道状态')}
            </div>
            <Radio.Group
              value={tableChannelFilter}
              onChange={(e) => setTableChannelFilter(e.target.value)}
              style={filterGrid3Style}
            >
              <Radio value="all" style={filterRadioStyle}>{t('common.all', '全部')}</Radio>
              <Radio value="unavailable" style={filterRadioStyle}>{t('models.status_unavailable', '暂不可用')}</Radio>
              <Radio value="available" style={filterRadioStyle}>{t('models.status_available', '已绑渠道')}</Radio>
            </Radio.Group>

            <div style={{ ...filterLabelStyle, marginTop: 12 }}>
              {t('models.context_label', '上下文')}
            </div>
            <Radio.Group
              value={tableContextFilter}
              onChange={(e) => setTableContextFilter(e.target.value)}
              style={filterGrid3Style}
            >
              <Radio value="all" style={filterRadioStyle}>{t('common.all', '全部')}</Radio>
              <Radio value="enabled" style={filterRadioStyle}>{t('models.filter_context_enabled', '已开启')}</Radio>
              <Radio value="disabled" style={filterRadioStyle}>{t('models.filter_context_disabled', '未开启')}</Radio>
            </Radio.Group>

            <div style={{ ...filterLabelStyle, marginTop: 12 }}>
              {t('models.filter_idle_status', '调用闲置')}
            </div>
            <Radio.Group
              value={tableIdleFilter}
              onChange={(e) => setTableIdleFilter(e.target.value)}
              style={filterGrid2Style}
            >
              <Radio value="all" style={{ ...filterRadioStyle, gridColumn: '1 / -1' }}>{t('common.all', '全部')}</Radio>
              <Radio value="called_24h" style={filterRadioStyle}>{t('models.filter_called_24h', '调用≤24小时')}</Radio>
              <Radio value="called_3d" style={filterRadioStyle}>{t('models.filter_called_3d', '调用≤3天')}</Radio>
              <Radio value="called_7d" style={filterRadioStyle}>{t('models.filter_called_7d', '调用≤7天')}</Radio>
              <Radio value="idle_7d" style={filterRadioStyle}>{t('models.filter_idle_7d', '闲置≥7天')}</Radio>
              <Radio value="idle_30d" style={filterRadioStyle}>{t('models.filter_idle_30d', '闲置≥30天')}</Radio>
              <Radio value="never" style={filterRadioStyle}>{t('models.never_called', '从未调用')}</Radio>
            </Radio.Group>

            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                marginTop: 12,
                paddingTop: 10,
                borderTop: '1px solid var(--border-color, rgba(128, 128, 128, 0.16))',
              }}
            >
              <Button
                type="link"
                size="small"
                style={{ padding: 0 }}
                disabled={!hasStatusFilter}
                onClick={() => {
                  setTableStatusFilter('all');
                  setTableChannelFilter('all');
                  setTableContextFilter('all');
                  setTableIdleFilter('all');
                  confirm();
                }}
              >
                {t('models.btn_reset', '重置')}
              </Button>
              <Button type="primary" size="small" onClick={() => confirm()}>
                {t('common.ok', '确定')}
              </Button>
            </div>
          </div>
        );
      },
      filterIcon: () => (
        <FilterOutlined
          style={{
            color: (
              tableStatusFilter !== 'all' ||
              tableChannelFilter !== 'all' ||
              tableContextFilter !== 'all' ||
              tableIdleFilter !== 'all'
            )
              ? '#1677ff'
              : undefined,
          }}
        />
      ),
      render: (active: boolean, record: ModelModel) => (
        <Space vertical size={4} style={{ display: 'flex', alignItems: 'flex-start' }}>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, alignItems: 'center' }}>
            {renderActiveBadge(active)}
            {record.has_channel === false && renderUnavailableBadge()}
            {record.enable_log_content === 1 && renderContextBadge()}
            {(() => {
              const typeName = allTypes.find((item) => item.id === record.type_id)?.name || '';
              if (typeName && !typeName.includes('聊天')) return null;
              const policy = parseCacheHitPolicy(record.cache_hit_policy);
              if (!policy) return null;
              const badgeStyle: React.CSSProperties = {
                ...statusBadgeBaseStyle,
                background: 'rgba(114, 46, 209, 0.08)',
                color: '#722ed1',
                border: '1px solid rgba(114, 46, 209, 0.22)',
              };
              if (policy.mode === 'range') {
                return (
                  <Tooltip
                    title={t('models.cache_read_cap_range_tip', {
                      min: policy.minPct,
                      max: policy.maxPct,
                      rmin: policy.refreshMinCalls,
                      rmax: policy.refreshMaxCalls,
                      defaultValue: '动态随机上限 {{min}}%~{{max}}%，每 {{rmin}}~{{rmax}} 次调用重新随机一次',
                    })}
                  >
                    <span style={badgeStyle}>
                      {t('models.cache_read_cap_range_badge', {
                        min: policy.minPct,
                        max: policy.maxPct,
                        defaultValue: '读缓≤{{min}}~{{max}}%',
                      })}
                    </span>
                  </Tooltip>
                );
              }
              return (
                <span style={badgeStyle}>
                  {t('models.cache_read_cap_badge', { pct: policy.maxPct, defaultValue: '读缓≤{{pct}}%' })}
                </span>
              );
            })()}
          </div>
          {renderLastUsedBlock(record, true)}
        </Space>
      ),
    }]),
    {
      title: t('common.actions'),
      key: 'actions',
      width: 168,
      render: (_: unknown, record: ModelModel) => (
        <Space size={4}>
          {isLibrary ? (
            <>
              <Button icon={<EditOutlined />} onClick={() => handleEdit(record)} />
              <Tooltip title={t('models.copy_model')}>
                <Button icon={<CopyOutlined />} onClick={() => openCopyModal(record)} />
              </Tooltip>
              <Tooltip
                title={
                  activeMirror
                    ? `源站镜像中（${activeMirror.source_name}），请先关闭源站镜像后再手动上架`
                    : t('models.publish_model')
                }
              >
                <Button
                  icon={<CloudUploadOutlined />}
                  disabled={Boolean(activeMirror)}
                  loading={publishingId === modelRowKey(record)}
                  onClick={() => handlePublish(record)}
                />
              </Tooltip>
              {isSystemPluginModel(record) ? (
                <Tooltip title={t('models.plugin_model_no_delete', '系统插件模型不可删除')}>
                  <Button icon={<DeleteOutlined />} danger disabled />
                </Tooltip>
              ) : (
                <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record)}>
                  <Button icon={<DeleteOutlined />} danger />
                </Popconfirm>
              )}
            </>
          ) : (
            <>
              <Button icon={<EditOutlined />} onClick={() => handleEdit(record)} />
              <Tooltip title={t('models.copy_model')}>
                <Button icon={<CopyOutlined />} onClick={() => openCopyModal(record)} />
              </Tooltip>
              {!isFromTkeapiSource(record) && (
                <Tooltip title={t('models.unlist_model')}>
                  <Button
                    icon={<CloudDownloadOutlined />}
                    loading={publishingId === modelRowKey(record)}
                    onClick={() => handleUnlist(record)}
                  />
                </Tooltip>
              )}
              {!isFromLibrary(record) && !isSystemPluginModel(record) && (
                <Popconfirm
                  title={
                    isFromTkeapiSource(record)
                      ? t('models.delete_tkeapi_confirm', '确定删除该模型并解绑模型源？')
                      : t('common.confirm_delete')
                  }
                  onConfirm={() => handleDelete(record)}
                >
                  <Button icon={<DeleteOutlined />} danger />
                </Popconfirm>
              )}
            </>
          )}
        </Space>
      ),
    },
  ];

  const resizableColumns = useMemo(() => {
    return columns.map((col: any, idx) => {
      const minWidth = idx === 0 ? 60 : idx === 5 ? 60 : (!isLibrary && idx === 6) ? 176 : 80;
      const colClassName = `col-idx-${idx}`;
      const existingClassName = col.className || '';
      const combinedClassName = existingClassName ? `${existingClassName} ${colClassName}` : colClassName;

      const baseCol = {
        ...col,
        className: combinedClassName,
        width: `var(--col-width-${idx}, ${colWidths[idx]}px)` as any,
        onCell: () => ({
          className: combinedClassName,
        }),
      };

      if (col.key === 'actions') {
        return baseCol;
      }
      return {
        ...baseCol,
        onHeaderCell: (column: any) => ({
          width: colWidths[idx],
          minWidth,
          className: combinedClassName,
          onResize: (e: any, { size }: any) => handleResize(idx, size.width),
        }),
      };
    });
  }, [colWidths, columns, handleResize]);

  const sortedModels = useMemo(() => {
    let list = [...models];

    const keyword = searchKeyword.trim();
    if (keyword) {
      const isGmid = keyword.length === 6 && keyword.startsWith('5') && /^\d+$/.test(keyword);
      if (isGmid) {
        list = list.filter(m => getGmid(m.original_id || '') === keyword);
      } else {
        list = list.filter(m => modelMatchesKeyword(m, keyword));
      }
    }

    if (tableBillingTypeFilter !== 'all') {
      list = list.filter(m => {
        const br = allBillingRules.find(b => b.id === m.billing_rule_id);
        const type = br ? br.billing_type : 'tokens';
        return type === tableBillingTypeFilter;
      });
    }

    if (tableTaxModeFilter !== 'all' || tableTaxRateFilter !== null) {
      list = list.filter(m => {
        const br = allBillingRules.find(b => b.id === m.billing_rule_id);
        const taxMeta = br ? parseBillingTaxMeta(br.extended_config) : null;
        if (tableTaxModeFilter === 'none') {
          return taxMeta === null;
        }
        if (tableTaxModeFilter !== 'all' && taxMeta?.mode !== tableTaxModeFilter) return false;
        if (tableTaxRateFilter !== null && taxMeta?.rate !== tableTaxRateFilter) return false;
        return true;
      });
    }

    if (!isLibrary) {
      if (tableStatusFilter !== 'all') {
        const active = tableStatusFilter === 'active' ? 1 : 0;
        list = list.filter(m => m.is_active === active);
      }
      if (tableChannelFilter === 'unavailable') {
        list = list.filter(m => m.has_channel === false);
      } else if (tableChannelFilter === 'available') {
        list = list.filter(m => m.has_channel !== false);
      }
      if (tableContextFilter === 'enabled') {
        list = list.filter(m => m.enable_log_content === 1);
      } else if (tableContextFilter === 'disabled') {
        list = list.filter(m => m.enable_log_content !== 1);
      }
      if (tableIdleFilter === 'called_24h') {
        list = list.filter(m => {
          const info = getModelIdleInfo(m, modelsSnapshotNowMs);
          return info.hasCalled && info.idleDays < 1;
        });
      } else if (tableIdleFilter === 'called_3d') {
        list = list.filter(m => {
          const info = getModelIdleInfo(m, modelsSnapshotNowMs);
          return info.hasCalled && info.idleDays < 3;
        });
      } else if (tableIdleFilter === 'called_7d') {
        list = list.filter(m => {
          const info = getModelIdleInfo(m, modelsSnapshotNowMs);
          return info.hasCalled && info.idleDays < 7;
        });
      } else if (tableIdleFilter === 'never') {
        list = list.filter(m => !getModelIdleInfo(m, modelsSnapshotNowMs).hasCalled);
      } else if (tableIdleFilter === 'idle_7d') {
        list = list.filter(m => getModelIdleInfo(m, modelsSnapshotNowMs).idleDays >= 7);
      } else if (tableIdleFilter === 'idle_30d') {
        list = list.filter(m => getModelIdleInfo(m, modelsSnapshotNowMs).idleDays >= 30);
      }
    }

    if (tkeapiSourceFilter === 'tkeapi_model_source') {
      list = list.filter(m => Array.isArray(m.tkeapi_sources) && m.tkeapi_sources.length > 0);
    } else if (tkeapiSourceFilter === 'site') {
      list = list.filter(m => !Array.isArray(m.tkeapi_sources) || m.tkeapi_sources.length === 0);
    }

    list.sort((a, b) => {
      if (recentlyAddedId != null) {
        if (a.id === recentlyAddedId) return -1;
        if (b.id === recentlyAddedId) return 1;
      }
      if (sortType === 'order_desc') {
        const diff = (b.sort_order ?? 0) - (a.sort_order ?? 0);
        if (diff !== 0) return diff;
        return b.id - a.id;
      }
      if (sortType === 'name_desc') {
        return (b.name || '').localeCompare(a.name || '', 'zh', { sensitivity: 'base', numeric: true });
      }
      if (sortType === 'name_asc') {
        return (a.name || '').localeCompare(b.name || '', 'zh', { sensitivity: 'base', numeric: true });
      }
      if (sortType === 'time_asc') {
        return a.id - b.id;
      }
      if (sortType === 'time_desc') {
        return b.id - a.id;
      }
      if (!isLibrary && sortType === 'last_used_desc') {
        const ta = getModelIdleInfo(a, modelsSnapshotNowMs).lastUsedMs ?? -1;
        const tb = getModelIdleInfo(b, modelsSnapshotNowMs).lastUsedMs ?? -1;
        if (tb !== ta) return tb - ta;
      }
      if (!isLibrary && sortType === 'idle_desc') {
        const ta = getModelIdleInfo(a, modelsSnapshotNowMs).effectiveRefMs ?? Number.MAX_SAFE_INTEGER;
        const tb = getModelIdleInfo(b, modelsSnapshotNowMs).effectiveRefMs ?? Number.MAX_SAFE_INTEGER;
        if (ta !== tb) return ta - tb;
      }
      const diff = (b.sort_order ?? 0) - (a.sort_order ?? 0);
      if (diff !== 0) return diff;
      return b.id - a.id;
    });
    return list;
  }, [models, searchKeyword, sortType, tableBillingTypeFilter, tableStatusFilter, tableChannelFilter, tableContextFilter, tableIdleFilter, tkeapiSourceFilter, tableTaxModeFilter, tableTaxRateFilter, allBillingRules, recentlyAddedId, isLibrary, modelsSnapshotNowMs]);

  // ===== 获取所有真实模型组 =====
  const allModelGroups = useMemo(() => {
    const map = new Map<string, ModelModel[]>();
    const order: string[] = [];
    sortedModels.forEach(m => {
      if (m.original_id && m.original_id.trim() !== '') {
        const key = m.original_id;
        if (!map.has(key)) {
          order.push(key);
          map.set(key, []);
        }
        map.get(key)!.push(m);
      }
    });
    return order
      .map(key => ({
        key,
        model_id: key,
        children: map.get(key)!,
        count: map.get(key)!.length,
        type: 'group' as const,
      }))
      .filter(g => g.count > 1);
  }, [sortedModels]);

  // ===== 获取总条数（用于分页） =====
  const totalCount = useMemo(() => {
    return showGroupsOnly ? allModelGroups.length : sortedModels.length;
  }, [showGroupsOnly, allModelGroups.length, sortedModels.length]);

  // ===== 扁平模型分页切片 =====
  const pagedModels = useMemo(() => {
    if (showGroupsOnly) return [];
    const startIndex = (currentPage - 1) * pageSize;
    return sortedModels.slice(startIndex, startIndex + pageSize);
  }, [sortedModels, currentPage, pageSize, showGroupsOnly]);

  // ===== 按 original_id / model_id 分组逻辑 =====
  const displayGroups = useMemo(() => {
    if (showGroupsOnly) {
      const startIndex = (currentPage - 1) * pageSize;
      return allModelGroups.slice(startIndex, startIndex + pageSize);
    }

    const map = new Map<string, ModelModel[]>();
    const order: string[] = [];
    pagedModels.forEach(m => {
      const key = m.original_id || m.model_id || `__no_id_${m.id}`;
      if (!map.has(key)) {
        order.push(key);
        map.set(key, []);
      }
      map.get(key)!.push(m);
    });
    const groupedData = order.map(key => ({
      key,
      model_id: key.startsWith('__no_id_') ? '' : key,
      children: map.get(key)!,
      count: map.get(key)!.length,
    }));

    const result: any[] = [];
    let currentSingles: any[] = [];
    groupedData.forEach(g => {
      if (g.count === 1) {
        currentSingles.push(g.children[0]);
      } else {
        if (currentSingles.length > 0) {
          result.push({ type: 'singles', children: currentSingles });
          currentSingles = [];
        }
        result.push({ type: 'group', ...g });
      }
    });
    if (currentSingles.length > 0) {
      result.push({ type: 'singles', children: currentSingles });
    }
    return result;
  }, [pagedModels, showGroupsOnly, allModelGroups, currentPage, pageSize]);

  // ===== 当前页模型 ID 集合（全选时仅全选当前页） =====
  const currentPageModelIds = useMemo(() => {
    if (showGroupsOnly) {
      const startIndex = (currentPage - 1) * pageSize;
      const pagedGroups = allModelGroups.slice(startIndex, startIndex + pageSize);
      return pagedGroups.flatMap(g => g.children.map(m => modelRowKey(m)));
    }
    return pagedModels.map(m => modelRowKey(m));
  }, [showGroupsOnly, currentPage, pageSize, allModelGroups, pagedModels]);

  useEffect(() => {
    setCurrentPage(1);
  }, [tableBillingTypeFilter, tableStatusFilter, tableChannelFilter, tableContextFilter, tableTaxModeFilter, tableTaxRateFilter, showGroupsOnly]);

  // 防御性校准：当数据被删除或过滤导致总页数变小，且 currentPage 大于最大页数时，自动校准页码
  useEffect(() => {
    const maxPage = Math.ceil(totalCount / pageSize);
    if (maxPage > 0 && currentPage > maxPage) {
      setCurrentPage(maxPage);
    }
  }, [totalCount, pageSize, currentPage]);

  return (
    <Card variant="borderless" style={{ width: '100%', minWidth: 0 }} styles={{ body: { padding: screens.xs ? 10 : '12px 14px' } }}>
      <style>{`
        .monochrome-copy .ant-typography-copy {
          color: var(--text-secondary, #8c8c8c) !important;
          transition: color 0.3s;
        }
        .monochrome-copy .ant-typography-copy:hover {
          color: ${isLight ? '#262626' : '#d9d9d9'} !important;
        }
        .header-only-table .ant-table-tbody {
          display: none !important;
        }
        .header-only-table .ant-table-placeholder {
          display: none !important;
        }
        
        /* 让 table 总是充满 100% 宽度，但通过 min-width 强制阻挡在各列最小拉伸宽度之和 */
        .compact-table .ant-table table {
          width: 100% !important;
          min-width: var(--table-scroll-x, 1170px) !important;
          table-layout: fixed !important;
        }
        
        /* 强制每一列的宽度使用对应的 CSS 变量，确保即使内容较长也会被剪切/折行，而非撑开 */
        .compact-table .col-idx-0 {
          width: var(--col-width-0, 100px) !important;
          min-width: var(--col-width-0, 100px) !important;
          max-width: var(--col-width-0, 100px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-1 {
          width: var(--col-width-1, 200px) !important;
          min-width: var(--col-width-1, 200px) !important;
          max-width: var(--col-width-1, 200px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-2 {
          width: var(--col-width-2, 240px) !important;
          min-width: var(--col-width-2, 240px) !important;
          max-width: var(--col-width-2, 240px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-3 {
          width: var(--col-width-3, 130px) !important;
          min-width: var(--col-width-3, 130px) !important;
          max-width: var(--col-width-3, 130px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-4 {
          width: var(--col-width-4, 250px) !important;
          min-width: var(--col-width-4, 250px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-5 {
          width: var(--col-width-5, 80px) !important;
          min-width: var(--col-width-5, 80px) !important;
          max-width: var(--col-width-5, 80px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-6 {
          width: var(--col-width-6, 96px) !important;
          min-width: var(--col-width-6, 96px) !important;
          max-width: var(--col-width-6, 96px) !important;
          overflow: hidden !important;
        }
        .compact-table .col-idx-7 {
          width: var(--col-width-7, 128px) !important;
          min-width: var(--col-width-7, 128px) !important;
          max-width: var(--col-width-7, 128px) !important;
          overflow: hidden !important;
        }
        

        
        /* 拖拽指示条 hover 高亮效果：只显示单条右侧蓝色竖线，解决双竖线显示冗余问题 */
        .resizable-trigger {
          transition: background-color 0.2s;
        }
        /* 针对 PC 端滚动容器，强制美化并永久显现水平滚动条 */
        .table-scroll-container::-webkit-scrollbar {
          height: 8px !important;
          background-color: transparent;
        }
        .table-scroll-container::-webkit-scrollbar-thumb {
          background-color: ${isLight ? 'rgba(0,0,0,0.18)' : 'rgba(255,255,255,0.18)'} !important;
          border-radius: 4px !important;
        }
        .table-scroll-container::-webkit-scrollbar-thumb:hover {
          background-color: ${isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)'} !important;
        }
        .table-scroll-container::-webkit-scrollbar-track {
          background-color: transparent;
        }
      `}</style>
      {!isEditorOpen ? (
        <>
        {(() => {
          const renderSourceSegmented = (block = false) => (
            <Segmented
              block={block}
              value={sourceFilter}
              onChange={(val) => {
                const next = val as ModelSourceFilter;
                setSourceFilter(next);
                setModels([]);
                setIsBatchEditMode(false);
                setSelectedRowKeys([]);
                setTableStatusFilter('all');
                setTableChannelFilter('all');
                setTableContextFilter('all');
                setTkeapiSourceFilter('all');
                setSearchParams(next === 'library' ? { source: 'library' } : {}, { replace: true });
              }}
              options={[
                {
                  label: (
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      {t('models.source_custom')}
                      {sourceCounts && (
                        <span style={{ opacity: 0.65, fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>{sourceCounts.custom}</span>
                      )}
                    </span>
                  ),
                  value: 'custom',
                },
                {
                  label: (
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      {t('models.source_system')}
                      {sourceCounts && (
                        <span style={{ opacity: 0.65, fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>{sourceCounts.library}</span>
                      )}
                    </span>
                  ),
                  value: 'library',
                },
              ]}
            />
          );

          if (screens.xs) {
            return (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10, marginBottom: 12 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                  <Title level={4} style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>{t('models.title')}</Title>
                  {!isLibrary && (
                    <Tooltip
                      title={
                        activeMirror
                          ? `源站镜像中（${activeMirror.source_name}），暂不可手动新增模型`
                          : undefined
                      }
                    >
                      <Button type="primary" icon={<PlusOutlined />} disabled={Boolean(activeMirror)} onClick={handleAdd}>
                        {t('models.add_model')}
                      </Button>
                    </Tooltip>
                  )}
                </div>
                {renderSourceSegmented(true)}
                <Input
                  prefix={<SearchOutlined />}
                  placeholder={t('models.search_detail_placeholder', '搜索模型名 / Model ID / MID / 备注')}
                  allowClear
                  value={searchKeyword}
                  onChange={e => setSearchKeyword(e.target.value)}
                  style={{ width: '100%' }}
                />
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, width: '100%', flexWrap: 'wrap' }}>
                  {auxiliaryCurrencies.length > 0 && (
                    <Select
                      value={selectedCurrencyCode}
                      onChange={setSelectedCurrencyCode}
                      style={{ flex: 1, minWidth: 112 }}
                      options={[
                        { value: '', label: t('models.default_currency_option', { symbol: currencySymbol, defaultValue: `默认货币 (${currencySymbol})` }) },
                        ...auxiliaryCurrencies.map(c => ({ value: c.code, label: `${c.code} (${c.symbol})` }))
                      ]}
                    />
                  )}
                  <Button
                    icon={showGroupsOnly ? <UnorderedListOutlined /> : <FolderOutlined />}
                    onClick={() => setShowGroupsOnly(!showGroupsOnly)}
                    style={{ flex: 1, minWidth: 104, paddingInline: 10 }}
                  >
                    {showGroupsOnly ? t('models.show_all_models', '显示全部模型') : t('models.show_model_groups', '显示模型组')}
                  </Button>
                  <Button
                    icon={<CheckSquareOutlined />}
                    type={isBatchEditMode ? 'primary' : 'default'}
                    danger={isBatchEditMode}
                    onClick={() => {
                      setIsBatchEditMode(!isBatchEditMode);
                      if (isBatchEditMode) setSelectedRowKeys([]);
                    }}
                    style={{ flex: 1, minWidth: 96, paddingInline: 10 }}
                  >
                    {isBatchEditMode ? t('models.exit_selection', '退出选择') : t('models.select_edit', '选择编辑')}
                  </Button>
                </div>
              </div>
            );
          }

          return (
            <div style={{ display: 'flex', flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', marginBottom: 8, gap: '6px 10px' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                <Title level={4} style={{ margin: 0, fontSize: 18, fontWeight: 600, whiteSpace: 'nowrap' }}>{t('models.title')}</Title>
                <Space size={4} wrap align="center">
                  <Text type="secondary" style={{ fontSize: 12, whiteSpace: 'nowrap' }}>{t('models.source_category')}</Text>
                  {renderSourceSegmented(false)}
                </Space>
              </div>
              <Space wrap size={4}>
                <Input
                  prefix={<SearchOutlined />}
                  placeholder={t('models.search_detail_placeholder', '搜索模型名 / Model ID / MID / 备注')}
                  allowClear
                  value={searchKeyword}
                  onChange={e => setSearchKeyword(e.target.value)}
                  style={{ width: 210 }}
                />
                {auxiliaryCurrencies.length > 0 && (
                  <Select
                    value={selectedCurrencyCode}
                    onChange={setSelectedCurrencyCode}
                    style={{ width: 126 }}
                    options={[
                      { value: '', label: t('models.default_currency_option', { symbol: currencySymbol, defaultValue: `默认货币 (${currencySymbol})` }) },
                      ...auxiliaryCurrencies.map(c => ({ value: c.code, label: `${c.code} (${c.symbol})` }))
                    ]}
                  />
                )}
                <Button
                  icon={showGroupsOnly ? <UnorderedListOutlined /> : <FolderOutlined />}
                  onClick={() => setShowGroupsOnly(!showGroupsOnly)}
                >
                  {showGroupsOnly ? t('models.show_all_models', '显示全部模型') : t('models.show_model_groups', '显示模型组')}
                </Button>
                <Button
                  icon={<CheckSquareOutlined />}
                  type={isBatchEditMode ? 'primary' : 'default'}
                  danger={isBatchEditMode}
                  onClick={() => {
                    setIsBatchEditMode(!isBatchEditMode);
                    if (isBatchEditMode) setSelectedRowKeys([]);
                  }}
                >
                  {isBatchEditMode ? t('models.exit_selection', '退出选择') : t('models.select_edit', '选择编辑')}
                </Button>
                {!isLibrary && (
                  <Tooltip
                    title={
                      activeMirror
                        ? `源站镜像中（${activeMirror.source_name}），暂不可手动新增模型`
                        : undefined
                    }
                  >
                    <Button type="primary" icon={<PlusOutlined />} disabled={Boolean(activeMirror)} onClick={handleAdd}>{t('models.add_model')}</Button>
                  </Tooltip>
                )}
              </Space>
            </div>
          );
        })()}
        {activeMirror && (
          <Alert
            type="info"
            showIcon
            icon={<SyncOutlined />}
            style={{ marginBottom: 8 }}
            title={`当前站点已开启「源站镜像」（来源：${activeMirror.source_name}）`}
            description={
              <Space wrap size={8} align="center">
                <span>模型上架与下架状态由源站全自动同步，暂不支持手动新增模型或从模型仓库上架。</span>
                <Button
                  size="small"
                  type="link"
                  style={{ padding: 0, height: 'auto' }}
                  onClick={() => navigate(tkeapiModelSourcePluginPath(adminPath))}
                >
                  前往「TKEAPI模型源运营」管理
                </Button>
              </Space>
            }
          />
        )}
        {isLibrary && (
          <Text type="secondary" style={{ display: 'block', marginBottom: 6, fontSize: 12 }}>
            {t('models.library_hint')}
          </Text>
        )}

      <ClassificationFilter
        providers={providersStats}
        apiProviders={apiProvidersStats}
        types={typesStats}
        selectedProvider={selectedProvider}
        selectedApiProvider={selectedApiProvider}
        selectedType={selectedType}
        onProviderChange={setSelectedProvider}
        onApiProviderChange={setSelectedApiProvider}
        onTypeChange={setSelectedType}
        onManageProviders={() => setIsProviderManagerVisible(true)}
        onManageApiProviders={() => setIsApiProviderManagerVisible(true)}
        onManageTypes={() => setIsTypeManagerVisible(true)}
        extraBottomRow={
          tkeapiModelCount > 0 ? (
            <div style={{ display: 'flex', flexDirection: 'row', alignItems: screens.xs ? 'center' : 'flex-start', gap: screens.xs ? 5 : 0, marginTop: 0, padding: 0 }}>
              <Text type="secondary" style={{ width: screens.xs ? (isEn ? 76 : 64) : 64, flexShrink: 0, fontSize: '12px', fontWeight: 500, lineHeight: screens.xs ? '20px' : '22px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
                {t('models.model_source_label', '模型来源')}
              </Text>
              <div
                className={screens.xs ? 'cf-mobile-scroll' : undefined}
                style={{
                  display: 'flex',
                  flexWrap: screens.xs ? 'nowrap' : 'wrap',
                  gap: screens.xs ? 4 : '4px 4px',
                  flex: 1,
                  minWidth: 0,
                  alignItems: 'center',
                  ...(screens.xs ? { overflowX: 'auto', WebkitOverflowScrolling: 'touch', scrollbarWidth: 'none', paddingRight: 4 } : {}),
                }}
              >
                {([
                  { key: 'all' as const, label: t('common.all', '全部'), count: models.length },
                  { key: 'site' as const, label: t('models.source_site_self', '站点自建'), count: models.length - tkeapiModelCount },
                  { key: 'tkeapi_model_source' as const, label: t('models.tkeapi_source_tag', 'TKEAPI模型源'), count: tkeapiModelCount, isPlugin: true },
                ]).map(item => {
                  const selected = tkeapiSourceFilter === item.key;
                  const isPluginPill = 'isPlugin' in item && item.isPlugin;
                  return (
                    <div
                      key={item.key}
                      onClick={() => setTkeapiSourceFilter(item.key)}
                      style={{
                        padding: screens.xs ? '2px 8px' : '1px 7px',
                        borderRadius: 8,
                        fontSize: screens.xs ? '13px' : '12px',
                        lineHeight: '18px',
                        fontWeight: selected ? 500 : 400,
                        backgroundColor: selected
                          ? (isPluginPill ? '#0891b2' : (isLight ? '#18181b' : '#f4f4f5'))
                          : (isPluginPill ? (isLight ? '#ecfeff' : 'rgba(6, 182, 212, 0.14)') : (isLight ? '#ffffff' : '#141414')),
                        color: selected
                          ? (isPluginPill ? '#ffffff' : (isLight ? '#ffffff' : '#09090b'))
                          : (isPluginPill ? (isLight ? '#0e7490' : '#67e8f9') : (isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)')),
                        border: selected
                          ? (isPluginPill ? '1px solid #0891b2' : (isLight ? '1px solid #18181b' : '1px solid #f4f4f5'))
                          : (isPluginPill ? (isLight ? '1px solid #a5f3fc' : '1px solid rgba(103, 232, 249, 0.35)') : (isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)')),
                        cursor: 'pointer',
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 3,
                        flexShrink: 0,
                        whiteSpace: 'nowrap',
                        transition: 'all 0.15s ease',
                        userSelect: 'none',
                      }}
                    >
                      {isPluginPill && <ApiOutlined style={{ fontSize: 11 }} />}
                      <span style={{ display: 'inline-flex', alignItems: 'center' }}>
                        {item.label}
                        <span style={{ opacity: selected ? 0.75 : 0.6, marginLeft: 2, fontSize: '11px', fontVariantNumeric: 'tabular-nums' }}>{item.count}</span>
                      </span>
                    </div>
                  );
                })}
              </div>
            </div>
          ) : undefined
        }
      />

      <BatchToolbarCollapse open={isBatchEditMode}>
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          flexWrap: 'wrap',
          gap: 8,
          padding: '8px 14px',
          borderRadius: 8,
          backgroundColor: isLight ? '#e6f4ff' : '#111b26',
          border: isLight ? '1px solid #91caff' : '1px solid #154173',
        }}>
          <Space wrap size={10} align="center" styles={{ item: { display: 'inline-flex', alignItems: 'center' } }}>
            <Button
              size="small"
              onClick={() => {
                setSelectedRowKeys(prev => Array.from(new Set([...prev, ...currentPageModelIds])));
              }}
            >
              {t('common.select_all', '全选')}
            </Button>
            <Button
              size="small"
              disabled={selectedRowKeys.length === 0}
              onClick={() => setSelectedRowKeys([])}
            >
              {t('models.deselect_all', '取消选择')}
            </Button>
            <Text
              strong
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 4,
                height: 24,
                lineHeight: 1,
                fontSize: 13,
                color: isLight ? '#0958d9' : '#1677ff',
                marginLeft: 4,
              }}
            >
              <span>{t('models.selected_count_prefix', '已选择')}</span>
              <span style={{ fontSize: 15, fontWeight: 700, lineHeight: 1 }}>{selectedRowKeys.length}</span>
              <span>{t('models.selected_count_unit', '项')}</span>
            </Text>
            <BatchExitButton
              title={t('models.exit_selection', '退出选择')}
              onClick={() => {
                setIsBatchEditMode(false);
                setSelectedRowKeys([]);
              }}
            />
          </Space>

          <Space wrap size={8}>
            <Button
              size="small"
              type="primary"
              icon={<CheckCircleOutlined />}
              disabled={selectedRowKeys.length === 0}
              loading={batchLoading}
              onClick={() => handleBatchChangeStatus(1)}
            >
              {t('models.batch_activate', '模型激活')}
            </Button>
            <Button
              size="small"
              icon={<StopOutlined />}
              disabled={selectedRowKeys.length === 0}
              loading={batchLoading}
              onClick={() => handleBatchChangeStatus(0)}
            >
              {t('models.batch_disable', '模型禁用')}
            </Button>
            <Button
              size="small"
              icon={<FileTextOutlined />}
              disabled={selectedRowKeys.length === 0}
              loading={batchLoading}
              onClick={() => handleBatchChangeLogContent(1)}
            >
              {t('models.batch_context_on', '上下文开启')}
            </Button>
            <Button
              size="small"
              icon={<FileOutlined />}
              disabled={selectedRowKeys.length === 0}
              loading={batchLoading}
              onClick={() => handleBatchChangeLogContent(0)}
            >
              {t('models.batch_context_off', '上下文关闭')}
            </Button>
            <Button
              size="small"
              icon={<PercentageOutlined />}
              disabled={selectedRowKeys.length === 0}
              loading={batchLoading}
              onClick={() => setBatchDiscountOpen(true)}
            >
              {t('models.batch_discount', '限价折扣')}
            </Button>
            {isLibrary ? (
              <Button
                size="small"
                type="primary"
                icon={<CloudUploadOutlined />}
                disabled={selectedRowKeys.length === 0}
                loading={batchLoading}
                onClick={handleBatchPublish}
              >
                {t('models.batch_publish', '上架模型')}
              </Button>
            ) : (
              <Button
                size="small"
                icon={<CloudDownloadOutlined />}
                disabled={selectedRowKeys.length === 0}
                loading={batchLoading}
                onClick={handleBatchUnlist}
              >
                {t('models.batch_unlist', '下架模型')}
              </Button>
            )}
            <Popconfirm
              title={t('models.batch_delete_confirm_title', '确定要批量删除选中的模型吗？')}
              description={t('models.batch_delete_confirm_desc', { count: selectedRowKeys.length, defaultValue: `将一次性删除选中的 ${selectedRowKeys.length} 个模型，此操作不可撤销。` })}
              onConfirm={handleBatchDelete}
              okText={t('models.btn_confirm_delete', '确认删除')}
              cancelText={t('common.cancel', '取消')}
              okButtonProps={{ danger: true, loading: batchLoading }}
              disabled={selectedRowKeys.length === 0}
            >
              <Button
                size="small"
                danger
                type="primary"
                icon={<DeleteOutlined />}
                disabled={selectedRowKeys.length === 0}
                loading={batchLoading}
              >
                {t('models.batch_delete', '批量删除')}
              </Button>
            </Popconfirm>
          </Space>
        </div>
      </BatchToolbarCollapse>

      {screens.xs ? (
        <MobileCardList
          dataSource={pagedModels}
          loading={loading}
          rowKey={modelRowKey}
          pagination={listPagination({
            current: currentPage,
            pageSize,
            total: totalCount,
            onChange,
          })}
          renderCard={(record: any) => {
            const br = allBillingRules.find((b: any) => b.id === record.billing_rule_id);
            const billingTypeVal = br ? br.billing_type : 'tokens';
            const colors: Record<string, string> = { tokens: 'cyan', requests: 'orange', duration: 'purple' };
            return (
              <MobileCard
                title={
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    {isBatchEditMode && (
                      <Checkbox
                        checked={selectedRowKeys.includes(modelRowKey(record))}
                        onChange={(e) => {
                          const key = modelRowKey(record);
                          if (e.target.checked) {
                            setSelectedRowKeys(prev => [...prev, key]);
                          } else {
                            setSelectedRowKeys(prev => prev.filter(k => k !== key));
                          }
                        }}
                      />
                    )}
                    {record.logo && (
                      <SmartSvgIcon src={`/assets/icons/lobe/${record.logo}.svg`} alt="" style={{ width: 24, height: 24, objectFit: 'contain', borderRadius: 4 }} onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                    )}
                    <div>
                      <Text strong>{record.name}</Text>
                      <div style={{ marginTop: 4 }}>
                        {record.provider_id && <Tag color="default" style={{ fontSize: 10 }}>{getProviderName(record.provider_id)}</Tag>}
                        {record.type_id && <Tag color="blue" style={{ fontSize: 10 }}>{getTypeName(record.type_id)}</Tag>}
                      </div>
                    </div>
                  </div>
                }
                extra={
                  <Space size={4} wrap>
                    {renderPluginSourceTag(record)}
                    {!record.plugin_source && !isLibrary && record.library_mid && <Tag color="blue">{t('models.from_library')}</Tag>}
                    {renderTkeapiSourceTag(record)}
                    {renderTkeapiAutoRaiseTag(record)}
                    {!isLibrary && (
                      <>
                        {renderActiveBadge(record.is_active)}
                        {record.has_channel === false && renderUnavailableBadge()}
                        {record.enable_log_content === 1 && renderContextBadge()}
                      </>
                    )}
                  </Space>
                }
              >
                {!isLibrary && (
                  <CardRow label={t('models.last_used_label', '最后调用')}>
                    {renderLastUsedBlock(record, false)}
                  </CardRow>
                )}
                <CardRow label={t('models.col_mid', '模型(MID)')}>
                  <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 4, maxWidth: '100%', minWidth: 0 }}>
                    <Tag color="purple" style={{ fontFamily: 'monospace', fontSize: 11, margin: 0, marginLeft: -7 }}>{record.mid || '-'}</Tag>
                    <div style={{ display: 'flex', alignItems: 'center', marginLeft: 1, maxWidth: '100%', minWidth: 0 }}>
                      <Text
                        className="model-remark-text"
                        type="secondary"
                        style={{ 
                          fontSize: 11, 
                          color: record.remark ? undefined : 'var(--text-tertiary, #8c8c8c)',
                          cursor: isLibrary ? 'default' : 'pointer',
                        }}
                        ellipsis={{ tooltip: record.remark || false }}
                        editable={isLibrary ? undefined : {
                          tooltip: false,
                          text: record.remark || '',
                          triggerType: ['icon', 'text'],
                          onChange: (val) => handleUpdateRemark(record.id, val),
                        }}
                      >
                        {record.remark || (isLibrary ? '-' : t('redemptions.add_remark', '添加备注'))}
                      </Text>
                    </div>
                  </div>
                </CardRow>
                <CardRow label={t('models.mobile_model_id', '模型ID')}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                    <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 4 }}>
                      <Tag color="blue" style={{ fontSize: 11, width: 'fit-content', maxWidth: '100%', margin: 0, whiteSpace: 'normal', wordBreak: 'break-all' }}>{record.model_id}</Tag>
                      {record.model_id_alias && (
                        <Text style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)' }}>({record.model_id_alias})</Text>
                      )}
                    </div>
                    {(() => {
                      let rules: { name: string; eid?: string }[] = [];
                      try {
                        if (record.forward_rule_ids) {
                          const ruleIds = JSON.parse(record.forward_rule_ids);
                          if (Array.isArray(ruleIds)) {
                            rules = ruleIds.map((id: number) => {
                              const r = allForwardRules.find(rule => rule.id === id);
                              return r ? { name: r.name, eid: r.eid } : null;
                            }).filter(Boolean) as { name: string; eid?: string }[];
                          }
                        }
                      } catch (e) { }
                      if (rules.length > 0) {
                        return (
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                            {rules.map((rule, idx) => (
                              <div key={idx} style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                                <div style={{ fontSize: 11, color: '#1677ff' }}>{t('models.mounted_prefix', '已挂载:')} {rule.name}</div>
                                {rule.eid && (
                                  <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)' }}>
                                    EID: <span style={{ fontFamily: 'monospace' }}>{rule.eid}</span>
                                  </div>
                                )}
                              </div>
                            ))}
                          </div>
                        );
                      }
                      return null;
                    })()}
                  </div>
                </CardRow>
                <CardRow label={t('models.billing_type', '计费类型')}>
                  <Space direction="vertical" size={4}>
                    <Tag color={colors[billingTypeVal]} style={{ margin: 0 }}>{t(`models.type_${billingTypeVal}`)}</Tag>
                    {br && (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
                        <a
                          href={billingRulesEditPath(adminPath, br.pid || br.id)}
                          target="_blank"
                          rel="noreferrer"
                          style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)', textDecoration: 'underline' }}
                        >
                          {br.name}
                        </a>
                        {br.pid && <Text type="secondary" style={{ fontSize: 11 }}>PID: {br.pid}</Text>}
                      </div>
                    )}
                  </Space>
                </CardRow>
                <CardRow label={t('models.rates', '费率')}>
                  {(() => {
                    const taxMeta = br ? parseBillingTaxMeta(br.extended_config) : null;
                    return (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                        {br ? <RateDisplay rule={br} currencySymbol={currencySymbol} formatPrice={formatPrice} /> : <Text type="secondary" italic>{t('models.mobile_unmounted', '未挂载')}</Text>}
                        {(taxMeta || record.site_discount_enabled === 1 || record.voucher_site_discount_enabled === 1 || record.global_discount_enabled === 1 || discountScheduleOn(record.discount_schedule) || limitedDiscountOn(record.discount_schedule)) && (
                          <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 4 }}>
                            {taxMeta && (
                              <Tag color={taxMeta.included ? 'geekblue' : 'gold'} variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                                {taxMeta.label}
                              </Tag>
                            )}
                        {record.site_discount_enabled === 1 && (
                          <Tag color="volcano" variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                            {t('models.badge_api_floor', { rate: formatRate(Number(record.site_discount || 1)), defaultValue: `API限价X${formatRate(Number(record.site_discount || 1))}` })}
                            {formatCacheReadBadgeSuffix(record, record.site_discount, record.cache_read_site_discount, record.cache_read_site_discount_enabled)}
                          </Tag>
                        )}
                        {record.voucher_site_discount_enabled === 1 && (
                          <Tag color="orange" variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                            {t('models.badge_voucher_floor', { rate: formatRate(Number(record.voucher_site_discount || 1)), defaultValue: `卡券限价X${formatRate(Number(record.voucher_site_discount || 1))}` })}
                            {formatCacheReadBadgeSuffix(record, record.voucher_site_discount, record.cache_read_voucher_site_discount, record.cache_read_voucher_site_discount_enabled)}
                          </Tag>
                        )}
                        {record.global_discount_enabled === 1 && (
                          <Tag color="purple" variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                            {t('models.badge_global_discount', { rate: formatRate(Number(record.global_discount || 1)), defaultValue: `全站折扣X${formatRate(Number(record.global_discount || 1))}` })}
                            {formatCacheReadBadgeSuffix(record, record.global_discount, record.cache_read_global_discount, record.cache_read_global_discount_enabled)}
                          </Tag>
                        )}
                        {record.global_discount_enabled === 1 && limitedDiscountOn(record.discount_schedule) && (
                          <Tag color={isLimitedDiscountExpired(record.discount_schedule, operationTz) ? 'default' : 'magenta'} variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                            {isLimitedDiscountExpired(record.discount_schedule, operationTz) ? t('models.badge_limited_expired', '限时折扣已到期') : t('models.limited_discount_label', '限时折扣')}
                          </Tag>
                        )}
                        {record.global_discount_enabled === 1 && discountScheduleOn(record.discount_schedule) && (
                          <Tooltip title={t('models.schedule_enabled_short_tip', '已启用模型分时段折扣规划')}>
                            <Tag color={isDiscountScheduleExpired(record.discount_schedule, operationTz) ? 'default' : 'cyan'} variant="filled" style={{ fontSize: '10px', margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                              {isDiscountScheduleExpired(record.discount_schedule, operationTz) ? t('models.badge_schedule_expired', '分时段折扣已到期') : t('models.badge_schedule_active', '分时段折扣')}
                            </Tag>
                          </Tooltip>
                        )}
                      </div>
                    )}
                  </div>
                    );
                  })()}
                </CardRow>
                {(record.pre_deduction ?? 0) > 0 && (
                  <CardRow label={t('models.mobile_pre_deduction', '预扣')}>
                    <Text style={{ fontSize: 11, color: '#faad14' }}>
                      {formatPrice(record.pre_deduction)}{record.type_id && getTypeName(record.type_id)?.includes('视频') ? t('models.pre_deduction_per_sec_suffix', '/秒 (按秒预扣)') : ''}
                    </Text>
                  </CardRow>
                )}
                <CardRow label={t('models.col_sort_order', '页面排序')}>
                  <div style={{ display: 'flex', alignItems: 'center' }}>
                    <Text
                      editable={isLibrary ? undefined : {
                        tooltip: false,
                        text: String(record.sort_order ?? 0),
                        onChange: (val) => {
                          const num = parseInt(val.trim(), 10);
                          handleUpdateSortOrder(record.id, isNaN(num) ? 0 : num);
                        },
                      }}
                      style={{
                        fontFamily: 'monospace',
                        fontSize: 12,
                        fontWeight: 600,
                        color: (record.sort_order ?? 0) > 0 ? '#1677ff' : undefined,
                      }}
                    >
                      {record.sort_order ?? 0}
                    </Text>
                  </div>
                </CardRow>
                <CardActions>
                  {isLibrary ? (
                    <>
                      <Button size="small" icon={<EditOutlined />} onClick={() => handleEdit(record)} />
                      <Button size="small" icon={<CopyOutlined />} onClick={() => openCopyModal(record)} />
                      <Tooltip
                        title={
                          activeMirror
                            ? `源站镜像中（${activeMirror.source_name}），请先关闭源站镜像后再手动上架`
                            : undefined
                        }
                      >
                        <Button
                          size="small"
                          icon={<CloudUploadOutlined />}
                          disabled={Boolean(activeMirror)}
                          loading={publishingId === modelRowKey(record)}
                          onClick={() => handlePublish(record)}
                        >
                          {t('models.publish_model')}
                        </Button>
                      </Tooltip>
                      {isSystemPluginModel(record) ? (
                        <Tooltip title={t('models.plugin_model_no_delete', '系统插件模型不可删除')}>
                          <Button size="small" icon={<DeleteOutlined />} danger disabled />
                        </Tooltip>
                      ) : (
                        <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record)}>
                          <Button size="small" icon={<DeleteOutlined />} danger />
                        </Popconfirm>
                      )}
                    </>
                  ) : (
                    <>
                      <Button size="small" icon={<EditOutlined />} onClick={() => handleEdit(record)} />
                      <Button size="small" icon={<CopyOutlined />} onClick={() => openCopyModal(record)} />
                      {!isFromTkeapiSource(record) && (
                        <Button
                          size="small"
                          icon={<CloudDownloadOutlined />}
                          loading={publishingId === modelRowKey(record)}
                          onClick={() => handleUnlist(record)}
                        >
                          {t('models.unlist_model')}
                        </Button>
                      )}
                      {!isFromLibrary(record) && !isSystemPluginModel(record) && (
                        <Popconfirm
                          title={
                            isFromTkeapiSource(record)
                              ? t('models.delete_tkeapi_confirm', '确定删除该模型并解绑模型源？')
                              : t('common.confirm_delete')
                          }
                          onConfirm={() => handleDelete(record)}
                        >
                          <Button size="small" icon={<DeleteOutlined />} danger />
                        </Popconfirm>
                      )}
                    </>
                  )}
                </CardActions>
              </MobileCard>
            );
          }}
        />
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 12, width: '100%', minWidth: 0 }}>
          <div 
            ref={tableContainerRef}
            className="table-scroll-container"
            style={{ 
              width: '100%', 
              maxWidth: '100%',
              overflowX: 'auto',
              '--col-width-0': `${currentWidthsRef.current[0]}px`,
              '--col-width-1': `${currentWidthsRef.current[1]}px`,
              '--col-width-2': `${currentWidthsRef.current[2]}px`,
              '--col-width-3': `${currentWidthsRef.current[3]}px`,
              '--col-width-4': `${currentWidthsRef.current[4]}px`,
              '--col-width-5': `${currentWidthsRef.current[5]}px`,
              '--col-width-6': `${currentWidthsRef.current[6]}px`,
              '--col-width-7': `${currentWidthsRef.current[7]}px`,
              '--table-scroll-x': `${currentWidthsRef.current.reduce((a, b) => a + b, 0)}px`
            } as React.CSSProperties}
          >
            <div style={{ minWidth: 'var(--table-scroll-x, 1170px)', display: 'flex', flexDirection: 'column', gap: 0 }}>
              {loading ? (
                <Table className="compact-table" dataSource={[]} columns={resizableColumns} loading rowKey="id" tableLayout="fixed" />
              ) : displayGroups.length === 0 ? (
                <Table className="compact-table" dataSource={[]} columns={resizableColumns} rowKey="id" tableLayout="fixed" />
              ) : (
                <>
                  {displayGroups.length > 0 && (
                    <div style={{ marginBottom: 12 }}>
                      <Table
                        className="compact-table header-only-table"
                        dataSource={[]}
                        columns={resizableColumns}
                        components={tableComponents}
                        rowKey="id"
                        size="small"
                        tableLayout="fixed"
                        pagination={false}
                        style={{ marginBottom: 0 }}
                      />
                    </div>
                  )}
                  {displayGroups.map((item, index) => {
                    if (item.type === 'singles') {
                      return (
                        <div
                          key={`singles-${index}`}
                          style={{
                            marginBottom: 12,
                          }}
                        >
                          <Table
                            className="compact-table"
                            dataSource={item.children}
                            columns={resizableColumns}
                            rowKey={modelRowKey}
                            size="small"
                            pagination={false}
                            showHeader={false}
                            tableLayout="fixed"
                            style={{ marginBottom: 0 }}
                            rowSelection={isBatchEditMode ? {
                              selectedRowKeys,
                              onChange: (newKeys: React.Key[]) => {
                                const currentSinglesRowKeys = new Set(item.children.map((c: any) => modelRowKey(c)));
                                setSelectedRowKeys(prev => {
                                  const otherKeys = prev.filter(k => !currentSinglesRowKeys.has(String(k)));
                                  return [...otherKeys, ...newKeys];
                                });
                              }
                            } : undefined}
                          />
                        </div>
                      );
                    }
                    // 多个相同 model_id 的模型分组展示
                    return (
                      <GroupedModelTable
                        key={item.key}
                        group={item}
                        columns={resizableColumns}
                        isLight={isLight}
                        forceCollapsed={showGroupsOnly}
                        onRefresh={fetchModels}
                        setModels={setModels}
                        isBatchEditMode={isBatchEditMode}
                        selectedRowKeys={selectedRowKeys}
                        setSelectedRowKeys={setSelectedRowKeys}
                        isLibrary={isLibrary}
                      />
                    );
                  })}
                </>
              )}
            </div>
          </div>
          
          {!loading && totalCount > 0 && (
            <div style={{ display: 'flex', justifyContent: 'flex-end', padding: '0 8px' }}>
              <ListPagination
                current={currentPage}
                pageSize={pageSize}
                total={totalCount}
                onChange={onChange}
                size={screens.xs ? 'small' : undefined}
              />
            </div>
          )}
        </div>
      )}
      </>
      ) : (
        <div style={{ animation: 'fadeIn 0.3s' }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 12 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 16 }}>
              <Button icon={<ArrowLeftOutlined />} onClick={handleCloseEditor}>{t('common.back', '返回')}</Button>
              <Title level={3} style={{ margin: 0 }}>
                {editingModel ? t('models.edit_model') : t('models.add_model')}
              </Title>
            </div>
            <Space>
              <Button onClick={handleCloseEditor}>{t('common.cancel', '取消')}</Button>
              <Button
                type="primary"
                loading={saving}
                onClick={() => {
                  if (saving) return;
                  setSaving(true);
                  form.submit();
                }}
              >
                {t('models.save_model', '保存模型')}
              </Button>
            </Space>
          </div>
          <div style={{ width: '100%' }}>
            <Form 
              form={form} 
              layout="vertical" 
              onFinish={handleSave} 
              onFinishFailed={(info) => {
                setSaving(false);
                if (info.errorFields && info.errorFields.length > 0) {
                  message.error(info.errorFields[0].errors[0]);
                }
              }} 
              initialValues={{ is_active: true, enable_log_content: 0, pre_deduction: 1 }}
            >
              {/* Hidden inputs to preserve form data for the custom fields */}
              <Form.Item name="provider_id" hidden><Input /></Form.Item>
              <Form.Item name="api_provider_id" hidden><Input /></Form.Item>
              <Form.Item name="type_id" hidden rules={[{ required: true, message: t('models.err_select_type', '请选择模型类型') }]}><Input /></Form.Item>
              <Form.Item name="billing_rule_id" hidden rules={[{ required: true, message: t('models.err_select_billing_rule', '请选择计费模版') }]}><Input /></Form.Item>
              <Form.Item 
                name="forward_rule_ids" 
                hidden 
                rules={[
                  {
                    validator: async (_, value) => {
                      if (isEditingTkeapiForwardLocked) {
                        return Promise.resolve();
                      }
                      if (!value || !Array.isArray(value) || value.length === 0) {
                        return Promise.reject(new Error(t('models.err_select_forward_rule', '请选择挂载转发规则组合')));
                      }
                      if (value.length > 1) {
                        return Promise.reject(new Error(t('models.err_only_one_forward_rule', '只能选择一个转发规则组合')));
                      }
                      return Promise.resolve();
                    }
                  }
                ]}
              >
                <Input />
              </Form.Item>

              <Row gutter={24}>
                {/* 左侧基本配置栏 */}
                <Col xs={24} md={10} xl={10}>
                  <div style={{ padding: 16, background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8, height: 'calc(100vh - 220px)', overflowY: 'auto' }}>
                    <Form.Item name="name" label={<Text strong>{t('models.model_name')}</Text>} rules={[{ required: true }]} style={{ marginBottom: 12 }}>
                      <Input placeholder="e.g. GPT-4o" />
                    </Form.Item>
                    
                    <Form.Item name="model_id" label={<Text strong>{t('models.model_id')}({t('models.model_request_id_suffix', '模型请求ID')})</Text>} rules={[{ required: true }]} style={{ marginBottom: 12 }}>
                      <Input
                        placeholder="e.g. gpt-4o"
                        onChange={(e) => {
                          if (!editingTkeapiRemoteModelId) return;
                          const nextId = e.target.value.trim();
                          const curAlias = String(form.getFieldValue('model_id_alias') || '').trim();
                          if (nextId && nextId !== editingTkeapiRemoteModelId) {
                            if (!aliasEnabled || !curAlias) {
                              setAliasEnabled(true);
                              form.setFieldsValue({ model_id_alias: editingTkeapiRemoteModelId });
                            }
                          } else if (nextId === editingTkeapiRemoteModelId && curAlias === editingTkeapiRemoteModelId) {
                            setAliasEnabled(false);
                            form.setFieldsValue({ model_id_alias: '' });
                          }
                        }}
                      />
                    </Form.Item>

                    {/* 模型ID别名映射 */}
                    <div style={{ marginBottom: 12, padding: '8px 12px', borderRadius: 6, border: '1px solid var(--border-color, #f0f0f0)', background: isLight ? '#fafafa' : 'rgba(255,255,255,0.02)' }}>
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: aliasEnabled || (editingModel?.tkeapi_sources && editingModel.tkeapi_sources.length > 0) ? 8 : 0 }}>
                        <Text style={{ fontSize: 13 }}>{t('models.alias_mapping_label', '模型ID别名映射')}</Text>
                        <Switch size="small" checked={aliasEnabled} onChange={(checked) => { setAliasEnabled(checked); if (!checked) form.setFieldsValue({ model_id_alias: '' }); }} />
                      </div>
                      {editingModel?.tkeapi_sources && editingModel.tkeapi_sources.length > 0 && (
                        <Form.Item
                          noStyle
                          shouldUpdate={(prev, cur) =>
                            prev.model_id !== cur.model_id || prev.model_id_alias !== cur.model_id_alias
                          }
                        >
                          {({ getFieldValue }) => {
                            const curModelId = String(getFieldValue('model_id') || '').trim();
                            const curAlias = String(getFieldValue('model_id_alias') || '').trim();
                            const isRenamedFromUpstream = Boolean(
                              editingTkeapiRemoteModelId &&
                                curModelId &&
                                curModelId !== editingTkeapiRemoteModelId,
                            );
                            const needRestoreUpstreamAlias =
                              isRenamedFromUpstream &&
                              (!aliasEnabled || curAlias !== editingTkeapiRemoteModelId);
                            return (
                              <div style={{ marginBottom: aliasEnabled ? 8 : 0, padding: '6px 8px', borderRadius: 4, background: isLight ? '#f0f7ff' : 'rgba(22,119,255,0.1)', border: '1px solid rgba(22,119,255,0.22)', fontSize: 11.5, lineHeight: 1.45, color: isLight ? '#1d4ed8' : '#93c5fd' }}>
                                {editingTkeapiRemoteModelId ? (
                                  <>
                                    {t('models.tkeapi_alias_single_hint', '已绑定 TKEAPI 上游源')}「{editingModel.tkeapi_sources!.map((s) => s.source_name).join(' / ')}」· {t('models.remote_model_label', '上游原始 ID')}：
                                    <span style={{ fontFamily: 'monospace', fontWeight: 600 }}>{editingTkeapiRemoteModelId}</span>。
                                    {isRenamedFromUpstream && !aliasEnabled
                                      ? t('models.tkeapi_alias_autofill_notice', '关闭别名开关后，保存时仍会自动回填该上游原始 ID 以保证转发与展示一致。')
                                      : t('models.tkeapi_alias_auto_hint', '修改本站模型 ID 时会自动同步该别名及托管渠道映射，上游请求始终使用原始模型 ID。')}
                                    {needRestoreUpstreamAlias && (
                                      <a
                                        style={{ marginLeft: 6, textDecoration: 'underline', whiteSpace: 'nowrap' }}
                                        onClick={() => {
                                          setAliasEnabled(true);
                                          form.setFieldsValue({ model_id_alias: editingTkeapiRemoteModelId });
                                        }}
                                      >
                                        {aliasEnabled
                                          ? t('models.tkeapi_alias_restore', '恢复上游原始 ID')
                                          : t('models.tkeapi_alias_fill_now', '立即回填')}
                                      </a>
                                    )}
                                  </>
                                ) : (
                                  <>
                                    {t('models.tkeapi_alias_multi_hint', '已绑定多个 TKEAPI 上游源（各源托管渠道自动按各自上游原始 ID 转发）：')}
                                    {editingModel.tkeapi_sources!.map((s) => `${s.source_name}→${s.remote_model_id}`).join('；')}
                                  </>
                                )}
                              </div>
                            );
                          }}
                        </Form.Item>
                      )}
                      {aliasEnabled && (
                        <>
                          <Form.Item name="model_id_alias" style={{ marginBottom: 4 }}>
                            <Input placeholder={t('models.alias_placeholder', '填写真实的上游模型ID，如 Kling@3.0')} />
                          </Form.Item>
                          <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)' }}>
                            {t('models.alias_priority_hint', '渠道的模型映射优先级最高。只有渠道未设置映射时，才会使用此处的模型别名。')}
                          </div>
                        </>
                      )}
                    </div>
                    
                    <Form.Item name="original_id" label={<Text strong>{t('models.original_id_label', '模型原始ID(把所有的相同的模型合并显示)')}</Text>} style={{ marginBottom: 12 }} extra={<span style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)' }}>{t('models.original_id_extra', '如果不填，默认使用模型请求ID合并。')}</span>}>
                      <Input placeholder="e.g. gpt-4o" />
                    </Form.Item>
                    
                    <Form.Item noStyle shouldUpdate={(prevValues, currentValues) => prevValues.model_id !== currentValues.model_id || prevValues.original_id !== currentValues.original_id}>
                      {({ getFieldValue }) => {
                        if (editingModel) return null;
                        const currentModelId = getFieldValue('model_id');
                        const currentOriginalId = getFieldValue('original_id');
                        const targetId = currentOriginalId || currentModelId;
                        if (targetId) {
                          const existingCount = models.filter(m => (m.original_id || m.model_id) === targetId).length;
                          if (existingCount > 0) {
                            return (
                              <div style={{ marginTop: -8, marginBottom: 12, padding: '6px 10px', borderRadius: 6, background: 'rgba(22,119,255,0.08)', border: '1px solid rgba(22,119,255,0.2)', fontSize: 12, color: '#1677ff' }}>
                                {t('models.same_group_hint', { targetId, count: existingCount, defaultValue: `💡 该ID (${targetId}) 已有 ${existingCount} 个模型，新模型将在模型广场中与其自动归为同组显示。` })}
                              </div>
                            );
                          }
                        }
                        return null;
                      }}
                    </Form.Item>

                    {/* 官方服务商与 API 服务商选择 */}
                    <Row gutter={8} style={{ marginBottom: 12 }}>
                      <Col span={12}>
                        <Form.Item shouldUpdate={(prev, cur) => prev.provider_id !== cur.provider_id} noStyle>
                          {() => {
                            const val = form.getFieldValue('provider_id');
                            const provider = allProviders.find(p => p.id === val);
                            const isActive = activeRightPanel === 'provider';
                            return (
                              <div onClick={() => setActiveRightPanel('provider')} style={{ padding: '8px 12px', borderRadius: 6, border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), background: isActive ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)') : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'), cursor: 'pointer', transition: 'all 0.2s' }}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit', flexShrink: 0 }}>{t('models.provider', '官方服务商')}</Text>
                                  <span style={{ fontSize: 13, color: isActive ? 'var(--text)' : 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                    {provider ? (isEn && provider.name_en ? provider.name_en : provider.name) : <span style={{ opacity: 0.5 }}>{t('models.click_to_select', '点击选择')}</span>} <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                  </span>
                                </div>
                              </div>
                            );
                          }}
                        </Form.Item>
                      </Col>
                      <Col span={12}>
                        <Form.Item shouldUpdate={(prev, cur) => prev.api_provider_id !== cur.api_provider_id} noStyle>
                          {() => {
                            const val = form.getFieldValue('api_provider_id');
                            const isActive = activeRightPanel === 'api_provider';
                            const apiProvider = allApiProviders.find(p => p.id === val);
                            return (
                              <div onClick={() => setActiveRightPanel('api_provider')} style={{ padding: '8px 12px', borderRadius: 6, border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), background: isActive ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)') : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'), cursor: 'pointer', transition: 'all 0.2s' }}>
                                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit', flexShrink: 0 }}>{t('models.api_provider', 'API服务商')}</Text>
                                  <span style={{ fontSize: 13, color: isActive ? 'var(--text)' : 'var(--text-secondary)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                    {apiProvider ? (isEn && apiProvider.name_en ? apiProvider.name_en : apiProvider.name) : <span style={{ opacity: 0.5 }}>{t('models.click_to_select', '点击选择')}</span>} <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                  </span>
                                </div>
                              </div>
                            );
                          }}
                        </Form.Item>
                      </Col>
                    </Row>

                    <Form.Item
                      name="logo"
                      label={<Text strong>{t('models.model_logo_label', '模型 Logo')}</Text>}
                      style={{ marginBottom: 12 }}
                      getValueFromEvent={(icon) => icon?.name || undefined}
                    >
                      <IconPicker
                        onChange={(icon) => {
                          logoManuallyEditedRef.current = Boolean(icon?.name);
                          form.setFieldsValue({ logo: icon?.name || undefined });
                        }}
                        placeholder={t('models.pick_logo_placeholder', '选择模型图标')}
                      />
                    </Form.Item>

                    <Form.Item name="description" label={<Text strong>{t('models.model_description_label', '模型简介')}</Text>} style={{ marginBottom: 12 }}>
                      <Input.TextArea placeholder={t('models.model_description_placeholder', '模型简介，可以在前台展示给用户')} rows={1} />
                    </Form.Item>

                    <Form.Item name="remark" label={<Text strong>{t('models.model_remark_label', '模型备注')}</Text>} style={{ marginBottom: 12 }}>
                      <Input.TextArea placeholder={t('models.model_remark_placeholder', '向商户开放此模型后，商户可在 MID 下查看备注')} rows={1} />
                    </Form.Item>



                    <div style={{ marginBottom: 16 }}>
                      <Text strong style={{ display: 'block', marginBottom: 8 }}>{t('models.association_settings', '关联设置')}</Text>

                      {/* Type */}
                      <Form.Item shouldUpdate={(prev, cur) => prev.type_id !== cur.type_id} noStyle>
                        {() => {
                          const val = form.getFieldValue('type_id');
                          const type = allTypes.find(p => p.id === val);
                          const isActive = activeRightPanel === 'type';
                          return (
                            <div onClick={() => setActiveRightPanel('type')} style={{ padding: '8px 12px', borderRadius: 6, marginBottom: 6, border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), background: isActive ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)') : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'), cursor: 'pointer', transition: 'all 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>
                                  <span style={{ color: '#ff4d4f', marginRight: 4, fontFamily: 'SimSun, sans-serif' }}>*</span>{t('models.model_type_label', '模型类型')}
                                </Text>
                                <span style={{ fontSize: 13, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>
                                  {type ? (isEn && type.name_en ? type.name_en : type.name) : <span style={{ opacity: 0.5 }}>{t('models.click_to_select', '点击选择')}</span>} <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                </span>
                              </div>
                            </div>
                          );
                        }}
                      </Form.Item>

                      {/* Billing Rule */}
                      <Form.Item shouldUpdate={(prev, cur) => prev.billing_rule_id !== cur.billing_rule_id} noStyle>
                        {() => {
                          const val = form.getFieldValue('billing_rule_id');
                          const br = allBillingRules.find(p => p.id === val);
                          const isActive = activeRightPanel === 'billing_rule';
                          return (
                            <div onClick={() => setActiveRightPanel('billing_rule')} style={{ padding: '8px 12px', borderRadius: 6, marginBottom: 6, border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), background: isActive ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)') : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'), cursor: 'pointer', transition: 'all 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>
                                  <span style={{ color: '#ff4d4f', marginRight: 4, fontFamily: 'SimSun, sans-serif' }}>*</span>{t('models.billing_template_label', '计费模板')}
                                </Text>
                                <span style={{ fontSize: 13, color: isActive ? 'var(--text)' : 'var(--text-secondary)' }}>
                                  {br ? (
                                    <>
                                      {br.name}
                                      {br.pid && <span style={{ opacity: 0.6, marginLeft: 6 }}>(PID: {br.pid})</span>}
                                    </>
                                  ) : val ? (
                                    <span style={{ color: '#ff4d4f' }}>{t('models.billing_template_missing', '原模板已停用或不存在，请重新选择')}</span>
                                  ) : (
                                    <span style={{ opacity: 0.5 }}>{t('models.click_to_select', '点击选择')}</span>
                                  )} <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                </span>
                              </div>
                            </div>
                          );
                        }}
                      </Form.Item>

                      {/* Forward Rules */}
                      <Form.Item shouldUpdate={(prev, cur) => prev.forward_rule_ids !== cur.forward_rule_ids} noStyle>
                        {() => {
                          const val = form.getFieldValue('forward_rule_ids') || [];
                          const matchedRules = allForwardRules.filter(r => val.includes(r.id));
                          const selectedRule = isEditingTkeapiForwardLocked
                            ? (matchedRules.find(r => r.rule_type === 'tkeapi') || matchedRules[0])
                            : matchedRules[0];
                          const isActive = !isEditingTkeapiForwardLocked && activeRightPanel === 'forward_rules';
                          const cardNode = (
                            <div
                              onClick={isEditingTkeapiForwardLocked ? undefined : () => setActiveRightPanel('forward_rules')}
                              aria-disabled={isEditingTkeapiForwardLocked}
                              style={{
                                padding: '8px 12px',
                                borderRadius: 6,
                                marginBottom: 6,
                                border: isActive ? '1px solid var(--text)' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'),
                                background: isEditingTkeapiForwardLocked
                                  ? (isLight ? '#f4f4f5' : 'rgba(255,255,255,0.03)')
                                  : isActive
                                    ? (isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)')
                                    : (isLight ? '#fff' : 'rgba(255,255,255,0.02)'),
                                cursor: isEditingTkeapiForwardLocked ? 'not-allowed' : 'pointer',
                                opacity: isEditingTkeapiForwardLocked ? 0.78 : 1,
                                transition: 'all 0.2s',
                              }}
                            >
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                                  <Text strong={isActive} style={{ color: isActive ? 'var(--text)' : 'inherit' }}>
                                    <span style={{ color: '#ff4d4f', marginRight: 4, fontFamily: 'SimSun, sans-serif' }}>*</span>{t('models.mount_forward_rule_label', '挂载转发规则组合')}
                                  </Text>
                                  {isEditingTkeapiForwardLocked && (
                                    <Tag icon={<LockOutlined />} style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', borderRadius: 4 }}>
                                      {t('models.readonly_locked_tag', '不可编辑')}
                                    </Tag>
                                  )}
                                </div>
                                <span style={{ fontSize: 13, color: isActive ? 'var(--text)' : 'var(--text-secondary)', textAlign: 'right' }}>
                                  {selectedRule ? (
                                    <>
                                      {selectedRule.name}
                                      {selectedRule.eid && <span style={{ opacity: 0.6, marginLeft: 6 }}>(EID: {selectedRule.eid})</span>}
                                    </>
                                  ) : val.length > 0 ? (
                                    <Tag color="warning" style={{ margin: 0 }}>
                                      {t('models.bound_rule_unavailable_short', { id: val[0], defaultValue: `已绑 #${val[0]}（插件未启用或已停用）` })}
                                    </Tag>
                                  ) : (
                                    <span style={{ opacity: 0.5 }}>{t('models.click_to_select', '点击选择')}</span>
                                  )}
                                  {isEditingTkeapiForwardLocked ? (
                                    <LockOutlined style={{ marginLeft: 6, opacity: 0.55 }} />
                                  ) : (
                                    <ArrowRightOutlined style={{ marginLeft: 4 }} />
                                  )}
                                </span>
                              </div>
                            </div>
                          );
                          return isEditingTkeapiForwardLocked ? (
                            <Tooltip title={t('models.tkeapi_forward_rule_locked_tip', '源自 TKEAPI 模型源的模型固定使用「TKEAPI 模型源直通」转发规则，不可手动修改')}>
                              {cardNode}
                            </Tooltip>
                          ) : cardNode;
                        }}
                      </Form.Item>
                    </div>

                    <Row gutter={16}>
                       <Col span={12}>
                           <Form.Item name="sort_order" label={<Text strong>{t('models.col_sort_order', '页面排序')}</Text>} initialValue={0} style={{ marginBottom: 12 }} extra={<span style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)' }}>{t('models.sort_order_extra', '数值越大在列表中显示越靠前')}</span>}>
                              <InputNumber style={{ width: '100%' }} precision={0} placeholder={t('models.sort_order_placeholder', '越大越靠前')} />
                           </Form.Item>
                       </Col>
                       <Col span={12}>
                          <Form.Item noStyle shouldUpdate={(prev: any, cur: any) => prev.type_id !== cur.type_id}>
                            {({ getFieldValue }: any) => {
                              const typeId = getFieldValue('type_id');
                              const matchedType = allTypes.find(item => item.id === typeId) || typesStats.find(item => item.id === typeId);
                              const isVideo = Boolean(
                                matchedType && (matchedType.name?.includes('视频') || matchedType.name_en?.toLowerCase().includes('video'))
                              );
                              return (
                                <Form.Item
                                  name="pre_deduction"
                                  label={<Text strong>{t('models.pre_deduction_field_label', { currency: settings?.currency?.default_currency || 'USD', defaultValue: `预扣费 (${settings?.currency?.default_currency || 'USD'})` })}</Text>}
                                  initialValue={1}
                                  style={{ marginBottom: 12 }}
                                  rules={[
                                    { required: true, message: t('models.err_pre_deduction_required', '请填写预扣费') },
                                    {
                                      validator: async (_, value) => {
                                        if (value === undefined || value === null || value === '') {
                                          return Promise.resolve();
                                        }
                                        const num = Number(value);
                                        if (!Number.isFinite(num) || num <= 0) {
                                          return Promise.reject(new Error(t('models.err_pre_deduction_positive', '预扣费必须大于 0')));
                                        }
                                        return Promise.resolve();
                                      },
                                    },
                                  ]}
                                  extra={isVideo ? <span style={{ fontSize: 11, color: '#faad14' }}>{t('models.pre_deduction_video_extra', '提示：视频模型按「预扣费 × 视频秒数」进行预扣冻结，防止透支')}</span> : undefined}
                                >
                                  <InputNumber style={{ width: '100%' }} precision={6} min={0} placeholder="1" />
                                </Form.Item>
                              );
                            }}
                          </Form.Item>
                       </Col>
                       <Col span={12} style={{ marginBottom: 12 }}>
                         <div style={{ padding: '8px 12px', borderRadius: 6, border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)', background: isLight ? '#fff' : 'rgba(255,255,255,0.02)', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                           <Text strong style={{ fontSize: 13 }}>{t('common.status')}</Text>
                           <Form.Item name="is_active" htmlFor={undefined} valuePropName="checked" initialValue={true} noStyle>
                             <Switch />
                           </Form.Item>
                         </div>
                       </Col>
                       <Col span={12} style={{ marginBottom: 12 }}>
                         <div style={{ padding: '8px 12px', borderRadius: 6, border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)', background: isLight ? '#fff' : 'rgba(255,255,255,0.02)', display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                           <Text strong style={{ fontSize: 13 }}>{t('models.log_context_label', '记录上下文')}</Text>
                           <Form.Item name="enable_log_content" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                             <Switch />
                           </Form.Item>
                         </div>
                       </Col>
                    </Row>

                    {/* shadcn/ui 风格：折扣与限价统一设置卡片 */}
                    <div style={{
                      marginBottom: 12,
                      borderRadius: 8,
                      border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)',
                      background: isLight ? '#fff' : 'rgba(255,255,255,0.02)',
                      overflow: 'hidden',
                    }}>
                      {/* 1. API折扣限价 */}
                      <Form.Item
                        noStyle
                        shouldUpdate={(prev: any, cur: any) =>
                          prev.site_discount_enabled !== cur.site_discount_enabled
                          || prev.site_discount !== cur.site_discount
                          || prev.cache_read_site_discount_enabled !== cur.cache_read_site_discount_enabled
                          || prev.cache_read_site_discount !== cur.cache_read_site_discount
                          || prev.type_id !== cur.type_id
                          || prev.billing_rule_id !== cur.billing_rule_id
                        }
                      >
                        {({ getFieldValue }: any) => {
                          const enabled = Boolean(getFieldValue('site_discount_enabled'));
                          const rawVal = getFieldValue('site_discount');
                          const isInvalid = enabled && rawVal != null && rawVal !== '' && (!Number.isFinite(Number(rawVal)) || Number(rawVal) <= 0);
                          const showCacheRead = enabled && isChatCacheReadModel(getFieldValue('type_id'), getFieldValue('billing_rule_id'));
                          const cacheSiteEnabled = Boolean(getFieldValue('cache_read_site_discount_enabled'));
                          const rawCacheVal = getFieldValue('cache_read_site_discount');
                          const isCacheInvalid = showCacheRead && cacheSiteEnabled && rawCacheVal != null && rawCacheVal !== '' && (!Number.isFinite(Number(rawCacheVal)) || Number(rawCacheVal) <= 0);
                          const siteNum = rawVal != null && rawVal !== '' && Number.isFinite(Number(rawVal)) && Number(rawVal) > 0 ? Number(rawVal) : 1.0;
                          const cacheSiteNum = rawCacheVal != null && rawCacheVal !== '' && Number.isFinite(Number(rawCacheVal)) && Number(rawCacheVal) > 0 ? Number(rawCacheVal) : siteNum;
                          const cacheSiteBelowAboveOneRegular = showCacheRead && cacheSiteEnabled && !isInvalid && !isCacheInvalid && siteNum > 1 + 1e-6 && cacheSiteNum < siteNum - 1e-6;
                          return (
                            <div style={{
                              padding: '10px 12px',
                              borderBottom: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.06)',
                            }}>
                              <div style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 12,
                              }}>
                                <div style={{ flex: 1, minWidth: 0 }}>
                                  <div style={{ fontSize: 13, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>{t('models.api_site_discount_title', 'API折扣限价')}</div>
                                  <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                    {t('models.api_site_discount_desc', '常规调用最低保底倍率')}
                                  </div>
                                  {isInvalid && (
                                    <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                      {t('models.err_api_floor_positive_short', 'API折扣限价倍率必须大于 0（免费请在下方高级设置中配置）')}
                                    </div>
                                  )}
                                </div>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                  {enabled && (
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                      <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                      <Form.Item
                                        name="site_discount"
                                        initialValue={1.0}
                                        noStyle
                                        rules={[{
                                          validator: (_: any, value: number) => {
                                            if (value == null || (value as unknown) === '') {
                                              return Promise.resolve();
                                            }
                                            const num = Number(value);
                                            if (!Number.isFinite(num) || num <= 0) {
                                              return Promise.reject(t('models.err_api_floor_positive', 'API折扣限价倍率必须大于 0（不填代表跟随计费规则原价；免费请在下方高级设置中配置）'));
                                            }
                                            return Promise.resolve();
                                          },
                                        }]}
                                      >
                                        <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder="1.000" />
                                      </Form.Item>
                                    </div>
                                  )}
                                  <Form.Item name="site_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={true} noStyle>
                                    <Switch
                                      checkedChildren={t('redemptions.switch_on', '开启')}
                                      unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                      onChange={(checked) => {
                                        if (!checked) {
                                          form.setFieldValue('cache_read_site_discount_enabled', false);
                                        }
                                      }}
                                    />
                                  </Form.Item>
                                </div>
                              </div>
                              {showCacheRead && (
                                <div style={{
                                  marginTop: 8,
                                  paddingTop: 8,
                                  borderTop: isLight ? '1px dashed #ececee' : '1px dashed rgba(255,255,255,0.08)',
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  gap: 12,
                                }}>
                                  <div style={{ flex: 1, minWidth: 0 }}>
                                    <div style={{ fontSize: 12, fontWeight: 500, lineHeight: '18px', color: 'var(--text)', display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                      <span>{t('models.cache_read_api_floor_title', '缓存读取 API 限价')}</span>
                                      <Tag color={cacheSiteEnabled ? 'cyan' : 'default'} variant="filled" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                        {cacheSiteEnabled
                                          ? t('models.cache_read_custom_tag', '单独设置')
                                          : t('models.cache_read_follow_model_tag', '跟随模型限价')}
                                      </Tag>
                                    </div>
                                    <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                      {cacheSiteEnabled
                                        ? t('models.cache_read_api_floor_desc', '仅作用于缓存读取计费项的常规调用保底倍率，避免读缓被常规折扣低价击穿')
                                        : t('models.cache_read_api_floor_follow_desc', {
                                          rate: formatRate(siteNum),
                                          defaultValue: `默认跟随上方 API 折扣限价（当前 ${formatRate(siteNum)}），单独开启后可独立设置`,
                                        })}
                                    </div>
                                    {isCacheInvalid && (
                                      <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                        {t('models.err_cache_read_api_floor_positive', '缓存读取 API 折扣限价倍率必须大于 0')}
                                      </div>
                                    )}
                                    {cacheSiteBelowAboveOneRegular && (
                                      <div style={{ marginTop: 4 }}>
                                        <div style={{ fontSize: 11, color: '#fa8c16', marginBottom: 2 }}>
                                          {t('models.warn_cache_read_site_below_fx', {
                                            regular: formatRate(siteNum),
                                            cache: formatRate(cacheSiteNum),
                                            defaultValue: `提示：常规限价高于原价（${formatRate(siteNum)}），当前缓存读取限价为 ${formatRate(cacheSiteNum)}；若为跨币种汇率或整体加价，建议同步调整`,
                                          })}
                                        </div>
                                        <Button
                                          type="link"
                                          size="small"
                                          style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                          onClick={() => {
                                            form.setFieldValue('cache_read_site_discount', siteNum);
                                            form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                          }}
                                        >
                                          {t('models.sync_cache_read_to_site_btn', {
                                            val: formatRate(siteNum),
                                            defaultValue: `👉 点击同步设为 ${formatRate(siteNum)}`,
                                          })}
                                        </Button>
                                      </div>
                                    )}
                                  </div>
                                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                    {cacheSiteEnabled && (
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                        <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                        <Form.Item
                                          name="cache_read_site_discount"
                                          initialValue={1.0}
                                          noStyle
                                          rules={[{
                                            validator: (_: any, value: number) => {
                                              if (!form.getFieldValue('cache_read_site_discount_enabled')) return Promise.resolve();
                                              if (value == null || (value as unknown) === '') return Promise.resolve();
                                              const num = Number(value);
                                              if (!Number.isFinite(num) || num <= 0) {
                                                return Promise.reject(t('models.err_cache_read_api_floor_positive', '缓存读取 API 折扣限价倍率必须大于 0'));
                                              }
                                              return Promise.resolve();
                                            },
                                          }]}
                                        >
                                          <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder={siteNum.toFixed(3)} />
                                        </Form.Item>
                                      </div>
                                    )}
                                    <Form.Item name="cache_read_site_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                      <Switch
                                        size="small"
                                        checkedChildren={t('redemptions.switch_on', '开启')}
                                        unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                        onChange={(checked) => {
                                          if (checked) {
                                            form.setFieldValue('cache_read_site_discount', siteNum);
                                          }
                                          form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                        }}
                                      />
                                    </Form.Item>
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        }}
                      </Form.Item>

                      {/* 2. 卡券折扣限价 */}
                      <Form.Item
                        noStyle
                        shouldUpdate={(prev: any, cur: any) =>
                          prev.voucher_site_discount_enabled !== cur.voucher_site_discount_enabled
                          || prev.voucher_site_discount !== cur.voucher_site_discount
                          || prev.cache_read_voucher_site_discount_enabled !== cur.cache_read_voucher_site_discount_enabled
                          || prev.cache_read_voucher_site_discount !== cur.cache_read_voucher_site_discount
                          || prev.type_id !== cur.type_id
                          || prev.billing_rule_id !== cur.billing_rule_id
                        }
                      >
                        {({ getFieldValue }: any) => {
                          const enabled = Boolean(getFieldValue('voucher_site_discount_enabled'));
                          const rawVal = getFieldValue('voucher_site_discount');
                          const isInvalid = enabled && rawVal != null && rawVal !== '' && (!Number.isFinite(Number(rawVal)) || Number(rawVal) <= 0);
                          const voucherNum = rawVal != null && rawVal !== '' && Number.isFinite(Number(rawVal)) && Number(rawVal) > 0 ? Number(rawVal) : 1.0;
                          const showCacheRead = enabled && isChatCacheReadModel(getFieldValue('type_id'), getFieldValue('billing_rule_id'));
                          const cacheVoucherEnabled = Boolean(getFieldValue('cache_read_voucher_site_discount_enabled'));
                          const rawCacheVal = getFieldValue('cache_read_voucher_site_discount');
                          const isCacheInvalid = showCacheRead && cacheVoucherEnabled && rawCacheVal != null && rawCacheVal !== '' && (!Number.isFinite(Number(rawCacheVal)) || Number(rawCacheVal) <= 0);
                          return (
                            <div style={{
                              padding: '10px 12px',
                              borderBottom: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.06)',
                            }}>
                              <div style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 12,
                              }}>
                                <div style={{ flex: 1, minWidth: 0 }}>
                                  <div style={{ fontSize: 13, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>{t('models.voucher_site_discount_title', '卡券折扣限价')}</div>
                                  <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                    {t('models.voucher_site_discount_desc', '兑换码与会员卡券保底，未开启则同上')}
                                  </div>
                                  {isInvalid && (
                                    <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                      {t('models.err_voucher_floor_positive', '卡券折扣限价倍率必须大于 0（不填代表跟随计费规则原价 1.0）')}
                                    </div>
                                  )}
                                </div>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                  {enabled && (
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                      <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                      <Form.Item
                                        name="voucher_site_discount"
                                        initialValue={1.0}
                                        noStyle
                                        rules={[{
                                          validator: (_: any, value: number) => {
                                            if (value == null || (value as unknown) === '') {
                                              return Promise.resolve();
                                            }
                                            const num = Number(value);
                                            if (!Number.isFinite(num) || num <= 0) {
                                              return Promise.reject(t('models.err_voucher_floor_positive', '卡券折扣限价倍率必须大于 0（不填代表跟随计费规则原价 1.0）'));
                                            }
                                            return Promise.resolve();
                                          },
                                        }]}
                                      >
                                        <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder="1.000" />
                                      </Form.Item>
                                    </div>
                                  )}
                                  <Form.Item name="voucher_site_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                    <Switch
                                      checkedChildren={t('redemptions.switch_on', '开启')}
                                      unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                      onChange={(checked) => {
                                        if (!checked) {
                                          form.setFieldValue('cache_read_voucher_site_discount_enabled', false);
                                        }
                                      }}
                                    />
                                  </Form.Item>
                                </div>
                              </div>
                              {showCacheRead && (
                                <div style={{
                                  marginTop: 8,
                                  paddingTop: 8,
                                  borderTop: isLight ? '1px dashed #ececee' : '1px dashed rgba(255,255,255,0.08)',
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  gap: 12,
                                }}>
                                  <div style={{ flex: 1, minWidth: 0 }}>
                                    <div style={{ fontSize: 12, fontWeight: 500, lineHeight: '18px', color: 'var(--text)', display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                      <span>{t('models.cache_read_voucher_floor_title', '缓存读取卡券限价')}</span>
                                      <Tag color={cacheVoucherEnabled ? 'cyan' : 'default'} variant="filled" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                        {cacheVoucherEnabled
                                          ? t('models.cache_read_custom_tag', '单独设置')
                                          : t('models.cache_read_follow_voucher_tag', '跟随卡券限价')}
                                      </Tag>
                                    </div>
                                    <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                      {cacheVoucherEnabled
                                        ? t('models.cache_read_voucher_floor_desc', '仅作用于缓存读取计费项的卡券/兑换码保底倍率')
                                        : t('models.cache_read_voucher_floor_follow_desc', {
                                          rate: formatRate(voucherNum),
                                          defaultValue: `默认跟随上方卡券折扣限价（当前 ${formatRate(voucherNum)}），单独开启后可独立设置`,
                                        })}
                                    </div>
                                    {isCacheInvalid && (
                                      <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                        {t('models.err_cache_read_voucher_floor_positive', '缓存读取卡券折扣限价倍率必须大于 0')}
                                      </div>
                                    )}
                                  </div>
                                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                    {cacheVoucherEnabled && (
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                        <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                        <Form.Item
                                          name="cache_read_voucher_site_discount"
                                          initialValue={1.0}
                                          noStyle
                                          rules={[{
                                            validator: (_: any, value: number) => {
                                              if (!form.getFieldValue('cache_read_voucher_site_discount_enabled')) return Promise.resolve();
                                              if (value == null || (value as unknown) === '') return Promise.resolve();
                                              const num = Number(value);
                                              if (!Number.isFinite(num) || num <= 0) {
                                                return Promise.reject(t('models.err_cache_read_voucher_floor_positive', '缓存读取卡券折扣限价倍率必须大于 0'));
                                              }
                                              return Promise.resolve();
                                            },
                                          }]}
                                        >
                                          <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder={voucherNum.toFixed(3)} />
                                        </Form.Item>
                                      </div>
                                    )}
                                    <Form.Item name="cache_read_voucher_site_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                      <Switch
                                        size="small"
                                        checkedChildren={t('redemptions.switch_on', '开启')}
                                        unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                        onChange={(checked) => {
                                          if (checked) {
                                            form.setFieldValue('cache_read_voucher_site_discount', voucherNum);
                                          }
                                        }}
                                      />
                                    </Form.Item>
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        }}
                      </Form.Item>

                      {/* 3. 全站折扣 */}
                      <Form.Item
                        noStyle
                        shouldUpdate={(prev: any, cur: any) =>
                          prev.global_discount_enabled !== cur.global_discount_enabled
                          || prev.global_discount !== cur.global_discount
                          || prev.site_discount_enabled !== cur.site_discount_enabled
                          || prev.site_discount !== cur.site_discount
                          || prev.cache_read_global_discount_enabled !== cur.cache_read_global_discount_enabled
                          || prev.cache_read_global_discount !== cur.cache_read_global_discount
                          || prev.cache_read_site_discount_enabled !== cur.cache_read_site_discount_enabled
                          || prev.cache_read_site_discount !== cur.cache_read_site_discount
                          || prev.type_id !== cur.type_id
                          || prev.billing_rule_id !== cur.billing_rule_id
                        }
                      >
                        {({ getFieldValue }: any) => {
                          const enabled = Boolean(getFieldValue('global_discount_enabled'));
                          const siteEnabled = Boolean(getFieldValue('site_discount_enabled'));
                          const rawSiteDiscount = getFieldValue('site_discount');
                          const siteDiscount = rawSiteDiscount != null && rawSiteDiscount !== '' && Number.isFinite(Number(rawSiteDiscount)) && Number(rawSiteDiscount) > 0
                            ? Number(rawSiteDiscount)
                            : 1.0;
                          const rawGlobal = getFieldValue('global_discount');
                          const isGlobalEmpty = rawGlobal === undefined || rawGlobal === null || rawGlobal === '';
                          const globalNum = isGlobalEmpty ? 1.0 : Number(rawGlobal);
                          const isInvalidZero = enabled && !isGlobalEmpty && (!Number.isFinite(globalNum) || globalNum <= 0);
                          const belowSiteFloor = Boolean(enabled && siteEnabled && Number.isFinite(globalNum) && globalNum > 0 && globalNum < siteDiscount);

                          const showCacheRead = enabled && isChatCacheReadModel(getFieldValue('type_id'), getFieldValue('billing_rule_id'));
                          const cacheSiteEnabled = Boolean(getFieldValue('cache_read_site_discount_enabled'));
                          const rawCacheSite = getFieldValue('cache_read_site_discount');
                          const cacheSiteDiscount = rawCacheSite != null && rawCacheSite !== '' && Number.isFinite(Number(rawCacheSite)) && Number(rawCacheSite) > 0
                            ? Number(rawCacheSite)
                            : siteDiscount;
                          const effCacheSiteFloor = cacheSiteEnabled ? cacheSiteDiscount : siteDiscount;
                          const cacheGlobalEnabled = Boolean(getFieldValue('cache_read_global_discount_enabled'));
                          const rawCacheGlobal = getFieldValue('cache_read_global_discount');
                          const isCacheGlobalEmpty = rawCacheGlobal === undefined || rawCacheGlobal === null || rawCacheGlobal === '';
                          const cacheGlobalNum = isCacheGlobalEmpty ? globalNum : Number(rawCacheGlobal);
                          const isCacheInvalidZero = showCacheRead && cacheGlobalEnabled && !isCacheGlobalEmpty && (!Number.isFinite(cacheGlobalNum) || cacheGlobalNum <= 0);
                          const cacheBelowSiteFloor = Boolean(showCacheRead && cacheGlobalEnabled && siteEnabled && Number.isFinite(cacheGlobalNum) && cacheGlobalNum > 0 && cacheGlobalNum < effCacheSiteFloor - 1e-9);
                          const followGlobalClampedByCacheFloor = Boolean(
                            showCacheRead
                            && !cacheGlobalEnabled
                            && siteEnabled
                            && cacheSiteEnabled
                            && Number.isFinite(globalNum)
                            && globalNum > 0
                            && globalNum < cacheSiteDiscount - 1e-9,
                          );
                          return (
                            <div style={{ padding: '10px 12px' }}>
                              <div style={{
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 12,
                              }}>
                                <div style={{ flex: 1, minWidth: 0 }}>
                                  <div style={{ fontSize: 13, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>{t('models.global_discount_title', '全站折扣')}</div>
                                  <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                    {t('models.global_discount_desc', '全站统一折扣，受 API 限价保底')}
                                  </div>
                                  {isInvalidZero && (
                                    <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                      {t('models.err_global_positive_short', '全站折扣倍率必须大于 0（免费请在下方高级设置中配置）')}
                                    </div>
                                  )}
                                  {belowSiteFloor && (
                                    <div style={{ marginTop: 4 }}>
                                      <div style={{ fontSize: 11.5, color: '#ff4d4f', marginBottom: 2 }}>
                                        {t('models.err_global_below_floor_inline', { global: globalNum, floor: siteDiscount, defaultValue: `全站折扣 ${globalNum} 低于API折扣限价 ${siteDiscount}，设置后将被限价覆盖` })}
                                      </div>
                                      <Button
                                        type="link"
                                        size="small"
                                        style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                        onClick={() => {
                                          form.setFieldValue('site_discount', globalNum);
                                          form.validateFields(['site_discount', 'global_discount']).catch(() => {});
                                        }}
                                      >
                                        {t('models.sync_site_discount_btn', { val: globalNum, defaultValue: `👉 点击将「API折扣限价」同步设为 ${globalNum}` })}
                                      </Button>
                                    </div>
                                  )}
                                </div>
                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                  {enabled && (
                                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                      <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                      <Form.Item
                                        name="global_discount"
                                        initialValue={1.0}
                                        noStyle
                                        dependencies={['site_discount', 'site_discount_enabled']}
                                        rules={[{
                                          validator: (_: any, value: number) => {
                                            const isEmpty = value == null || (value as unknown) === '';
                                            const num = isEmpty ? 1.0 : Number(value);
                                            if (!isEmpty && (!Number.isFinite(num) || num <= 0)) {
                                              return Promise.reject(t('models.err_global_positive', '全站折扣倍率必须大于 0（不填代表跟随计费规则原价；免费请在下方高级设置中配置）'));
                                            }
                                            if (siteEnabled && num < siteDiscount) {
                                              return Promise.reject(t('models.err_global_below_floor', { global: num, floor: siteDiscount, defaultValue: `全站折扣 ${num} 低于API折扣限价 ${siteDiscount}，设置后将被限价覆盖，请调整` }));
                                            }
                                            return Promise.resolve();
                                          },
                                        }]}
                                      >
                                        <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder="1.000" />
                                      </Form.Item>
                                    </div>
                                  )}
                                  <Form.Item name="global_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                    <Switch
                                      checkedChildren={t('redemptions.switch_on', '开启')}
                                      unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                      onChange={(checked) => {
                                        if (!checked) {
                                          form.setFieldValue('cache_read_global_discount_enabled', false);
                                        }
                                      }}
                                    />
                                  </Form.Item>
                                </div>
                              </div>
                              {showCacheRead && (
                                <div style={{
                                  marginTop: 8,
                                  paddingTop: 8,
                                  borderTop: isLight ? '1px dashed #ececee' : '1px dashed rgba(255,255,255,0.08)',
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  gap: 12,
                                }}>
                                  <div style={{ flex: 1, minWidth: 0 }}>
                                    <div style={{ fontSize: 12, fontWeight: 500, lineHeight: '18px', color: 'var(--text)', display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                      <span>{t('models.cache_read_global_title', '缓存读取全站折扣')}</span>
                                      <Tag color={cacheGlobalEnabled ? 'cyan' : 'default'} variant="filled" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                        {cacheGlobalEnabled
                                          ? t('models.cache_read_custom_tag', '单独设置')
                                          : t('models.cache_read_follow_global_tag', '跟随全站折扣')}
                                      </Tag>
                                    </div>
                                    <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                      {cacheGlobalEnabled
                                        ? t('models.cache_read_global_desc', '仅作用于缓存读取计费项的全站统一倍率，受生效缓存读取 API 限价保底')
                                        : t('models.cache_read_global_follow_desc', {
                                          rate: formatRate(globalNum),
                                          defaultValue: `默认跟随上方全站折扣（当前 ${formatRate(globalNum)}），单独开启后可独立设置`,
                                        })}
                                    </div>
                                    {isCacheInvalidZero && (
                                      <div style={{ fontSize: 11.5, color: '#ff4d4f', marginTop: 3 }}>
                                        {t('models.err_cache_read_global_positive', '缓存读取全站折扣倍率必须大于 0')}
                                      </div>
                                    )}
                                    {cacheBelowSiteFloor && (
                                      <div style={{ marginTop: 4 }}>
                                        <div style={{ fontSize: 11.5, color: '#ff4d4f', marginBottom: 2 }}>
                                          {t('models.err_cache_read_global_below_floor', {
                                            global: formatRate(cacheGlobalNum),
                                            floor: formatRate(effCacheSiteFloor),
                                            defaultValue: `缓存读取全站折扣 ${formatRate(cacheGlobalNum)} 低于${cacheSiteEnabled ? '缓存读取 API 限价' : 'API 折扣限价'} ${formatRate(effCacheSiteFloor)}`,
                                          })}
                                        </div>
                                        <Button
                                          type="link"
                                          size="small"
                                          style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                          onClick={() => {
                                            form.setFieldsValue({
                                              cache_read_site_discount_enabled: true,
                                              cache_read_site_discount: cacheGlobalNum,
                                            });
                                            form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                          }}
                                        >
                                          {cacheSiteEnabled
                                            ? t('models.sync_cache_read_site_btn', {
                                              val: formatRate(cacheGlobalNum),
                                              defaultValue: `👉 点击将「缓存读取 API 限价」同步设为 ${formatRate(cacheGlobalNum)}`,
                                            })
                                            : t('models.enable_and_sync_cache_read_site_btn', {
                                              val: formatRate(cacheGlobalNum),
                                              defaultValue: `👉 点击开启「缓存读取 API 限价」并同步设为 ${formatRate(cacheGlobalNum)}`,
                                            })}
                                        </Button>
                                      </div>
                                    )}
                                    {followGlobalClampedByCacheFloor && (
                                      <div style={{ marginTop: 4 }}>
                                        <div style={{ fontSize: 11, color: '#fa8c16', marginBottom: 2 }}>
                                          {t('models.warn_cache_read_follow_clamped', {
                                            global: formatRate(globalNum),
                                            floor: formatRate(cacheSiteDiscount),
                                            defaultValue: `提示：当前缓存读取全站折扣跟随全站折扣 ${formatRate(globalNum)}，低于已开启的缓存读取 API 限价 ${formatRate(cacheSiteDiscount)}，实际生效将按 ${formatRate(cacheSiteDiscount)} 保底`,
                                          })}
                                        </div>
                                        <Button
                                          type="link"
                                          size="small"
                                          style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                          onClick={() => {
                                            form.setFieldsValue({
                                              cache_read_global_discount_enabled: true,
                                              cache_read_global_discount: cacheSiteDiscount,
                                            });
                                            form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                          }}
                                        >
                                          {t('models.enable_and_sync_cache_read_global_btn', {
                                            val: formatRate(cacheSiteDiscount),
                                            defaultValue: `👉 点击开启「缓存读取全站折扣」并设为 ${formatRate(cacheSiteDiscount)}`,
                                          })}
                                        </Button>
                                      </div>
                                    )}
                                    {cacheGlobalEnabled && !cacheBelowSiteFloor && !isCacheInvalidZero && globalNum > 1 + 1e-6 && cacheGlobalNum < globalNum - 1e-6 && (
                                      <div style={{ marginTop: 4 }}>
                                        <div style={{ fontSize: 11, color: '#fa8c16', marginBottom: 2 }}>
                                          {t('models.warn_cache_read_global_below_fx', {
                                            regular: formatRate(globalNum),
                                            cache: formatRate(cacheGlobalNum),
                                            defaultValue: `提示：常规全站倍率高于原价（${formatRate(globalNum)}），当前缓存读取全站倍率为 ${formatRate(cacheGlobalNum)}；若为跨币种汇率或整体加价，建议同步调整`,
                                          })}
                                        </div>
                                        <Button
                                          type="link"
                                          size="small"
                                          style={{ padding: 0, height: 'auto', fontSize: 11.5 }}
                                          onClick={() => {
                                            form.setFieldValue('cache_read_global_discount', globalNum);
                                            form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                          }}
                                        >
                                          {t('models.sync_cache_read_to_global_btn', {
                                            val: formatRate(globalNum),
                                            defaultValue: `👉 点击同步设为 ${formatRate(globalNum)}`,
                                          })}
                                        </Button>
                                      </div>
                                    )}
                                  </div>
                                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                                    {cacheGlobalEnabled && (
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                                        <span style={{ fontSize: 12, color: 'var(--text-secondary, #8c8c8c)' }}>{t('forward_rules.res_col_mul', '倍率')}</span>
                                        <Form.Item
                                          name="cache_read_global_discount"
                                          initialValue={1.0}
                                          noStyle
                                          dependencies={['site_discount', 'site_discount_enabled', 'cache_read_site_discount', 'cache_read_site_discount_enabled']}
                                          rules={[{
                                            validator: (_: any, value: number) => {
                                              if (!form.getFieldValue('cache_read_global_discount_enabled')) return Promise.resolve();
                                              const isEmpty = value == null || (value as unknown) === '';
                                              const num = isEmpty ? globalNum : Number(value);
                                              if (!isEmpty && (!Number.isFinite(num) || num <= 0)) {
                                                return Promise.reject(t('models.err_cache_read_global_positive', '缓存读取全站折扣倍率必须大于 0'));
                                              }
                                              if (siteEnabled && num < effCacheSiteFloor - 1e-9) {
                                                return Promise.reject(t('models.err_cache_read_global_below_floor', {
                                                  global: formatRate(num),
                                                  floor: formatRate(effCacheSiteFloor),
                                                  defaultValue: `缓存读取全站折扣 ${formatRate(num)} 低于${cacheSiteEnabled ? '缓存读取 API 限价' : 'API 折扣限价'} ${formatRate(effCacheSiteFloor)}`,
                                                }));
                                              }
                                              return Promise.resolve();
                                            },
                                          }]}
                                        >
                                          <InputNumber style={{ width: 96 }} precision={3} step={0.1} min={0} placeholder={globalNum.toFixed(3)} />
                                        </Form.Item>
                                      </div>
                                    )}
                                    <Form.Item name="cache_read_global_discount_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                      <Switch
                                        size="small"
                                        checkedChildren={t('redemptions.switch_on', '开启')}
                                        unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                        onChange={(checked) => {
                                          if (checked) {
                                            form.setFieldValue('cache_read_global_discount', globalNum);
                                          }
                                          form.validateFields(['cache_read_site_discount', 'cache_read_global_discount']).catch(() => {});
                                        }}
                                      />
                                    </Form.Item>
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        }}
                      </Form.Item>
                    </div>

                    <DiscountScheduleEditor
                      isLight={isLight}
                      operationTz={operationTz}
                      adminTz={adminTz}
                      allBillingRules={allBillingRules}
                    />

                    {/* 聊天模型专属：缓存命中控制（仅运营模型可用，默认关） */}
                    {editingModel?.library_kind !== 'catalog' && (
                      <Form.Item
                        noStyle
                        shouldUpdate={(prev: any, cur: any) =>
                          prev.type_id !== cur.type_id
                          || prev.cache_hit_enabled !== cur.cache_hit_enabled
                          || prev.cache_hit_mode !== cur.cache_hit_mode
                        }
                      >
                        {({ getFieldValue }: any) => {
                          const curTypeName = allTypes.find((item) => item.id === getFieldValue('type_id'))?.name || '';
                          if (!curTypeName.includes('聊天')) return null;
                          const cacheOn = Boolean(getFieldValue('cache_hit_enabled'));
                          const cacheMode = getFieldValue('cache_hit_mode') === 'range' ? 'range' : 'fixed';
                          return (
                            <div style={{
                              marginTop: 12,
                              marginBottom: 12,
                              borderRadius: 8,
                              border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)',
                              background: isLight ? '#fff' : 'rgba(255,255,255,0.02)',
                              overflow: 'hidden',
                            }}>
                              <div style={{
                                padding: '10px 12px',
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'space-between',
                                gap: 12,
                                borderBottom: cacheOn
                                  ? (isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.06)')
                                  : undefined,
                              }}>
                                <div style={{ flex: 1, minWidth: 0 }}>
                                  <div style={{ fontSize: 13, fontWeight: 600, lineHeight: '20px', color: 'var(--text)' }}>
                                    {t('models.cache_hit_control_title', '缓存命中控制')}
                                  </div>
                                  <div style={{ fontSize: 11.5, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.35, marginTop: 2 }}>
                                    {t('models.cache_hit_control_desc', '开启后读缓超上限按上限计，差额按普通输入计费；写缓不变，总 Token 不变，管理端可见真实读缓')}
                                  </div>
                                </div>
                                <Form.Item name="cache_hit_enabled" htmlFor={undefined} valuePropName="checked" initialValue={false} noStyle>
                                  <Switch checkedChildren={t('redemptions.switch_on', '开启')} unCheckedChildren={t('redemptions.switch_off', '关闭')} />
                                </Form.Item>
                              </div>
                              {cacheOn && (
                                <div style={{ padding: '10px 12px' }}>
                                  <Form.Item
                                    name="cache_hit_mode"
                                    initialValue="fixed"
                                    style={{ marginBottom: 10 }}
                                  >
                                    <Segmented
                                      block
                                      size="small"
                                      options={[
                                        { label: t('models.cache_hit_mode_fixed', '固定上限'), value: 'fixed' },
                                        { label: t('models.cache_hit_mode_range', '区间动态随机'), value: 'range' },
                                      ]}
                                    />
                                  </Form.Item>
                                  {cacheMode === 'range' ? (
                                    <div key="range">
                                      <div style={{ marginBottom: 10 }}>
                                        <div style={{ fontSize: 12.5, marginBottom: 4, color: 'var(--text)' }}>
                                          {t('models.cache_read_range_pct', '缓存读取上限区间 (%)')}
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                                          <Form.Item
                                            name="cache_read_min_pct"
                                            style={{ flex: 1, marginBottom: 0 }}
                                            rules={[{ required: true, message: t('models.cache_read_min_pct_required', '请填写缓存读取下限') }]}
                                          >
                                            <InputNumber style={{ width: '100%' }} min={0} max={100} precision={2} placeholder="40" suffix="%" />
                                          </Form.Item>
                                          <span style={{ lineHeight: '32px', color: 'var(--text-secondary, #8c8c8c)', userSelect: 'none' }}>~</span>
                                          <Form.Item
                                            name="cache_read_range_max_pct"
                                            dependencies={['cache_read_min_pct']}
                                            style={{ flex: 1, marginBottom: 0 }}
                                            rules={[
                                              { required: true, message: t('models.cache_read_max_pct_required', '请填写缓存读取上限') },
                                              {
                                                validator: async (_rule: unknown, value: number | null | undefined) => {
                                                  const minVal = getFieldValue('cache_read_min_pct');
                                                  if (value != null && minVal != null && value <= minVal) {
                                                    throw new Error(t('models.cache_read_max_gt_min', '缓存读取上限须大于下限'));
                                                  }
                                                },
                                              },
                                            ]}
                                          >
                                            <InputNumber style={{ width: '100%' }} min={0} max={100} precision={2} placeholder="50" suffix="%" />
                                          </Form.Item>
                                        </div>
                                      </div>
                                      <div style={{ marginBottom: 4 }}>
                                        <div style={{ fontSize: 12.5, marginBottom: 4, color: 'var(--text)' }}>
                                          {t('models.cache_refresh_calls', '随机刷新周期（调用次数）')}
                                        </div>
                                        <div style={{ display: 'flex', alignItems: 'flex-start', gap: 8 }}>
                                          <span style={{ lineHeight: '32px', fontSize: 12, color: 'var(--text-secondary, #8c8c8c)', whiteSpace: 'nowrap' }}>
                                            {t('models.cache_refresh_every', '每')}
                                          </span>
                                          <Form.Item
                                            name="cache_refresh_min_calls"
                                            initialValue={DEFAULT_CACHE_REFRESH_MIN_CALLS}
                                            style={{ flex: 1, marginBottom: 0 }}
                                            rules={[{ required: true, message: t('models.cache_refresh_min_required', '请填写随机刷新最小调用次数') }]}
                                          >
                                            <InputNumber style={{ width: '100%' }} min={1} max={100000} precision={0} placeholder="20" />
                                          </Form.Item>
                                          <span style={{ lineHeight: '32px', color: 'var(--text-secondary, #8c8c8c)', userSelect: 'none' }}>~</span>
                                          <Form.Item
                                            name="cache_refresh_max_calls"
                                            initialValue={DEFAULT_CACHE_REFRESH_MAX_CALLS}
                                            dependencies={['cache_refresh_min_calls']}
                                            style={{ flex: 1, marginBottom: 0 }}
                                            rules={[
                                              { required: true, message: t('models.cache_refresh_max_required', '请填写随机刷新最大调用次数') },
                                              {
                                                validator: async (_rule: unknown, value: number | null | undefined) => {
                                                  const minCalls = getFieldValue('cache_refresh_min_calls');
                                                  if (value != null && minCalls != null && value < minCalls) {
                                                    throw new Error(t('models.cache_refresh_max_gte_min', '随机刷新最大次数不能小于最小次数'));
                                                  }
                                                },
                                              },
                                            ]}
                                          >
                                            <InputNumber style={{ width: '100%' }} min={1} max={100000} precision={0} placeholder="30" />
                                          </Form.Item>
                                          <span style={{ lineHeight: '32px', fontSize: 12, color: 'var(--text-secondary, #8c8c8c)', whiteSpace: 'nowrap' }}>
                                            {t('models.cache_refresh_unit', '次随机一次')}
                                          </span>
                                        </div>
                                        <div style={{ fontSize: 11, color: 'var(--text-secondary, #8c8c8c)', lineHeight: 1.4, marginTop: 6 }}>
                                          {t('models.cache_read_range_pct_tip', '在区间内随机抽取上限并保持固定，每达到随机调用次数后重新抽取；未超上限不处理，只降不升')}
                                        </div>
                                      </div>
                                    </div>
                                  ) : (
                                    <div key="fixed">
                                      <Form.Item
                                        name="cache_read_max_pct"
                                        label={t('models.cache_read_max_pct', '缓存读取上限 (%)')}
                                        style={{ marginBottom: 4 }}
                                        rules={[{ required: true, message: t('models.cache_read_max_pct_required', '请填写缓存读取上限') }]}
                                        extra={<span style={{ fontSize: 11 }}>{t('models.cache_read_max_pct_tip', '未超上限不处理，只降不升')}</span>}
                                      >
                                        <InputNumber style={{ width: '100%' }} min={0} max={100} precision={2} placeholder="0 ~ 100" suffix="%" />
                                      </Form.Item>
                                    </div>
                                  )}
                                </div>
                              )}
                            </div>
                          );
                        }}
                      </Form.Item>
                    )}
                    
                  </div>
                </Col>

                {/* 右侧交互选择栏 */}
                <Col xs={24} md={14} xl={14}>
                  <div style={{ padding: '24px', background: isLight ? '#f9fafb' : 'rgba(255,255,255,0.02)', borderRadius: 8, height: 'calc(100vh - 220px)', overflowY: 'auto', border: isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.05)' }}>
                    <Form.Item shouldUpdate noStyle>
                      {() => {
                        if (activeRightPanel === 'provider') {
                          return (
                            <div style={{ animation: 'fadeIn 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                                <Title level={4} style={{ margin: 0 }}>{t('models.select_provider_title', '选择官方服务商')}</Title>
                                <Button type="dashed" size="small" onClick={() => setIsProviderManagerVisible(true)}>{t('models.manage_providers', '管理官方服务商')}</Button>
                              </div>
                              <Row gutter={[6, 6]}>
                                <Col xs={6} sm={4} md={3}>
                                  <div 
                                    onClick={() => {
                                      const nextValues: Record<string, any> = { provider_id: null };
                                      if (!logoManuallyEditedRef.current) {
                                        nextValues.logo = undefined;
                                      }
                                      form.setFieldsValue(nextValues);
                                    }}
                                    style={{ 
                                      aspectRatio: '1 / 1', 
                                      padding: '6px 4px', 
                                      borderRadius: 6, 
                                      cursor: 'pointer', 
                                      border: !form.getFieldValue('provider_id') ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                      background: !form.getFieldValue('provider_id') ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                      display: 'flex', 
                                      flexDirection: 'column', 
                                      alignItems: 'center', 
                                      justifyContent: 'center', 
                                      gap: 4, 
                                      transition: 'all 0.2s' 
                                    }}
                                  >
                                    <CloseOutlined style={{ fontSize: 16, color: 'var(--text-secondary)' }} />
                                    <span style={{ fontWeight: !form.getFieldValue('provider_id') ? 600 : 400, fontSize: 11, color: 'var(--text-secondary)', textAlign: 'center' }}>{t('models.clear_selection', '清除选择')}</span>
                                  </div>
                                </Col>
                                {allProviders.map(p => {
                                  const selected = form.getFieldValue('provider_id') === p.id;
                                  return (
                                    <Col xs={6} sm={4} md={3} key={p.id}>
                                      <div 
                                        onClick={() => {
                                          const nextValues: Record<string, any> = { provider_id: p.id };
                                          if (!logoManuallyEditedRef.current) {
                                            nextValues.logo = p.logo || undefined;
                                          }
                                          form.setFieldsValue(nextValues);
                                        }}
                                        style={{ 
                                          aspectRatio: '1 / 1', 
                                          padding: '6px 4px', 
                                          borderRadius: 6, 
                                          cursor: 'pointer', 
                                          border: selected ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                          background: selected ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                          display: 'flex', 
                                          flexDirection: 'column', 
                                          alignItems: 'center', 
                                          justifyContent: 'center', 
                                          gap: 4, 
                                          transition: 'all 0.2s' 
                                        }}
                                      >
                                        {p.logo ? (
                                          <SmartSvgIcon src={`/assets/icons/lobe/${p.logo}.svg`} alt="" style={{ width: 20, height: 20, flexShrink: 0, objectFit: 'contain' }} onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                                        ) : (
                                          <div style={{ width: 20, height: 20, borderRadius: 4, flexShrink: 0, background: 'rgba(128,128,128,0.15)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 11, fontWeight: 600 }}>{(p.name_en || p.name).charAt(0)}</div>
                                        )}
                                        <span style={{ fontWeight: selected ? 600 : 400, fontSize: 11.5, textAlign: 'center', width: '100%', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{(isEn && p.name_en) ? p.name_en : p.name}</span>
                                      </div>
                                    </Col>
                                  );
                                })}
                              </Row>
                            </div>
                          );
                        }


                        if (activeRightPanel === 'api_provider') {
                          return (
                            <div style={{ animation: 'fadeIn 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                                <Title level={4} style={{ margin: 0 }}>{t('models.select_api_provider_title', '选择API服务商')}</Title>
                                <Button type="dashed" size="small" onClick={() => setIsApiProviderManagerVisible(true)}>{t('models.manage_api_providers', '管理API服务商')}</Button>
                              </div>
                              <Row gutter={[6, 6]}>
                                <Col xs={6} sm={4} md={3}>
                                  <div
                                    onClick={() => form.setFieldsValue({ api_provider_id: null })}
                                    style={{ 
                                      aspectRatio: '1 / 1', 
                                      padding: '6px 4px', 
                                      borderRadius: 6, 
                                      cursor: 'pointer', 
                                      border: form.getFieldValue('api_provider_id') === null ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                      background: form.getFieldValue('api_provider_id') === null ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                      display: 'flex', 
                                      flexDirection: 'column', 
                                      alignItems: 'center', 
                                      justifyContent: 'center', 
                                      gap: 4, 
                                      transition: 'all 0.2s' 
                                    }}
                                  >
                                    <CloseOutlined style={{ fontSize: 16, color: 'var(--text-secondary)' }} />
                                    <span style={{ fontSize: 11, fontWeight: form.getFieldValue('api_provider_id') === null ? 600 : 400, color: 'var(--text-secondary)', textAlign: 'center' }}>{t('models.clear_selection', '清除选择')}</span>
                                  </div>
                                </Col>
                                {allApiProviders.map(p => {
                                  const selected = form.getFieldValue('api_provider_id') === p.id;
                                  return (
                                    <Col xs={6} sm={4} md={3} key={p.id}>
                                      <div
                                        onClick={() => form.setFieldsValue({ api_provider_id: p.id })}
                                        style={{ 
                                          aspectRatio: '1 / 1', 
                                          padding: '6px 4px', 
                                          borderRadius: 6, 
                                          cursor: 'pointer', 
                                          border: selected ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                          background: selected ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                          display: 'flex', 
                                          flexDirection: 'column', 
                                          alignItems: 'center', 
                                          justifyContent: 'center', 
                                          gap: 4, 
                                          transition: 'all 0.2s' 
                                        }}
                                      >
                                        {p.logo ? (
                                          <SmartSvgIcon src={`/assets/icons/lobe/${p.logo}.svg`} alt="" style={{ width: 20, height: 20, flexShrink: 0, objectFit: 'contain' }} onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                                        ) : (
                                          <div style={{ width: 20, height: 20, borderRadius: 4, flexShrink: 0, background: 'rgba(128,128,128,0.15)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 11, fontWeight: 600 }}>{(p.name_en || p.name).charAt(0)}</div>
                                        )}
                                        <div style={{ fontSize: 11.5, fontWeight: selected ? 600 : 400, textAlign: 'center', width: '100%', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                          {isEn && p.name_en ? p.name_en : p.name}
                                        </div>
                                      </div>
                                    </Col>
                                  );
                                })}
                              </Row>
                            </div>
                          );
                        }

                        if (activeRightPanel === 'type') {
                          return (
                            <div style={{ animation: 'fadeIn 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                                <Title level={4} style={{ margin: 0 }}>{t('models.select_type_title', '选择模型类型')}</Title>
                                <Button type="dashed" size="small" onClick={() => setIsTypeManagerVisible(true)}>{t('models.manage_types', '管理类型')}</Button>
                              </div>
                              <Row gutter={[6, 6]}>
                                {allTypes.map(t => {
                                  const selected = form.getFieldValue('type_id') === t.id;
                                  const sysIcon = renderTypeSystemIcon(t.name_en || t.name, 18);
                                  return (
                                    <Col xs={6} sm={4} md={3} key={t.id}>
                                      <div 
                                        onClick={() => {
                                          if (form.getFieldValue('type_id') !== t.id) {
                                            form.setFieldsValue({ type_id: t.id, feature_attributes: [] });
                                          }
                                        }}
                                        style={{ 
                                          aspectRatio: '1 / 1', 
                                          padding: '6px 4px', 
                                          borderRadius: 6, 
                                          cursor: 'pointer', 
                                          border: selected ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                          background: selected ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                          display: 'flex', 
                                          flexDirection: 'column', 
                                          alignItems: 'center', 
                                          justifyContent: 'center', 
                                          gap: 4, 
                                          transition: 'all 0.2s' 
                                        }}
                                      >
                                        {sysIcon ? (
                                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', width: 20, height: 20, color: selected ? '#1677ff' : (isLight ? 'rgba(0,0,0,0.7)' : 'rgba(255,255,255,0.8)') }}>
                                            {sysIcon}
                                          </div>
                                        ) : t.logo ? (
                                          <SmartSvgIcon src={`/assets/icons/lobe/${t.logo}.svg`} alt="" style={{ width: 20, height: 20, flexShrink: 0, objectFit: 'contain' }} onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />
                                        ) : (
                                          <div style={{ width: 20, height: 20, borderRadius: 4, flexShrink: 0, background: 'rgba(128,128,128,0.15)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 11, fontWeight: 600 }}>{(t.name_en || t.name).charAt(0)}</div>
                                        )}
                                        <span style={{ fontWeight: selected ? 600 : 400, fontSize: 11.5, textAlign: 'center', width: '100%', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{(isEn && t.name_en) ? t.name_en : t.name}</span>
                                      </div>
                                    </Col>
                                  );
                                })}
                              </Row>

                              {/* 二级功能属性选择 */}
                              <Form.Item noStyle shouldUpdate={(prev, cur) => prev.type_id !== cur.type_id}>
                                {({ getFieldValue }) => {
                                  const typeId = getFieldValue('type_id');
                                  if (!typeId) return null; // 只有选择了类型才显示

                                  const typeObj = allTypes.find(t => t.id === typeId);
                                  let values: string[] = [];
                                  
                                  if (typeObj && typeObj.default_features) {
                                    try {
                                      const defaultFeatures = JSON.parse(typeObj.default_features);
                                      if (Array.isArray(defaultFeatures)) {
                                        values = defaultFeatures.filter((v) => typeof v === 'string');
                                      }
                                    } catch (e) {
                                      console.error("Failed to parse default_features:", e);
                                    }
                                  }
                                  const list = (typeObj?.name || '').includes('图片')
                                    ? imageFeatureOptions(values)
                                    : featureKindFromTypeName(typeObj?.name) === 'media_tool'
                                      ? Array.from(new Set([...values, ...MEDIA_TOOL_ATTRS]))
                                      : values;
                                  const options = list.map(v => ({ label: v, value: v }));
                                  return (
                                    <div style={{ marginTop: 24, padding: '16px', background: isLight ? '#fff' : 'rgba(255,255,255,0.02)', borderRadius: 8, border: isLight ? '1px solid #e5e4e7' : '1px solid #303030' }}>
                                      <div style={{ marginBottom: 12, display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                                        <Text strong>{t('models.sub_features_select_title', '二级功能属性选择')}</Text>
                                        <Text type="secondary" style={{ fontSize: 12 }}>{t('models.sub_features_custom_hint', '支持自定义输入添加')}</Text>
                                      </div>
                                      <Form.Item name="feature_attributes" style={{ marginBottom: 0 }}>
                                        <FeatureTagsSelect options={options.map(o => o.value)} />
                                      </Form.Item>
                                    </div>
                                  );
                                }}
                              </Form.Item>

                            </div>
                          );
                        }

                        if (activeRightPanel === 'billing_rule') {
                          const filteredBillingRules = allBillingRules.filter(b => {
                            const matchType = billingTypeFilter === 'all' || b.billing_type === billingTypeFilter;
                            const matchRule = billingTypeFilter === 'all' || billingRuleFilter === 'all'
                              || (billingRuleFilter === 'claude' ? isClaudeRule(b) : (billingRuleFilter === 'standard' ? (b.billing_rule === 'standard' && !isClaudeRule(b)) : b.billing_rule === billingRuleFilter));
                            const matchKeyword = !billingSearchKeyword || b.name.toLowerCase().includes(billingSearchKeyword.toLowerCase());
                            return matchType && matchRule && matchKeyword;
                          });

                          return (
                            <div style={{ animation: 'fadeIn 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10, gap: 8, flexWrap: 'wrap' }}>
                                <Title level={4} style={{ margin: 0 }}>{t('models.select_billing_template_title', '选择计费基础定价模板')}</Title>
                                <Input 
                                  placeholder={t('models.search_template_placeholder', '搜索模板名称...')} 
                                  prefix={<SearchOutlined style={{ color: 'var(--text-secondary)' }} />} 
                                  style={{ width: 170 }} 
                                  value={billingSearchKeyword}
                                  onChange={e => setBillingSearchKeyword(e.target.value)}
                                  allowClear
                                />
                              </div>
                              <div style={{ marginBottom: 8 }}>
                                <div style={{ color: 'var(--text-secondary)', fontSize: 12, lineHeight: '18px', marginBottom: 4 }}>
                                  <span style={{ color: '#ff4d4f', marginRight: 3, fontFamily: 'SimSun, sans-serif' }}>*</span>{t('models.billing_type', '计费类型')}
                                </div>
                                <Radio.Group 
                                  value={billingTypeFilter} 
                                  onChange={e => {
                                    setBillingTypeFilter(e.target.value);
                                    setBillingRuleFilter('all');
                                  }} 
                                  buttonStyle="solid"
                                  size="small"
                                >
                                  <Radio.Button value="all" style={{ fontSize: 11.5, paddingInline: 8, height: 22, lineHeight: '20px' }}>{t('common.all', '全部')}</Radio.Button>
                                  <Radio.Button value="tokens" style={{ fontSize: 11.5, paddingInline: 8, height: 22, lineHeight: '20px' }}>{t('models.type_tokens', 'Token计费')}</Radio.Button>
                                  <Radio.Button value="requests" style={{ fontSize: 11.5, paddingInline: 8, height: 22, lineHeight: '20px' }}>{t('models.type_requests', '按次计费')}</Radio.Button>
                                  <Radio.Button value="duration" style={{ fontSize: 11.5, paddingInline: 8, height: 22, lineHeight: '20px' }}>{t('models.type_duration', '时长计费')}</Radio.Button>
                                </Radio.Group>
                              </div>
                              {billingTypeFilter !== 'all' && (
                                <div style={{ marginBottom: 10 }}>
                                  <div style={{ color: 'var(--text-secondary)', fontSize: 12, lineHeight: '18px', marginBottom: 4 }}>
                                    <span style={{ color: '#ff4d4f', marginRight: 3, fontFamily: 'SimSun, sans-serif' }}>*</span>
                                    {billingTypeFilter === 'tokens'
                                      ? t('billing_rules.subrules_tokens_label', 'token计费规则')
                                      : billingTypeFilter === 'requests'
                                        ? t('billing_rules.subrules_requests_label', '按次计费规则')
                                        : t('billing_rules.subrules_duration_label', '时长计费规则')}
                                  </div>
                                  <Radio.Group
                                    value={billingRuleFilter}
                                    onChange={e => setBillingRuleFilter(e.target.value)}
                                    buttonStyle="solid"
                                    size="small"
                                    style={{ display: 'flex', flexWrap: 'wrap', rowGap: 4 }}
                                  >
                                    <Radio.Button value="all" style={{ fontSize: 11.5, paddingInline: 7, height: 22, lineHeight: '20px' }}>{t('common.all', '全部')}</Radio.Button>
                                    {(BILLING_RULE_GUIDE_META[billingTypeFilter] || [])
                                      .filter(item => !item.pluginOnly || allBillingRules.some(b => b.billing_rule === item.value))
                                      .map(item => (
                                        <Radio.Button key={item.value} value={item.value} style={{ fontSize: 11.5, paddingInline: 7, height: 22, lineHeight: '20px' }}>
                                          {getBillingRuleItemLabel(t, item)}
                                        </Radio.Button>
                                      ))}
                                  </Radio.Group>
                                </div>
                              )}
                              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                {filteredBillingRules.length > 0 ? filteredBillingRules.map(b => {
                                  const selected = form.getFieldValue('billing_rule_id') === b.id;
                                  const taxMeta = parseBillingTaxMeta(b.extended_config);
                                  return (
                                    <div 
                                      key={b.id}
                                      onClick={() => form.setFieldsValue({ billing_rule_id: b.id })}
                                      style={{ 
                                        padding: '7px 12px', 
                                        borderRadius: 6, 
                                        cursor: 'pointer', 
                                        border: selected ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                        background: selected ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                        display: 'flex', 
                                        justifyContent: 'space-between', 
                                        alignItems: 'center', 
                                        transition: 'all 0.2s' 
                                      }}
                                    >
                                      <div style={{ display: 'flex', flexDirection: 'column', gap: 4, flex: 1, overflow: 'hidden' }}>
                                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                          <span style={{ fontWeight: selected ? 600 : 500, fontSize: 13.5, color: selected ? '#1677ff' : 'inherit' }}>{b.name}</span>
                                          {b.pid && <Tag color="blue" variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '16px' }}>PID: {b.pid}</Tag>}
                                          <Tag color={b.billing_type === 'tokens' ? 'green' : (b.billing_type === 'requests' ? 'orange' : 'purple')} variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '16px' }}>
                                            {b.billing_type === 'tokens' ? t('models.badge_by_token', '按Token') : (b.billing_type === 'requests' ? t('models.badge_by_request', '按次') : t('models.badge_by_duration', '按时长'))}
                                          </Tag>
                                          {taxMeta && (
                                            <Tag color={taxMeta.included ? 'geekblue' : 'gold'} variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '16px' }}>
                                              {taxMeta.label}
                                            </Tag>
                                          )}
                                        </div>
                                        <div style={{ background: isLight ? 'rgba(0,0,0,0.025)' : 'rgba(255,255,255,0.03)', padding: '3px 8px', borderRadius: 4, fontSize: 11.5, lineHeight: '1.4' }}>
                                          <RateDisplay rule={b} currencySymbol={currencySymbol} formatPrice={formatPrice} />
                                        </div>
                                      </div>
                                      <div style={{ 
                                        width: 16, 
                                        height: 16, 
                                        borderRadius: '50%', 
                                        border: selected ? '4.5px solid #1677ff' : (isLight ? '1px solid #d9d9d9' : '1px solid rgba(255,255,255,0.2)'), 
                                        background: selected ? '#fff' : 'transparent', 
                                        transition: 'all 0.2s', 
                                        flexShrink: 0, 
                                        marginLeft: 12 
                                      }} />
                                    </div>
                                  );
                                }) : <Empty description={t('models.no_matching_billing_templates', '未找到匹配的计费模板')} style={{ margin: '40px 0' }} />}
                              </div>
                            </div>
                          );
                        }

                        if (activeRightPanel === 'forward_rules') {
                          const val = form.getFieldValue('forward_rule_ids') || [];
                          const hasPluginRules = allForwardRules.some(r => r.is_system === FORWARD_SOURCE.PLUGIN);
                          const effectiveSourceFilter = !hasPluginRules && forwardRuleSourceFilter === 'plugin' ? 'all' : forwardRuleSourceFilter;
                          const categories = Array.from(new Set(allForwardRules.map(r => r.category).filter(Boolean)));
                          const matchSource = (r: any) => {
                            if (effectiveSourceFilter === 'all') return true;
                            if (effectiveSourceFilter === 'system') return r.is_system === FORWARD_SOURCE.SYSTEM;
                            if (effectiveSourceFilter === 'plugin') return r.is_system === FORWARD_SOURCE.PLUGIN;
                            return !r.is_system || r.is_system === FORWARD_SOURCE.CUSTOM;
                          };

                          const filteredForwardRules = allForwardRules.filter(r => {
                            if (!matchSource(r)) return false;
                            const matchCategory = forwardRuleCategoryFilter === 'all' || r.category === forwardRuleCategoryFilter;
                            if (!matchCategory) return false;
                            if (!forwardRuleSearchKeyword) return true;
                            const keyword = forwardRuleSearchKeyword.toLowerCase();
                            const pluginLabel = r.plugin_name ? (PLUGIN_FORWARD_META[r.plugin_name]?.label || r.plugin_name).toLowerCase() : '';
                            return (
                              r.name.toLowerCase().includes(keyword) || 
                              (r.eid && String(r.eid).toLowerCase().includes(keyword)) ||
                              (r.category && String(r.category).toLowerCase().includes(keyword)) ||
                              (pluginLabel && pluginLabel.includes(keyword))
                            );
                          });

                          return (
                            <div style={{ animation: 'fadeIn 0.2s' }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10, gap: 8, flexWrap: 'wrap' }}>
                                <Title level={4} style={{ margin: 0 }}>{t('models.mount_forward_rule_label', '挂载转发规则组合')}</Title>
                                <Input 
                                  placeholder={t('models.search_rule_placeholder', '搜索名称或 EID...')} 
                                  prefix={<SearchOutlined style={{ color: 'var(--text-secondary)' }} />} 
                                  style={{ width: 170 }} 
                                  value={forwardRuleSearchKeyword}
                                  onChange={e => setForwardRuleSearchKeyword(e.target.value)}
                                  allowClear
                                />
                              </div>
                              <div style={{ marginBottom: 8, display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                                <span style={{ color: 'var(--text-secondary)', fontSize: 13, flexShrink: 0 }}>
                                  {t('forward_rules.filter_source_label', '来源类型')}
                                </span>
                                <Radio.Group
                                  value={effectiveSourceFilter}
                                  onChange={e => setForwardRuleSourceFilter(e.target.value)}
                                  buttonStyle="solid"
                                  size="small"
                                >
                                  <Radio.Button value="all">{t('common.all', '全部')}</Radio.Button>
                                  <Radio.Button value="system">{t('forward_rules.source_system', '系统内置')}</Radio.Button>
                                  <Radio.Button value="custom">{t('forward_rules.source_custom', '自定义')}</Radio.Button>
                                  {hasPluginRules && (
                                    <Radio.Button value="plugin">{t('forward_rules.source_plugin', '插件内置')}</Radio.Button>
                                  )}
                                </Radio.Group>
                              </div>
                              {categories.length > 0 && (
                                <div style={{ marginBottom: 12, display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                                  <span style={{ color: 'var(--text-secondary)', fontSize: 13, flexShrink: 0 }}>
                                    {t('forward_rules.col_category', '所属分类')}
                                  </span>
                                  <Radio.Group 
                                    value={forwardRuleCategoryFilter} 
                                    onChange={e => setForwardRuleCategoryFilter(e.target.value)} 
                                    buttonStyle="solid"
                                    size="small"
                                  >
                                    <Radio.Button value="all">{t('common.all', '全部')}</Radio.Button>
                                    {categories.map(cat => (
                                       <Radio.Button key={String(cat)} value={String(cat)}>{translateForwardCategory(String(cat))}</Radio.Button>
                                    ))}
                                  </Radio.Group>
                                </div>
                              )}
                              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                {filteredForwardRules.length > 0 ? filteredForwardRules.map(r => {
                                  const isSelected = val.includes(r.id);
                                  const pluginLabel = r.is_system === FORWARD_SOURCE.PLUGIN
                                    ? (PLUGIN_FORWARD_META[r.plugin_name || '']?.label || r.plugin_name || t('forward_rules.source_plugin', '插件内置'))
                                    : null;
                                  return (
                                    <div 
                                      key={r.id}
                                      onClick={() => {
                                        if (isEditingTkeapiForwardLocked) return;
                                        form.setFieldsValue({ forward_rule_ids: [r.id] });
                                      }}
                                      style={{ 
                                        padding: '6px 12px', 
                                        borderRadius: 6, 
                                        cursor: isEditingTkeapiForwardLocked ? 'not-allowed' : 'pointer', 
                                        opacity: isEditingTkeapiForwardLocked && !isSelected ? 0.55 : 1,
                                        border: isSelected ? '1.5px solid #1677ff' : (isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)'), 
                                        background: isSelected ? (isLight ? '#e6f4ff' : 'rgba(22,119,255,0.15)') : (isLight ? '#fff' : 'rgba(255,255,255,0.03)'), 
                                        display: 'flex', 
                                        justifyContent: 'space-between', 
                                        alignItems: 'center', 
                                        minHeight: 36,
                                        transition: 'all 0.2s' 
                                      }}
                                    >
                                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden', flex: 1, marginRight: 12 }}>
                                        {r.eid && (
                                          <Tag color="blue" variant="filled" style={{ margin: 0, fontSize: 11, padding: '0 5px', lineHeight: '18px', flexShrink: 0 }}>
                                            EID: {r.eid}
                                          </Tag>
                                        )}
                                        {r.is_system === FORWARD_SOURCE.SYSTEM ? (
                                          <Tag color="geekblue" variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 5px', lineHeight: '18px', flexShrink: 0 }}>
                                            {t('forward_rules.source_system', '系统内置')}
                                          </Tag>
                                        ) : r.is_system === FORWARD_SOURCE.PLUGIN ? (
                                          <Tag color="cyan" variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 5px', lineHeight: '18px', flexShrink: 0 }}>
                                            {pluginLabel}
                                          </Tag>
                                        ) : (
                                          <Tag variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 5px', lineHeight: '18px', flexShrink: 0 }}>
                                            {t('forward_rules.source_custom', '自定义')}
                                          </Tag>
                                        )}
                                        {r.category && (
                                          <Tag color="purple" variant="filled" style={{ margin: 0, fontSize: 10, padding: '0 5px', lineHeight: '18px', flexShrink: 0 }}>
                                            {translateForwardCategory(r.category)}
                                          </Tag>
                                        )}
                                        <span style={{ fontWeight: isSelected ? 600 : 500, fontSize: 13.5, color: isSelected ? '#1677ff' : 'inherit', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                                          {r.name}
                                        </span>
                                      </div>
                                      <div style={{ 
                                        width: 16, 
                                        height: 16, 
                                        borderRadius: '50%', 
                                        border: isSelected ? '4.5px solid #1677ff' : (isLight ? '1px solid #d9d9d9' : '1px solid rgba(255,255,255,0.2)'), 
                                        background: isSelected ? '#fff' : 'transparent', 
                                        transition: 'all 0.2s', 
                                        flexShrink: 0 
                                      }} />
                                    </div>
                                  );
                                }) : <Empty description={t('models.no_matching_forward_rules', '未找到匹配的转发规则')} style={{ margin: '40px 0' }} />}
                              </div>
                            </div>
                          );
                        }


                        return (
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: 'var(--text-secondary)' }}>
                            <Space direction="vertical" align="center" size={16}>
                              <div style={{ fontSize: 48, opacity: 0.2 }}>👈</div>
                              <span>{t('models.right_panel_placeholder', '请在左侧点击配置项，以在此处查看更多选项')}</span>
                            </Space>
                          </div>
                        );
                      }}
                    </Form.Item>
                  </div>
                </Col>
              </Row>
            </Form>
          </div>
      </div>
      )}

      <BatchDiscountModal
        open={batchDiscountOpen}
        isLight={isLight}
        loading={batchLoading}
        selectedModels={getSelectedModels()}
        isCacheReadModel={(m) => isChatCacheReadModel(m.type_id, m.billing_rule_id)}
        onCancel={() => setBatchDiscountOpen(false)}
        onSubmit={handleBatchApplyDiscounts}
      />

      <Modal
        title={t('models.copy_model')}
        open={!!copyTarget}
        onCancel={() => setCopyTarget(null)}
        onOk={handleCopy}
        confirmLoading={copying}
        okText={t('common.confirm')}
        cancelText={t('common.cancel')}
        destroyOnHidden
        centered
        width={460}
      >
        <div style={{ padding: '8px 0' }}>
          <Text type="secondary">{t('models.copy_hint')}</Text>
          <Input
            style={{ marginTop: 12 }}
            value={copyName}
            onChange={(e) => setCopyName(e.target.value)}
            placeholder={copyTarget?.name}
            onPressEnter={handleCopy}
          />
        </div>
      </Modal>

      <ClassificationManager
        type="api_provider"
        visible={isApiProviderManagerVisible}
        onClose={() => setIsApiProviderManagerVisible(false)}
        onUpdate={() => {
          fetchAllClassifications();
          fetchClassificationsStats();
        }}
      />

      <ClassificationManager
        type="provider"
        visible={isProviderManagerVisible}
        onClose={() => setIsProviderManagerVisible(false)}
        onUpdate={() => {
          fetchAllClassifications();
          fetchClassificationsStats();
        }}
      />
      
      <ClassificationManager
        type="type"
        visible={isTypeManagerVisible}
        onClose={() => setIsTypeManagerVisible(false)}
        onUpdate={() => {
          fetchAllClassifications();
          fetchClassificationsStats();
        }}
      />
    </Card>
  );
};

export default Models;
