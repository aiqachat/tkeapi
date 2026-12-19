/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import {
  Button,
  Card,
  Grid,
  Input,
  Popconfirm,
  Popover,
  Segmented,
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
  QuestionCircleOutlined,
  SettingOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import MobileCardList, { CardActions, CardRow, MobileCard } from '../../components/MobileCardList';
import { listPagination, useListPager } from '../../components/ListPagination';
import { useThemeStore } from '../../store/theme';
import useSettingsStore from '../../store/settings';
import { adminRequest as request } from '../../utils/request';
import { fetchAdminPlugins } from '../../utils/adminPlugins';
import type { Plugin } from '../../types';
import { forwardRulesEditPath, forwardRulesListPath, forwardRulesNewPath } from './modelPaths';
import {
  buildCopiedForwardRulePayload,
  CATEGORY_COLOR_MAP,
  FORWARD_FILTER_ROW_LABEL_STYLE,
  FORWARD_SOURCE,
  type ForwardRule,
  ForwardRuleEditorModal,
  ForwardRuleFilterBar,
  ForwardRuleJsonModal,
  ForwardRuleNameTag,
  getForwardFilterChipStyle,
  PLUGIN_FORWARD_META,
  sortForwardRulesWithPinned,
  useForwardRuleEnvironment,
  useTranslateForwardCategory,
} from './ForwardRuleEditorModal';

const { Text } = Typography;
const { useBreakpoint } = Grid;

type RuleSourceTab = 'system' | 'custom' | 'plugin';

const parseTabParam = (raw: string | null): RuleSourceTab => {
  if (raw === 'custom' || raw === 'plugin') return raw;
  return 'system';
};

const ForwardRules: React.FC = () => {
  const { t } = useTranslation();
  const translateCategory = useTranslateForwardCategory();
  const { settings } = useSettingsStore();
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const navigate = useNavigate();
  const location = useLocation();
  const [searchParams] = useSearchParams();
  const { id: routeParamId } = useParams<{ id?: string }>();
  const normalizedPath = location.pathname.replace(/\/$/, '');
  const isNewRoute = /\/forward-rules\/new$/.test(normalizedPath);
  const isEditRoute = /\/forward-rules\/edit\/[^/]+$/.test(normalizedPath);
  const routeEditId = isEditRoute ? routeParamId : undefined;
  const isEditorOpen = isNewRoute || isEditRoute;

  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const screens = useBreakpoint();
  const env = useForwardRuleEnvironment();
  const { page: currentPage, pageSize, setPage: setCurrentPage, onChange } = useListPager();

  const [items, setItems] = useState<ForwardRule[]>([]);
  const [loading, setLoading] = useState(true);
  const [copyingId, setCopyingId] = useState<number | null>(null);
  const [jsonPreview, setJsonPreview] = useState<string | null>(null);
  const [editingItem, setEditingItem] = useState<ForwardRule | null>(null);
  const [handledRouteEditId, setHandledRouteEditId] = useState<string | null>(null);
  const [sourceTab, setSourceTab] = useState<RuleSourceTab>(() => parseTabParam(searchParams.get('tab')));
  const [pluginFilter, setPluginFilter] = useState<string>('all');
  const [searchQuery, setSearchQuery] = useState('');
  const [categoryFilter, setCategoryFilter] = useState('all');
  const [ruleTypeFilter, setRuleTypeFilter] = useState('all');
  const [pinnedIds, setPinnedIds] = useState<number[]>([]);
  const [adminPlugins, setAdminPlugins] = useState<Plugin[]>([]);

  const fetchItems = async () => {
    setLoading(true);
    try {
      const resp = (await request.get('/forward-rules')) as unknown as ForwardRule[];
      setItems(Array.isArray(resp) ? resp : []);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchItems();
    fetchAdminPlugins()
      .then((res) => setAdminPlugins(res?.plugins || []))
      .catch(() => {});
  }, []);

  const focusTabWithPin = (targetTab: RuleSourceTab, ids: number[]) => {
    setSourceTab(targetTab);
    setPluginFilter('all');
    setCategoryFilter('all');
    setRuleTypeFilter('all');
    setSearchQuery('');
    setCurrentPage(1);
    setPinnedIds(ids);
    navigate(
      {
        pathname: forwardRulesListPath(adminPath),
        search: targetTab === 'system' ? '' : `?tab=${targetTab}`,
      },
      { replace: true },
    );
  };

  useEffect(() => {
    if (isEditorOpen) return;
    const urlTab = parseTabParam(searchParams.get('tab'));
    const rawPin = searchParams.get('pin');
    const pinId = rawPin ? Number(rawPin) : NaN;
    if (Number.isInteger(pinId) && pinId > 0) {
      focusTabWithPin(urlTab, [pinId]);
      return;
    }
    if (urlTab !== sourceTab) setSourceTab(urlTab);
  }, [searchParams, isEditorOpen]);

  useEffect(() => {
    setCurrentPage(1);
  }, [sourceTab, pluginFilter, searchQuery, categoryFilter, ruleTypeFilter, setCurrentPage]);

  const visibleItems = useMemo(
    () => items.filter((item) => item.is_system === FORWARD_SOURCE.PLUGIN || env.isEnhanceRuleVisible(item)),
    [items, env.enhancePluginsReady, env.hasVolcEnhance, env.hasTencentEnhance],
  );

  const pluginEntries = useMemo(() => {
    return Object.entries(PLUGIN_FORWARD_META)
      .map(([name, meta]) => {
        const count = visibleItems.filter(
          (r) => r.is_system === FORWARD_SOURCE.PLUGIN && r.plugin_name === name,
        ).length;
        const enabled =
          count > 0 || adminPlugins.some((p) => p.name === name && p.is_enabled === 1);
        return { name, label: meta.label, tabKey: meta.tabKey, count, enabled };
      })
      .filter((entry) => entry.enabled);
  }, [adminPlugins, visibleItems]);

  const hasPluginTab = pluginEntries.length > 0;
  const effectiveTab: RuleSourceTab = sourceTab === 'plugin' && !hasPluginTab ? 'system' : sourceTab;
  const effectivePluginFilter =
    pluginFilter !== 'all' && pluginEntries.some((p) => p.name === pluginFilter)
      ? pluginFilter
      : 'all';

  const { systemCount, customCount, pluginCount } = useMemo(() => {
    let sys = 0;
    let custom = 0;
    let plugin = 0;
    for (const item of visibleItems) {
      if (item.is_system === FORWARD_SOURCE.SYSTEM) sys += 1;
      else if (item.is_system === FORWARD_SOURCE.PLUGIN) plugin += 1;
      else custom += 1;
    }
    return { systemCount: sys, customCount: custom, pluginCount: plugin };
  }, [visibleItems]);

  const tabItems = useMemo(() => {
    return visibleItems.filter((item) => {
      if (effectiveTab === 'system') return item.is_system === FORWARD_SOURCE.SYSTEM;
      if (effectiveTab === 'plugin') {
        if (item.is_system !== FORWARD_SOURCE.PLUGIN) return false;
        return effectivePluginFilter === 'all' || item.plugin_name === effectivePluginFilter;
      }
      return item.is_system === FORWARD_SOURCE.CUSTOM;
    });
  }, [visibleItems, effectiveTab, effectivePluginFilter]);

  const uniqueCategories = env.buildUniqueCategories(visibleItems);
  const tabCategories = useMemo(() => {
    const present = new Set(tabItems.map((i) => i.category).filter(Boolean));
    return uniqueCategories.filter((c) => present.has(c));
  }, [tabItems, uniqueCategories]);
  const uniqueTypes = useMemo(
    () => Array.from(new Set(tabItems.map((i) => i.rule_type).filter(Boolean))),
    [tabItems],
  );

  const pinnedSet = useMemo(() => new Set(pinnedIds), [pinnedIds]);

  const filteredItems = useMemo(() => {
    const matched = tabItems.filter((item) => {
      if (searchQuery) {
        const lower = searchQuery.toLowerCase();
        const hit = Boolean(
          item.name?.toLowerCase().includes(lower) ||
          (item.eid && String(item.eid).toLowerCase().includes(lower)),
        );
        if (!hit) return false;
      }
      if (categoryFilter !== 'all' && item.category !== categoryFilter) return false;
      if (ruleTypeFilter !== 'all' && item.rule_type !== ruleTypeFilter) return false;
      return true;
    });
    return sortForwardRulesWithPinned(matched, pinnedIds);
  }, [tabItems, searchQuery, categoryFilter, ruleTypeFilter, pinnedIds]);

  const switchTab = (next: RuleSourceTab) => {
    focusTabWithPin(next, []);
  };

  const goToPluginConfig = (pluginName?: string) => {
    const targetName =
      pluginName && PLUGIN_FORWARD_META[pluginName]
        ? pluginName
        : effectivePluginFilter !== 'all' && PLUGIN_FORWARD_META[effectivePluginFilter]
          ? effectivePluginFilter
          : pluginEntries[0]?.name;
    if (!targetName) return;
    const meta = PLUGIN_FORWARD_META[targetName];
    navigate(`/${adminPath}/plugins/${targetName}/config${meta ? `#${meta.tabKey}` : ''}`);
  };

  const handleCloseEditor = () => {
    const listUrl = effectiveTab === 'system'
      ? forwardRulesListPath(adminPath)
      : `${forwardRulesListPath(adminPath)}?tab=${effectiveTab}`;
    navigate(listUrl);
  };

  useEffect(() => {
    if (!isNewRoute) return;
    setEditingItem(null);
  }, [isNewRoute]);

  useEffect(() => {
    if (!routeEditId) {
      setHandledRouteEditId(null);
      return;
    }
    if (loading || !env.enhancePluginsReady) return;
    if (handledRouteEditId === routeEditId) return;
    const target = items.find((item) => String(item.id) === String(routeEditId));
    if (target && target.is_system === FORWARD_SOURCE.PLUGIN && target.plugin_name) {
      setHandledRouteEditId(routeEditId);
      message.info(t('forward_rules.plugin_rule_manage_in_plugin', '请前往对应插件页管理'));
      goToPluginConfig(target.plugin_name);
      return;
    }
    if (target && env.isEnhanceRuleVisible(target)) {
      setHandledRouteEditId(routeEditId);
      setEditingItem(target);
      const targetTab: RuleSourceTab = target.is_system === FORWARD_SOURCE.SYSTEM ? 'system' : 'custom';
      if (targetTab !== sourceTab) setSourceTab(targetTab);
    } else {
      setHandledRouteEditId(routeEditId);
      message.error(t('forward_rules.not_found', '未找到指定转发规则'));
      handleCloseEditor();
    }
  }, [routeEditId, items, loading, env.enhancePluginsReady, env.hasVolcEnhance, env.hasTencentEnhance]);

  const handleDelete = async (id: number) => {
    try {
      await request.delete(`/forward-rules/${id}`);
      message.success(t('common.success'));
      fetchItems();
    } catch (e) {
      console.error(e);
    }
  };

  const handleToggleActive = async (record: ForwardRule, checked: boolean) => {
    try {
      await request.put(`/forward-rules/${record.id}`, { is_active: checked ? 1 : 0 });
      message.success(t('common.success'));
      fetchItems();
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
      const created = (await request.post('/forward-rules', payload)) as unknown as ForwardRule;
      message.success(t('forward_rules.copy_to_custom_success', '已复制到「自定义」首行'));
      focusTabWithPin('custom', created?.id ? [created.id] : []);
      fetchItems();
    } catch (e) {
      console.error(e);
    } finally {
      setCopyingId(null);
    }
  };

  const CText: React.FC<{ children: React.ReactNode }> = ({ children }) => (
    <span style={{
      background: isLight ? 'rgba(0,0,0,0.06)' : '#252526',
      color: isLight ? '#cf222e' : '#ce9178',
      padding: '1px 5px',
      borderRadius: 4,
      fontFamily: 'monospace',
      fontSize: 12,
      wordBreak: 'break-all',
      overflowWrap: 'anywhere',
    }}>{children}</span>
  );

  const ParamNo: React.FC<{ n: string; children: React.ReactNode }> = ({ n, children }) => (
    <div style={{ display: 'flex', gap: 8, marginBottom: 8, lineHeight: 1.5, minWidth: 0 }}>
      <span style={{
        flexShrink: 0,
        minWidth: 28,
        padding: '0 6px',
        height: 22,
        lineHeight: '22px',
        textAlign: 'center',
        borderRadius: 4,
        fontSize: 12,
        fontWeight: 600,
        background: isLight ? 'rgba(24,144,255,0.12)' : 'rgba(24,144,255,0.25)',
        color: '#1890ff',
      }}>{n}</span>
      <div style={{ flex: 1, minWidth: 0, overflowWrap: 'anywhere' }}>{children}</div>
    </div>
  );

  const helpParams: { n: string; body: React.ReactNode }[] = [
    {
      n: '1',
      body: <>
        <CText>target_type</CText>：{t('forward_rules.help_p1_prefix', '目标协议类型。常用')} <CText>openai</CText>、<CText>anthropic</CText>、<CText>gemini</CText>、<CText>volcengine</CText>、<CText>volcengine_3d</CText>、<CText>dashscope</CText>、<CText>kling_video</CText>、<CText>token103_video</CText>、<CText>token103_magi</CText>、<CText>token103_dashscope</CText>、<CText>minimax_video</CText>、<CText>fal_video</CText>、<CText>vidu</CText>、<CText>magi_video</CText>、<CText>tencent_vod_video</CText> {t('forward_rules.help_p1_suffix', '等。')}
      </>,
    },
    {
      n: '2',
      body: <>
        <CText>path_rewrites</CText>：{t('forward_rules.help_p2_part1', 'old 入口映射到 new 上游，支持')} <CText>{`\${model}`}</CText>{t('forward_rules.help_p2_part4', '。同路径可简写为 "/path"，单条用')} <CText>path_rewrite</CText>。
        <div style={{ marginTop: 4 }}>
          <CText>path_passthrough</CText> / <CText>path_accept</CText>：{t('forward_rules.help_p2_lists', '路径数组，支持 ${model} 整段匹配。passthrough 保留入口只换 model；accept 仍走 new。')}
        </div>
      </>,
    },
    {
      n: '3',
      body: <>
        <CText>auth_type</CText>：{t('forward_rules.help_p3_part1', '上游鉴权方式，默认')} <CText>bearer</CText>{t('forward_rules.help_p3_part2', '。可选')} <CText>query_key</CText>、<CText>x-goog-api-key</CText>、<CText>x-api-key</CText>、<CText>token</CText>（Authorization: Token）、<CText>key</CText>（Authorization: Key）、<CText>tencent_vod</CText>、<CText>tencent_mps</CText> {t('forward_rules.help_p1_suffix', '等。')}
      </>,
    },
    {
      n: '4',
      body: <>
        <CText>poll_path</CText>：{t('forward_rules.help_p4_part1', '异步任务轮询路径，支持占位宏')} <CText>{`\${task_id}`}</CText> {t('forward_rules.help_p4_part2', '与')} <CText>{`\${model}`}</CText>{t('forward_rules.help_p4_part3', '。如')} <CText>{`/minimax/query/\${task_id}`}</CText>。
      </>,
    },
    {
      n: '5',
      body: <>
        <CText>asset_convert</CText>：{t('forward_rules.help_p5_part1', '设为')} <CText>true</CText> {t('forward_rules.help_p5_part2', '时自动将 content 中的网络 URL / base64 转为方舟素材 ID（')}<CText>asset://</CText>{t('forward_rules.help_p5_part3', '）。（Base64 转换需配置素材插件或站点存储桶）')}
      </>,
    },
    {
      n: '6',
      body: <>
        <CText>asset_convert_ns</CText>：{t('forward_rules.help_p6_part1', '素材插件命名空间，默认')} <CText>asset_manager</CText>{t('forward_rules.help_p6_part2', '，国际版')} <CText>asset_manager_intl</CText>。
      </>,
    },
    {
      n: '7',
      body: <>
        <CText>fast_response</CText>：{t('forward_rules.help_p7_part1', '设为')} <CText>true</CText> {t('forward_rules.help_p7_part2', '时启用视频模型异步任务受理优先快返（先返回任务已受理响应，后台异步处理素材转换/级联封装与调用上游；适合素材转换或级联耗时较长、易造成客户端 HTTP 超时的场景）。未配置或设为')} <CText>false</CText> {t('forward_rules.help_p7_part3', '则保持同步等待上游响应后返回。')}
      </>,
    },
    {
      n: '8',
      body: <>
        <CText>moderation</CText>：{t('forward_rules.help_p8_part1', '设为')} <CText>true</CText> {t('forward_rules.help_p8_part2', '时素材注册免审核（Skip）。')}
      </>,
    },
    {
      n: '9',
      body: <>
        <CText>content_to_prompt</CText>：{t('forward_rules.help_p9', '无 prompt 字段时自动从 content 文本提取写入（部分视频通道）。')}
      </>,
    },
    {
      n: '10',
      body: <>
        <CText>is_cascade</CText>：{t('forward_rules.help_p10', '启用二阶段级联（底座成片后自动封装）。')}
      </>,
    },
    {
      n: '11',
      body: <>
        <CText>cascade_engine</CText>：{t('forward_rules.help_p11_part1', '插件启用后可选')} <CText>tencent</CText>{t('forward_rules.help_p11_part2', '（腾讯云封装）；缺省或不写则走火山 MediaKit。')}
      </>,
    },
    {
      n: '12',
      body: <>
        <CText>res_mul</CText>：{t('forward_rules.help_p12', '级联各分辨率消耗倍率映射，如')} <CText>{`{"720p":1.5,"1080p":2.0,"2k":2.5,"4k":4}`}</CText>。
      </>,
    },
    {
      n: '13',
      body: <>
        <CText>res_enhance</CText>：{t('forward_rules.help_p13_part1', '级联封装版本（')}<CText>fast | standard | pro | ai</CText>{t('forward_rules.help_p13_part2', '），默认')} <CText>standard</CText>。
      </>,
    },
    {
      n: '14',
      body: <>
        <CText>res_scene</CText>：{t('forward_rules.help_p14_part1', '标准封装版本下的场景优化（')}<CText>common | aigc | short_series</CText> {t('forward_rules.help_p14_part2', '等）。')}
      </>,
    },
    {
      n: '15',
      body: <>
        <CText>res_base</CText>：{t('forward_rules.help_p15', '级联目标分辨率对应的底座分辨率映射，如')} <CText>{`{"1080p":"720p"}`}</CText>。
      </>,
    },
    {
      n: '16',
      body: <>
        <CText>crop_480p</CText> / <CText>transcode_480p</CText>：{t('forward_rules.help_p16_part1', '720p←480p 封装前智能居中裁剪开关（默认')} <CText>true</CText>{t('forward_rules.help_p16_part2', '）与 480p←720p 按比例目标宽高转码映射（未命中的比例自动回退 480p 封装增强）。')}
      </>,
    },
  ];

  const helpContent = (
    <div style={{
      width: '100%',
      maxWidth: 480,
      maxHeight: 'min(70vh, 560px)',
      overflowX: 'hidden',
      overflowY: 'auto',
      color: isLight ? 'rgba(0, 0, 0, 0.85)' : 'rgba(255, 255, 255, 0.85)',
      boxSizing: 'border-box',
    }}>
      <p style={{ marginBottom: 10 }}>
        {t('forward_rules.help_intro_1', '用于')}<strong>{t('forward_rules.help_intro_rewrite', '路径重写')}</strong>{t('forward_rules.help_intro_2', '与')}<strong>{t('forward_rules.help_intro_protocol', '协议转换')}</strong>{t('forward_rules.help_intro_3', '，将标准 OpenAI 请求适配各厂商上游。配置后在「模型列表」绑定模型。')}
      </p>
      <b>{t('forward_rules.help_core_params', '核心参数（1–3）')}</b>
      <div style={{ marginTop: 8 }}>
        {helpParams.slice(0, 3).map((p) => (
          <ParamNo key={p.n} n={p.n}>{p.body}</ParamNo>
        ))}
      </div>
      <b>{t('forward_rules.help_optional_params', '可选参数（4–14）')}</b>
      <div style={{ marginTop: 8 }}>
        {helpParams.slice(3).map((p) => (
          <ParamNo key={p.n} n={p.n}>{p.body}</ParamNo>
        ))}
      </div>
    </div>
  );

  const renderSourceTag = (record: ForwardRule) => {
    if (record.is_system === FORWARD_SOURCE.PLUGIN) {
      const label = (record.plugin_name && PLUGIN_FORWARD_META[record.plugin_name]?.label) || record.plugin_name || t('forward_rules.source_plugin', '插件内置');
      return <Tag color="geekblue">{label}</Tag>;
    }
    if (record.is_system === FORWARD_SOURCE.SYSTEM) {
      return <Tag color="blue">{t('forward_rules.source_system', '系统内置')}</Tag>;
    }
    return <Tag color="default">{t('forward_rules.source_custom', '自定义')}</Tag>;
  };


  const renderStatusControl = (record: ForwardRule) => {
    if (record.is_system !== FORWARD_SOURCE.PLUGIN) {
      return (
        <Switch
          size="small"
          checked={record.is_active === 1}
          onChange={(checked) => handleToggleActive(record, checked)}
        />
      );
    }
    const isActive = record.is_active === 1;
    return (
      <span style={{
        display: 'inline-flex', alignItems: 'center', gap: 4,
        padding: '2px 6px', borderRadius: 4, fontSize: 12,
        background: isActive ? 'rgba(128,128,128,0.06)' : 'transparent',
        color: isActive ? 'var(--text-color, inherit)' : '#8c8c8c',
        border: isActive ? '1px solid rgba(128,128,128,0.15)' : '1px dashed rgba(128,128,128,0.3)',
      }}>
        <span style={{ width: 6, height: 6, borderRadius: '50%', background: isActive ? '#8c8c8c' : 'transparent', border: isActive ? 'none' : '1px solid #8c8c8c' }} />
        {isActive ? t('common.active') : t('common.disabled')}
      </span>
    );
  };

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
        <ForwardRuleNameTag name={record.name} isNew={pinnedSet.has(record.id)} badgeText={t('forward_rules.just_added_badge', '新')} />
      ),
    },
    {
      title: effectiveTab === 'plugin' ? t('forward_rules.col_source_plugin', '来源插件') : t('forward_rules.col_source_type', '来源类型'),
      key: 'source_type',
      width: effectiveTab === 'plugin' ? 145 : 105,
      render: (_: any, record: ForwardRule) => renderSourceTag(record),
    },
    {
      title: t('forward_rules.col_rule_type', '模式/厂商类型'),
      dataIndex: 'rule_type',
      key: 'rule_type',
      width: 140,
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
      width: 85,
      sorter: (a: ForwardRule, b: ForwardRule) => (a.sort_order || 0) - (b.sort_order || 0),
      render: (text: number) => <Text>{text || 0}</Text>,
    },
    {
      title: t('forward_rules.col_json_config', 'JSON 配置'),
      key: 'config',
      width: 140,
      render: (_: any, record: ForwardRule) => (
        <Button size="small" type="dashed" icon={<CodeOutlined />} onClick={() => setJsonPreview(record.config_json)}>
          {t('forward_rules.view_json_detail', '查看 JSON 详情')}
        </Button>
      ),
    },
    {
      title: t('common.status'),
      dataIndex: 'is_active',
      key: 'is_active',
      width: 95,
      render: (_: number, record: ForwardRule) => renderStatusControl(record),
    },
    {
      title: t('common.actions'),
      key: 'actions',
      width: effectiveTab === 'plugin' ? 180 : 136,
      render: (_: any, record: ForwardRule) => {
        if (record.is_system === FORWARD_SOURCE.PLUGIN) {
          return (
            <Space size={4}>
              <Tooltip title={t('forward_rules.copy_to_custom_tip', '复制为自定义规则')}>
                <Button
                  size="small"
                  icon={<CopyOutlined />}
                  onClick={() => handleCopy(record)}
                  loading={copyingId === record.id}
                />
              </Tooltip>
              <Button
                size="small"
                icon={<SettingOutlined />}
                onClick={() => goToPluginConfig(record.plugin_name)}
              >
                {t('forward_rules.go_plugin_manage', '前往插件')}
              </Button>
            </Space>
          );
        }
        return (
          <Space>
            <Button icon={<EditOutlined />} onClick={() => navigate(forwardRulesEditPath(adminPath, record.id))} size="small" />
            <Tooltip title={t('common.copy', '复制规则')}>
              <Button
                icon={<CopyOutlined />}
                onClick={() => handleCopy(record)}
                size="small"
                loading={copyingId === record.id}
              />
            </Tooltip>
            {record.is_system === FORWARD_SOURCE.SYSTEM ? (
              <Tooltip title={t('forward_rules.system_rule_no_delete', '系统内置规则，不可删除')}>
                <Button icon={<DeleteOutlined />} disabled size="small" />
              </Tooltip>
            ) : (
              <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
                <Button icon={<DeleteOutlined />} danger size="small" />
              </Popconfirm>
            )}
          </Space>
        );
      },
    },
  ];

  const chipStyle = (selected: boolean) => getForwardFilterChipStyle(selected, isLight, Boolean(screens.xs));

  const renderSourceSegmented = (block = false) => {
    const options: { label: React.ReactNode; value: RuleSourceTab }[] = [
      {
        value: 'system',
        label: (
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
            {t('forward_rules.source_system', '系统内置')}
            <span style={{ opacity: 0.65, fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>{systemCount}</span>
          </span>
        ),
      },
      {
        value: 'custom',
        label: (
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
            {t('forward_rules.source_custom', '自定义')}
            <span style={{ opacity: 0.65, fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>{customCount}</span>
          </span>
        ),
      },
    ];
    if (hasPluginTab) {
      options.push({
        value: 'plugin',
        label: (
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
            {t('forward_rules.source_plugin', '插件内置')}
            <span style={{ opacity: 0.65, fontSize: 12, fontVariantNumeric: 'tabular-nums' }}>{pluginCount}</span>
          </span>
        ),
      });
    }
    return (
      <Segmented
        block={block}
        value={effectiveTab}
        onChange={(val) => switchTab(val as RuleSourceTab)}
        options={options}
      />
    );
  };

  const paginationConfig = listPagination({
    current: currentPage,
    pageSize,
    onChange,
  });

  const renderPrimaryAction = () => {
    if (effectiveTab === 'custom') {
      return (
        <Button type="primary" icon={<PlusOutlined />} onClick={() => navigate(forwardRulesNewPath(adminPath))}>
          {screens.xs ? t('forward_rules.btn_add_short', '新增') : t('forward_rules.btn_add_custom', '新增定制规则')}
        </Button>
      );
    }
    if (effectiveTab === 'plugin') {
      return (
        <Button type="primary" icon={<SettingOutlined />} onClick={() => goToPluginConfig()}>
          {t('forward_rules.go_plugin_manage', '前往插件')}
        </Button>
      );
    }
    return null;
  };

  return (
    <>
      <Card variant="borderless" styles={{ body: { padding: screens.xs ? 10 : '12px 14px' } }}>
        {screens.xs ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10, marginBottom: 10 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <Typography.Title level={4} style={{ margin: 0, fontSize: 18, fontWeight: 600, whiteSpace: 'nowrap' }}>
                  {t('forward_rules.title', '高级转发规则管理')}
                </Typography.Title>
                <Popover
                  content={helpContent}
                  title={t('forward_rules.help_popover_title', '什么是高级转发规则引擎？')}
                  trigger="hover"
                  placement="bottomLeft"
                  styles={{ container: { maxWidth: 520, overflow: 'hidden' } }}
                >
                  <QuestionCircleOutlined style={{ color: isLight ? '#71717a' : '#a1a1aa', cursor: 'pointer', fontSize: 15 }} />
                </Popover>
              </div>
              {renderPrimaryAction()}
            </div>
            {renderSourceSegmented(true)}
            <Input.Search
              placeholder={t('forward_rules.search_placeholder', '搜索规则名称或EID')}
              allowClear
              value={searchQuery}
              onSearch={setSearchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              style={{ width: '100%' }}
            />
          </div>
        ) : (
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', marginBottom: 8, gap: '6px 10px' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <Typography.Title level={4} style={{ margin: 0, fontSize: 18, fontWeight: 600, whiteSpace: 'nowrap' }}>
                  {t('forward_rules.title', '高级转发规则管理')}
                </Typography.Title>
                <Popover
                  content={helpContent}
                  title={t('forward_rules.help_popover_title', '什么是高级转发规则引擎？')}
                  trigger="hover"
                  placement="bottomLeft"
                  styles={{ container: { maxWidth: 520, overflow: 'hidden' } }}
                >
                  <QuestionCircleOutlined style={{ color: isLight ? '#71717a' : '#a1a1aa', cursor: 'pointer', fontSize: 15 }} />
                </Popover>
              </div>
              {renderSourceSegmented(false)}
            </div>
            <Space wrap size={4}>
              <Input.Search
                placeholder={t('forward_rules.search_placeholder', '搜索规则名称或EID')}
                allowClear
                value={searchQuery}
                onSearch={setSearchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                style={{ width: 190 }}
              />
              {renderPrimaryAction()}
            </Space>
          </div>
        )}

        <ForwardRuleFilterBar
          isLight={isLight}
          isMobile={Boolean(screens.xs)}
          categories={tabCategories}
          categoryFilter={categoryFilter}
          onCategoryChange={setCategoryFilter}
          types={uniqueTypes}
          typeFilter={ruleTypeFilter}
          onTypeChange={setRuleTypeFilter}
          style={{ marginBottom: 8 }}
          topRow={effectiveTab === 'plugin' && pluginEntries.length > 0 ? (
            <div style={{ display: 'flex', alignItems: 'flex-start', padding: 0 }}>
              <Text type="secondary" style={FORWARD_FILTER_ROW_LABEL_STYLE}>{t('forward_rules.filter_plugin_label', '来源插件:')}</Text>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4, flexGrow: 1, alignItems: 'center' }}>
                {pluginEntries.length > 1 && (
                  <div onClick={() => setPluginFilter('all')} style={chipStyle(effectivePluginFilter === 'all')}>
                    {t('forward_rules.filter_all_plugins', '全部插件')}
                  </div>
                )}
                {pluginEntries.map((p) => (
                  <div
                    key={p.name}
                    onClick={() => setPluginFilter(pluginEntries.length > 1 ? p.name : 'all')}
                    style={chipStyle(pluginEntries.length === 1 || effectivePluginFilter === p.name)}
                  >
                    <span>{p.label}</span>
                    <span style={{ opacity: 0.65, fontSize: 11, fontVariantNumeric: 'tabular-nums' }}>{p.count}</span>
                  </div>
                ))}
              </div>
            </div>
          ) : undefined}
        />

        {screens.xs ? (
          <MobileCardList
            dataSource={filteredItems}
            loading={loading}
            rowKey="id"
            pagination={paginationConfig}
            renderCard={(record: ForwardRule) => {
              const categoryColor = CATEGORY_COLOR_MAP[record.category] || 'cyan';
              return (
                <MobileCard
                  title={<ForwardRuleNameTag name={record.name} isNew={pinnedSet.has(record.id)} badgeText={t('forward_rules.just_added_badge', '新')} />}
                  extra={renderStatusControl(record)}
                >
                  <CardRow label={t('forward_rules.col_eid', '转发 (EID)')}><Tag color="blue">{record.eid || '-'}</Tag></CardRow>
                  <CardRow label={effectiveTab === 'plugin' ? t('forward_rules.col_source_plugin', '来源插件') : t('forward_rules.col_source_type', '来源类型')}>
                    {renderSourceTag(record)}
                  </CardRow>
                  <CardRow label={t('forward_rules.mobile_label_mode', '模式')}><Tag color="purple">{record.rule_type}</Tag></CardRow>
                  <CardRow label={t('forward_rules.mobile_label_category', '分类')}><Tag color={categoryColor}>{translateCategory(record.category || '聊天')}</Tag></CardRow>
                  <CardRow label={t('forward_rules.col_sort_order', '排序')}><Text>{record.sort_order || 0}</Text></CardRow>
                  {record.description && <CardRow label={t('forward_rules.mobile_label_desc', '描述')}><Text type="secondary" style={{ fontSize: 12 }}>{record.description}</Text></CardRow>}
                  <CardActions>
                    <Button size="small" type="dashed" icon={<CodeOutlined />} onClick={() => setJsonPreview(record.config_json)}>JSON</Button>
                    {record.is_system === FORWARD_SOURCE.PLUGIN ? (
                      <>
                        <Tooltip title={t('forward_rules.copy_to_custom_tip', '复制为自定义规则')}>
                          <Button
                            size="small"
                            icon={<CopyOutlined />}
                            onClick={() => handleCopy(record)}
                            loading={copyingId === record.id}
                          />
                        </Tooltip>
                        <Button size="small" icon={<SettingOutlined />} onClick={() => goToPluginConfig(record.plugin_name)}>
                          {t('forward_rules.go_plugin_manage', '前往插件')}
                        </Button>
                      </>
                    ) : (
                      <>
                        <Button size="small" icon={<EditOutlined />} onClick={() => navigate(forwardRulesEditPath(adminPath, record.id))} />
                        <Tooltip title={t('common.copy', '复制规则')}>
                          <Button
                            size="small"
                            icon={<CopyOutlined />}
                            onClick={() => handleCopy(record)}
                            loading={copyingId === record.id}
                          />
                        </Tooltip>
                        {record.is_system === FORWARD_SOURCE.SYSTEM ? (
                          <Tooltip title={t('forward_rules.system_rule_no_delete', '系统内置规则，不可删除')}>
                            <Button size="small" icon={<DeleteOutlined />} disabled />
                          </Tooltip>
                        ) : (
                          <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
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
          <Table
            dataSource={filteredItems}
            columns={columns}
            rowKey="id"
            loading={loading}
            pagination={paginationConfig}
            size="middle"
            scroll={{ x: 1300 }}
          />
        )}
      </Card>

      <ForwardRuleEditorModal
        open={isEditorOpen && !(editingItem?.is_system === FORWARD_SOURCE.PLUGIN)}
        editingItem={editingItem}
        apiBase="/forward-rules"
        categories={uniqueCategories}
        hasVolcEnhance={env.hasVolcEnhance}
        hasTencentEnhance={env.hasTencentEnhance}
        enhancePluginsReady={env.enhancePluginsReady}
        tencentCropTemplates={env.tencentCropTemplates}
        isLight={isLight}
        onClose={handleCloseEditor}
        onSaved={(saved, stayOpen) => {
          if (stayOpen && saved) {
            setEditingItem(saved);
          } else if (!editingItem) {
            focusTabWithPin('custom', saved?.id ? [saved.id] : []);
          } else {
            handleCloseEditor();
          }
          fetchItems();
        }}
      />

      <ForwardRuleJsonModal
        open={jsonPreview !== null}
        configJson={jsonPreview || ''}
        onClose={() => setJsonPreview(null)}
      />
    </>
  );
};

export default ForwardRules;
