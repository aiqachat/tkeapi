/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Button,
  Grid,
  Input,
  Popconfirm,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
  message,
} from 'antd';
import {
  CodeOutlined,
  CopyOutlined,
  DeleteOutlined,
  EditOutlined,
  PlusOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { useThemeStore } from '../../store/theme';
import MobileCardList, { CardActions, CardRow, MobileCard } from '../../components/MobileCardList';
import { listPagination, useListPager } from '../../components/ListPagination';
import {
  buildCopiedForwardRulePayload,
  CATEGORY_COLOR_MAP,
  type ForwardRule,
  ForwardRuleEditorModal,
  ForwardRuleFilterBar,
  ForwardRuleJsonModal,
  ForwardRuleNameTag,
  sortForwardRulesWithPinned,
  useForwardRuleEnvironment,
  useTranslateForwardCategory,
} from './ForwardRuleEditorModal';

const { Text } = Typography;
const { useBreakpoint } = Grid;

interface PluginForwardRulesPanelProps {
  apiBase: string;
  title: string;
  subtitle?: string;
  extraToolbar?: (ctx: { reload: () => void; items: ForwardRule[] }) => React.ReactNode;
  renderExtraRowActions?: (record: ForwardRule, reload: () => void) => React.ReactNode;
  refreshKey?: number;
  externalPin?: { seq: number; ids?: number[]; names?: string[] };
}

export const PluginForwardRulesPanel: React.FC<PluginForwardRulesPanelProps> = ({
  apiBase,
  title,
  subtitle,
  extraToolbar,
  renderExtraRowActions,
  refreshKey = 0,
  externalPin,
}) => {
  const { t } = useTranslation();
  const translateCategory = useTranslateForwardCategory();
  const navigate = useNavigate();
  const location = useLocation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const screens = useBreakpoint();
  const env = useForwardRuleEnvironment();
  const { page: currentPage, pageSize, setPage: setCurrentPage, onChange } = useListPager();

  const [items, setItems] = useState<ForwardRule[]>([]);
  const [loading, setLoading] = useState(true);
  const [searchQuery, setSearchQuery] = useState('');
  const [categoryFilter, setCategoryFilter] = useState('all');
  const [ruleTypeFilter, setRuleTypeFilter] = useState('all');
  const [pinnedIds, setPinnedIds] = useState<number[]>([]);
  const pendingPinNamesRef = useRef<string[]>([]);
  const [editorOpen, setEditorOpen] = useState(false);
  const [editingItem, setEditingItem] = useState<ForwardRule | null>(null);
  const [jsonPreview, setJsonPreview] = useState<string | null>(null);
  const [copyingId, setCopyingId] = useState<number | null>(null);

  const focusWithPin = useCallback((ids: number[]) => {
    setSearchQuery('');
    setCategoryFilter('all');
    setRuleTypeFilter('all');
    setCurrentPage(1);
    setPinnedIds(ids);
  }, [setCurrentPage]);

  const loadRules = useCallback(async () => {
    setLoading(true);
    try {
      const resp = (await request.get(apiBase)) as unknown as ForwardRule[];
      const list = Array.isArray(resp) ? resp : [];
      setItems(list);
      if (pendingPinNamesRef.current.length > 0) {
        const names = pendingPinNamesRef.current;
        pendingPinNamesRef.current = [];
        const matchedIds = names
          .map((n) => list.find((r) => r.name === n)?.id)
          .filter((id): id is number => typeof id === 'number');
        if (matchedIds.length > 0) {
          setPinnedIds(matchedIds);
        }
      }
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  }, [apiBase]);

  useEffect(() => {
    loadRules();
  }, [loadRules, refreshKey]);

  useEffect(() => {
    const raw = new URLSearchParams(location.search).get('pin');
    const pinId = raw ? Number(raw) : NaN;
    if (Number.isInteger(pinId) && pinId > 0) {
      focusWithPin([pinId]);
      navigate(
        { pathname: location.pathname, search: '', hash: location.hash },
        { replace: true },
      );
    }
  }, [location.search, location.pathname, location.hash, navigate, focusWithPin]);

  useEffect(() => {
    if (!externalPin?.seq) return;
    if (externalPin.ids?.length) {
      pendingPinNamesRef.current = [];
      focusWithPin(externalPin.ids);
    } else if (externalPin.names?.length) {
      pendingPinNamesRef.current = externalPin.names;
      focusWithPin([]);
    }
  }, [externalPin, focusWithPin]);

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, categoryFilter, ruleTypeFilter, setCurrentPage]);

  const pinnedSet = useMemo(() => new Set(pinnedIds), [pinnedIds]);
  const uniqueCategories = env.buildUniqueCategories(items);
  const uniqueTypes = Array.from(new Set(items.map((i) => i.rule_type).filter(Boolean)));

  const filteredItems = useMemo(() => {
    const matched = items.filter((item) => {
      if (searchQuery) {
        const lower = searchQuery.toLowerCase();
        const hit = Boolean(
          item.name?.toLowerCase().includes(lower) ||
          (item.eid && String(item.eid).toLowerCase().includes(lower))
        );
        if (!hit) return false;
      }
      if (categoryFilter !== 'all' && item.category !== categoryFilter) return false;
      if (ruleTypeFilter !== 'all' && item.rule_type !== ruleTypeFilter) return false;
      return true;
    });
    return sortForwardRulesWithPinned(matched, pinnedIds);
  }, [items, searchQuery, categoryFilter, ruleTypeFilter, pinnedIds]);

  const handleToggleActive = async (record: ForwardRule, checked: boolean) => {
    try {
      await request.put(`${apiBase}/${record.id}`, { is_active: checked ? 1 : 0 });
      message.success(t('common.success'));
      loadRules();
    } catch (e) {
      console.error(e);
    }
  };

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`${apiBase}/${id}`);
      message.success(t('common.success'));
      loadRules();
    } catch (e) {
      console.error(e);
    }
  };

  const handleCopy = async (record: ForwardRule) => {
    try {
      setCopyingId(record.id);
      const payload = buildCopiedForwardRulePayload(
        record,
        items,
        t('forward_rules.copy_suffix', '副本'),
      );
      const created = (await request.post(apiBase, payload)) as unknown as ForwardRule;
      message.success(t('forward_rules.copy_plugin_rule_success', '已复制到列表首行'));
      focusWithPin(created?.id ? [created.id] : []);
      loadRules();
    } catch (e) {
      console.error(e);
    } finally {
      setCopyingId(null);
    }
  };

  const paginationConfig = listPagination({ current: currentPage, pageSize, onChange });

  const columns = [
    {
      title: t('forward_rules.col_eid', '转发 (EID)'),
      dataIndex: 'eid',
      key: 'eid',
      width: 110,
      render: (text: string) => <Tag color="blue">{text || '-'}</Tag>,
    },
    {
      title: t('forward_rules.col_name', '规则名称'),
      dataIndex: 'name',
      key: 'name',
      width: 210,
      render: (_: string, record: ForwardRule) => (
        <ForwardRuleNameTag
          name={record.name}
          isNew={pinnedSet.has(record.id)}
          badgeText={t('forward_rules.just_added_badge', '新')}
        />
      ),
    },
    {
      title: t('forward_rules.col_rule_type', '模式/厂商类型'),
      dataIndex: 'rule_type',
      key: 'rule_type',
      width: 130,
      render: (text: string) => <Tag color="purple">{text}</Tag>,
    },
    {
      title: t('forward_rules.col_category', '所属分类'),
      dataIndex: 'category',
      key: 'category',
      width: 100,
      render: (text: string) => (
        <Tag color={CATEGORY_COLOR_MAP[text] || 'cyan'}>{translateCategory(text || '聊天')}</Tag>
      ),
    },
    {
      title: t('forward_rules.col_description', '应用详情描述'),
      dataIndex: 'description',
      key: 'description',
      ellipsis: true,
    },
    {
      title: t('forward_rules.col_sort_order', '排序'),
      dataIndex: 'sort_order',
      key: 'sort_order',
      width: 80,
      sorter: (a: ForwardRule, b: ForwardRule) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (val: number) => <Text>{val || 0}</Text>,
    },
    {
      title: t('forward_rules.col_json_config', 'JSON 配置'),
      key: 'config',
      width: 120,
      render: (_: any, record: ForwardRule) => (
        <Button size="small" type="dashed" icon={<CodeOutlined />} onClick={() => setJsonPreview(record.config_json)}>
          JSON
        </Button>
      ),
    },
    {
      title: t('common.status'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 90,
      render: (active: number, record: ForwardRule) => (
        <Switch size="small" checked={active === 1} onChange={(checked) => handleToggleActive(record, checked)} />
      ),
    },
    {
      title: t('common.actions'),
      key: 'actions',
      width: renderExtraRowActions ? 170 : 136,
      render: (_: any, record: ForwardRule) => (
        <Space size={4}>
          <Tooltip title={t('common.edit', '编辑')}>
            <Button
              size="small"
              icon={<EditOutlined />}
              onClick={() => {
                setEditingItem(record);
                setEditorOpen(true);
              }}
            />
          </Tooltip>
          <Tooltip title={t('common.copy', '复制规则')}>
            <Button
              size="small"
              icon={<CopyOutlined />}
              loading={copyingId === record.id}
              onClick={() => handleCopy(record)}
            />
          </Tooltip>
          {renderExtraRowActions?.(record, loadRules)}
          <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
            <Button size="small" danger icon={<DeleteOutlined />} />
          </Popconfirm>
        </Space>
      ),
    },
  ];

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8 }}>
        <div>
          <Text strong style={{ fontSize: 15 }}>{title}</Text>
          {subtitle && (
            <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginTop: 2 }}>{subtitle}</div>
          )}
        </div>
        <Space wrap size={6}>
          <Input.Search
            placeholder={t('forward_rules.search_placeholder', '搜索规则名称或EID')}
            allowClear
            value={searchQuery}
            onSearch={setSearchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            style={{ width: screens.xs ? '100%' : 190 }}
          />
          {extraToolbar?.({ reload: loadRules, items })}
          <Button
            type="primary"
            icon={<PlusOutlined />}
            onClick={() => {
              setEditingItem(null);
              setEditorOpen(true);
            }}
          >
            {t('forward_rules.btn_add_plugin_rule', '新增规则')}
          </Button>
        </Space>
      </div>

      <ForwardRuleFilterBar
        isLight={isLight}
        isMobile={Boolean(screens.xs)}
        categories={uniqueCategories}
        categoryFilter={categoryFilter}
        onCategoryChange={setCategoryFilter}
        types={uniqueTypes}
        typeFilter={ruleTypeFilter}
        onTypeChange={setRuleTypeFilter}
      />

      {screens.xs ? (
        <MobileCardList
          dataSource={filteredItems}
          loading={loading}
          rowKey="id"
          pagination={paginationConfig}
          renderCard={(record: ForwardRule) => (
            <MobileCard
              title={
                <ForwardRuleNameTag
                  name={record.name}
                  isNew={pinnedSet.has(record.id)}
                  badgeText={t('forward_rules.just_added_badge', '新')}
                />
              }
              extra={<Switch size="small" checked={record.is_active === 1} onChange={(checked) => handleToggleActive(record, checked)} />}
            >
              <CardRow label={t('forward_rules.col_eid', '转发 (EID)')}><Tag color="blue">{record.eid || '-'}</Tag></CardRow>
              <CardRow label={t('forward_rules.mobile_label_mode', '模式')}><Tag color="purple">{record.rule_type}</Tag></CardRow>
              <CardRow label={t('forward_rules.mobile_label_category', '分类')}>
                <Tag color={CATEGORY_COLOR_MAP[record.category] || 'cyan'}>{translateCategory(record.category || '聊天')}</Tag>
              </CardRow>
              {record.description && <CardRow label={t('forward_rules.mobile_label_desc', '描述')}><Text type="secondary" style={{ fontSize: 12 }}>{record.description}</Text></CardRow>}
              <CardActions>
                <Button size="small" type="dashed" icon={<CodeOutlined />} onClick={() => setJsonPreview(record.config_json)}>JSON</Button>
                <Button size="small" icon={<EditOutlined />} onClick={() => { setEditingItem(record); setEditorOpen(true); }} />
                <Button size="small" icon={<CopyOutlined />} loading={copyingId === record.id} onClick={() => handleCopy(record)} />
                {renderExtraRowActions?.(record, loadRules)}
                <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
                  <Button size="small" danger icon={<DeleteOutlined />} />
                </Popconfirm>
              </CardActions>
            </MobileCard>
          )}
        />
      ) : (
        <Table
          dataSource={filteredItems}
          columns={columns}
          rowKey="id"
          loading={loading}
          pagination={paginationConfig}
          size="middle"
          scroll={{ x: 1100 }}
        />
      )}

      <ForwardRuleEditorModal
        open={editorOpen}
        editingItem={editingItem}
        apiBase={apiBase}
        categories={uniqueCategories}
        hasVolcEnhance={env.hasVolcEnhance}
        hasTencentEnhance={env.hasTencentEnhance}
        enhancePluginsReady={env.enhancePluginsReady}
        tencentCropTemplates={env.tencentCropTemplates}
        isLight={isLight}
        onClose={() => {
          setEditorOpen(false);
          setEditingItem(null);
        }}
        onSaved={(saved, stayOpen) => {
          if (stayOpen && saved) {
            setEditingItem(saved);
          } else {
            if (!editingItem && saved?.id) {
              focusWithPin([saved.id]);
            }
            setEditorOpen(false);
            setEditingItem(null);
          }
          loadRules();
        }}
      />

      <ForwardRuleJsonModal
        open={jsonPreview !== null}
        configJson={jsonPreview || ''}
        onClose={() => setJsonPreview(null)}
      />
    </div>
  );
};
