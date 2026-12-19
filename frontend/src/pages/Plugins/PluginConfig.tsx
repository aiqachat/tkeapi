/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect, useRef, Suspense, useMemo } from 'react';
import { Typography, Switch, Button, Checkbox, Divider, Spin, Tag, Tabs, Input, InputNumber, Form, Space, Alert, Select, Table, Drawer, Radio, App, Segmented, Modal, Tooltip, Row, Col, Popconfirm } from 'antd';
import { AppMessageBridge } from '../../components/AppMessageBridge';
import { EyeOutlined, ArrowLeftOutlined, SaveOutlined, PictureOutlined, AppstoreOutlined, CloudServerOutlined, ApiOutlined, CheckCircleOutlined, LoadingOutlined, CloseCircleOutlined, SendOutlined, TeamOutlined, ExperimentOutlined, SettingOutlined, VideoCameraOutlined, PlusOutlined, DeleteOutlined, EditOutlined, CopyOutlined, ShopOutlined, MessageOutlined, ReloadOutlined, HomeOutlined, ThunderboltOutlined, InfoCircleOutlined, BookOutlined, QuestionCircleOutlined, SafetyCertificateOutlined, TagsOutlined, SearchOutlined, CheckOutlined, CloseOutlined, ArrowUpOutlined, ArrowDownOutlined, AudioOutlined, MobileOutlined, CreditCardOutlined, CustomerServiceOutlined, HistoryOutlined, GlobalOutlined } from '@ant-design/icons';
import { useParams, useNavigate, useLocation, Link } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { fetchAdminPlugins, invalidateAdminPluginsCache } from '../../utils/adminPlugins';
import { invalidateActivePluginsCache } from '../../utils/activePlugins';
import { invalidateCoalesce } from '../../utils/coalesceAsync';
import { getPluginAdminTabs, resolvePluginAdminDefaultTab } from '../../utils/pluginAdminTabs';
import type { Plugin, UserLevel } from '../../types';
import {
  MerchantSettingsPanel,
  AdminPresetAssets,
  RelayConvertAssets,
  ApiProxyAssets,
  CloudAssetsTab,
  PortalManager,
  PortalStyleSelection,
  PortalManagerPro,
  PortalArticleManagerPro,
  PortalStyleSelectionPro,
  PortalDocsManager,
  ApiAccessConfig,
  AssetModerationTab,
  AssetAuditLogsTab,
  AssetApiLogsTab,
  PlaygroundChatConfigTab,
  PlaygroundThemeStyleConfigTab,
  PlaygroundUserNavConfig,
  PlaygroundImageEditConfigTab,
  PlaygroundWorkflowConfigTab,
  Playground2026ModelsTab,
  Playground2026SchemesTab,
} from '../../plugins-registry';
import ModerationQuery from '../ModerationQuery/ModerationQuery';
import { useThemeStore } from '../../store/theme';
import MarketplaceModelsTab from './ModelMarketplace/MarketplaceModelsTab';
import {
  MP_GUEST_LEVEL_ID,
  MP_SUPER_ADMIN_LEVEL_ID,
  MP_SUPER_ADMIN_LEVEL_NAME,
  normalizeMpLevelId,
} from './shared/MpLevelSelectCell';
import { featureKindFromTypeName, imageFeatureOptions, parseFeatureAttrList } from './components/scheme/modelFeatures';
import { findDefaultMatchedSchemeId } from './components/scheme/defaultModelIds';
import { fetchVoiceCatalogs, getCachedVoiceCatalogs, type VoiceCatalogs } from './components/scheme/voiceLibrary';
import {
  defaultHomeToolkitChips,
  defaultUserNavModules,
  normalizeHomeToolkitChips,
  normalizeUserNavModules,
  patchUserNavModule,
  type HomeToolkitChipsConfig,
  type UserNavModule,
} from './components/scheme/userNavModules';
import useSettingsStore from '../../store/settings';
import useAuthStore from '../../store/auth';
import { canViewAdminPlugin } from '../../constants/adminMenuPermissions';
import { PluginStorageConfigTab, INDEPENDENT_STORAGE_PLUGINS, PLUGIN_STORAGE_HINTS } from './shared/PluginStorageConfigTab';
import { STORAGE_PROVIDERS, getStorageProvider } from '../../components/Storage';
import PlaygroundLegacyModelsTab from './Playground/components/PlaygroundLegacyModelsTab';
import PlaygroundLegacySchemesTab from './Playground/components/PlaygroundLegacySchemesTab';
import { PlaygroundAdvancedNodesTab, type AdvancedNodesConfig } from './Playground/components/PlaygroundAdvancedNodesTab';
import { PlaygroundAgentConfigTab } from './Playground/components/PlaygroundAgentConfigTab';
import MarketplaceTrendingTab from './ModelMarketplace/MarketplaceTrendingTab';
import MarketplacePriceHistoryTab from './ModelMarketplace/MarketplacePriceHistoryTab';
import MarketplaceAvailabilityTab from './ModelMarketplace/MarketplaceAvailabilityTab';
import MarketplaceUserViewTab from './ModelMarketplace/MarketplaceUserViewTab';
import {
  normalizePriceHistoryConfig,
  type PriceHistoryConfig,
} from './ModelMarketplace/priceHistoryConfig';
import {
  normalizeAvailabilityConfig,
  type MarketplaceAvailabilityConfig,
} from './ModelMarketplace/availabilityConfig';
import { useTranslation } from 'react-i18next';
import { formatApiDateTime } from '../../utils/timedisplay';

// ── 物理级完全解耦动态插件扫描 ──
const [invalidateStorageStatsCache] = Object.values(import.meta.glob<() => void>(
  './Playground_2026/utils/storageQuota.ts',
  { eager: true, import: 'invalidateStorageStatsCache' },
));
const dynamicMeta = import.meta.glob('./**/plugin_meta.ts', { eager: true });
const dynamicPlugins: Record<
  string,
  {
    name: string;
    title: string;
    component?: () => Promise<any>;
    tabs?: { key: string; label: string; component: () => Promise<any> }[];
  }
> = {};

Object.entries(dynamicMeta).forEach(([path, module]: [string, any]) => {
  const meta = module.default;
  if (meta && meta.name) {
    dynamicPlugins[meta.name] = meta;
  }
});

// ── 插件组件动态加载（各插件均可独立移除，删除对应目录后自动降级为「该插件模块暂未安装」） ──
const safeLazy = (loader: () => Promise<any>) =>
  React.lazy(() =>
    loader().catch(() => ({ default: () => <div style={{ padding: 40, textAlign: 'center', color: '#999' }}>该插件模块暂未安装</div> }))
  );

const ModelPortalManager = React.lazy(() => import('./ModelMarketHome/PortalManager'));

/** 按 tab key 缓存 lazy，避免父组件重渲染时换类型导致误卸载 */
const lazyByKey = new Map<string, React.LazyExoticComponent<React.ComponentType<any>>>();
const cachedLazy = (key: string, loader: () => Promise<any>) => {
  let Comp = lazyByKey.get(key);
  if (!Comp) {
    Comp = safeLazy(loader);
    lazyByKey.set(key, Comp);
  }
  return Comp;
};

/** 插件组件包装器：Suspense + 降级 */
const PluginModule: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <Suspense fallback={<div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', minHeight: 400, height: '100%' }}><Spin size="large" /></div>}>{children}</Suspense>
);




const { Title, Text } = Typography;

interface StorageConfig {
  default_provider?: string;
  is_configured: boolean;
  own_configured?: boolean;
  global_configured?: boolean;
  global_provider?: string;
  global_bucket?: string;
  global_endpoint?: string;
  global_region?: string;
  global_path_prefix?: string;
  [key: string]: any;
}





// ── 插件图标映射（各插件均可独立移除，未匹配时使用默认图标 AppstoreOutlined） ──
const pluginIcons: Record<string, React.ReactNode> = {
  asset_manager: <PictureOutlined style={{ fontSize: 20 }} />,
  asset_manager_intl: <PictureOutlined style={{ fontSize: 20 }} />,
  team_marketing: <TeamOutlined style={{ fontSize: 20 }} />,
  playground: <ExperimentOutlined style={{ fontSize: 20 }} />,
  playground_2026: <ExperimentOutlined style={{ fontSize: 20 }} />,

  model_marketplace: <ShopOutlined style={{ fontSize: 20 }} />,
  site_icons: <AppstoreOutlined style={{ fontSize: 20 }} />,

  site_portal: <HomeOutlined style={{ fontSize: 20 }} />,
  model_market_home: <HomeOutlined style={{ fontSize: 20 }} />,
  site_portal_pro: <HomeOutlined style={{ fontSize: 20 }} />,
  docs_api: <BookOutlined style={{ fontSize: 20 }} />,
  comfyui_bridge: <VideoCameraOutlined style={{ fontSize: 20 }} />,
  content_security: <SafetyCertificateOutlined style={{ fontSize: 20 }} />,
  mobile_app: <MobileOutlined style={{ fontSize: 20 }} />,
  marketing_membership: <CreditCardOutlined style={{ fontSize: 20 }} />,
  support_tickets: <CustomerServiceOutlined style={{ fontSize: 20 }} />,
  logs_archive: <HistoryOutlined style={{ fontSize: 20 }} />,
  hub_connector: <GlobalOutlined style={{ fontSize: 20 }} />,
  mcp_service: <ApiOutlined style={{ fontSize: 20 }} />,
  site_advanced_api: <ApiOutlined style={{ fontSize: 20 }} />,
  tkeapi_model_source: <CloudServerOutlined style={{ fontSize: 20 }} />,
  api_hosting: <ApiOutlined style={{ fontSize: 20 }} />,
  third_party_forward_rules: <ApiOutlined style={{ fontSize: 20 }} />,
  third_party_storage: <CloudServerOutlined style={{ fontSize: 20 }} />,
};

const PluginConfigInner: React.FC = () => {
  const { t } = useTranslation(['translation', 'playground_2026', 'mcp_service']);
  const { themeMode } = useThemeStore();
  const _isLight = themeMode === 'light';
  const { message } = App.useApp();
  const { name } = useParams<{ name: string }>();
  const isMarketHome = name === 'model_market_home';
  const isMarketPlugin = isMarketHome || name === 'model_marketplace';
  const isPg2026 = name === 'playground_2026';
  const pg2026T = (k: string, fb: string, opt?: Record<string, any>) =>
    isPg2026 ? t(`playground_2026:${k}`, { defaultValue: fb, ...opt }) : fb;
  const navigate = useNavigate();
  const location = useLocation();
  const { settings } = useSettingsStore();
  const currentUser = useAuthStore((s) => s.user);
  const canViewPlugin = !!name && canViewAdminPlugin(currentUser, name);
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const [plugin, setPlugin] = useState<Plugin | null>(null);
  const [levels, setLevels] = useState<UserLevel[]>([]);
  const [loading, setLoading] = useState(true);
  const [toggling, setToggling] = useState(false);
  const [saving, setSaving] = useState(false);
  const merchantSettingsRef = useRef<{ save: () => Promise<void> }>(null);
  const [isAllLevels, setIsAllLevels] = useState(true);
  const [selectedLevels, setSelectedLevels] = useState<string[]>([]);
  const [levelQuotas, setLevelQuotas] = useState<Record<string, number>>({});
  const [defaultQuota, setDefaultQuota] = useState<number>(100);
  const [levelMaxFolders, setLevelMaxFolders] = useState<Record<string, number>>({});
  const [defaultMaxFolders, setDefaultMaxFolders] = useState<number>(20);
  const [levelMaxFilesPerFolder, setLevelMaxFilesPerFolder] = useState<Record<string, number>>({});
  const [defaultMaxFilesPerFolder, setDefaultMaxFilesPerFolder] = useState<number>(100);
  const [levelMaxProjects, setLevelMaxProjects] = useState<Record<string, number>>({});
  const [defaultMaxProjects, setDefaultMaxProjects] = useState<number>(3);
  const [levelMaxAssets, setLevelMaxAssets] = useState<Record<string, number>>({});
  const [defaultMaxAssets, setDefaultMaxAssets] = useState<number>(10);
  /** 站点高级API接口：默认与按用户等级单独配置的账户权限密钥数量上限 */
  const [defaultMaxAccountKeys, setDefaultMaxAccountKeys] = useState<number>(3);
  const [levelMaxAccountKeys, setLevelMaxAccountKeys] = useState<Record<string, number | null>>({});
  /** 创作中心2026：单个工作流节点上限 */
  const [workflowNodeLimit, setWorkflowNodeLimit] = useState<number>(200);
  /** 创作中心2026：用户端左侧功能菜单（顺序即展示顺序） */
  const [userNavModules, setUserNavModules] = useState<UserNavModule[]>(() => defaultUserNavModules());
  /** 创作中心2026：首页提示词输入框顶部功能开放状态 */
  const [homeToolkitChips, setHomeToolkitChips] = useState<HomeToolkitChipsConfig>(() => defaultHomeToolkitChips());
  const workflowNav = userNavModules.find((m) => m.id === 'workflow');
  const workflowEnabled = !!workflowNav?.enabled;
  const workflowMenuTitle = workflowNav?.title || '';
  const imageEditNav = userNavModules.find((m) => m.id === 'image_edit');
  const imageEditEnabled = !!imageEditNav?.enabled;
  const setImageEditEnabled = (checked: boolean) => {
    setUserNavModules((prev) => patchUserNavModule(prev, 'image_edit', { enabled: checked }));
  };
  /** 创作中心2026：登录后进入创作中心主页 */
  const [siteDefaultEnabled, setSiteDefaultEnabled] = useState(false);
  const [videoEditEnabled, setVideoEditEnabled] = useState(false);
  const [lipsyncEnabled, setLipsyncEnabled] = useState(false);
  const [mcpServicePluginEnabled, setMcpServicePluginEnabled] = useState(false);
  const [savingImageEditConfig, setSavingImageEditConfig] = useState(false);
  const [showInPlaygroundPrompt, setShowInPlaygroundPrompt] = useState<boolean>(false);
  const [docsApiAllowGuest, setDocsApiAllowGuest] = useState<boolean>(false);
  const [mcpGuideEnabled, setMcpGuideEnabled] = useState<boolean>(true);
  const [mcpOauthStats, setMcpOauthStats] = useState<{ clients: number; active_sessions: number; expired_records: number }>({
    clients: 0,
    active_sessions: 0,
    expired_records: 0,
  });
  const [cleaningMcpOAuth, setCleaningMcpOAuth] = useState<boolean>(false);
  const [showInAdminMenu, setShowInAdminMenu] = useState(false);
  const [adminMenuSort, setAdminMenuSort] = useState(0);
  const [adminMenuTitle, setAdminMenuTitle] = useState('');
  const [adminMenuDefaultTab, setAdminMenuDefaultTab] = useState('');

  // 管理员等级（系统增强插件与模型广场模块访问权限使用）
  const [adminGroups, setAdminGroups] = useState<{ id: number; name: string; description?: string }[]>([]);
  const [selectedAdminGroups, setSelectedAdminGroups] = useState<number[]>([]);
  const [isAllAdminGroups, setIsAllAdminGroups] = useState(true);
  const [mpIsAllAdminLevels, setMpIsAllAdminLevels] = useState(true);
  const [mpSelectedAdminLevels, setMpSelectedAdminLevels] = useState<number[]>([]);
  const [mpLevelSwitchEnabled, setMpLevelSwitchEnabled] = useState<boolean>(true);
  const [mpAdminLevelSwitchRule, setMpAdminLevelSwitchRule] = useState<string>('all');
  const [mpUserLevelSwitchRule, setMpUserLevelSwitchRule] = useState<string>('none');
  const [savingMpLevelSwitch, setSavingMpLevelSwitch] = useState<boolean>(false);

  // 存储配置
  const [storageConfig, setStorageConfig] = useState<StorageConfig | null>(null);
  const [storageForm] = Form.useForm();
  const [savingStorage, setSavingStorage] = useState(false);
  const [activeTabKey, setActiveTabKey] = useState(() => {
    const hash = window.location.hash.replace('#', '');
    const tabs = getPluginAdminTabs(name || '', name ? dynamicPlugins[name] : undefined, (k, fb) => t(k, { defaultValue: fb }));
    if (tabs.some((t) => t.key === hash)) return hash;
    return tabs[0]?.key ?? 'basic';
  });

  useEffect(() => {
    if (!name) return;
    const hash = location.hash.replace('#', '');
    const tabs = getPluginAdminTabs(name, dynamicPlugins[name], (k, fb) => t(k, { defaultValue: fb }));
    if (tabs.some((t) => t.key === hash)) {
      setActiveTabKey(hash);
      return;
    }
    setActiveTabKey(tabs[0]?.key ?? 'basic');
  }, [name, location.hash, t]);

  // 栏目文章重置计数器（点击或切换到「栏目文章」Tab 时，重置到默认初始页面：栏目分类管理）
  const [articleTabResetKey, setArticleTabResetKey] = useState(0);
  const [basicFeaturesResetKey, setBasicFeaturesResetKey] = useState(0);

  const handleTabClick = (key: string) => {
    if (key === 'article_manager') {
      setArticleTabResetKey(prev => prev + 1);
    }
    if (key === 'playground_basic_features') {
      setBasicFeaturesResetKey(prev => prev + 1);
    }
  };

  const handleTabChange = (key: string) => {
    setActiveTabKey(key);
    window.location.hash = key;
    if (key === 'article_manager') {
      setArticleTabResetKey(prev => prev + 1);
    }
    if (key === 'playground_basic_features') {
      setBasicFeaturesResetKey(prev => prev + 1);
    }
  };



  // ====== 模型创作中心 (Playground) 配置 Tab ======
  const [pgModels, setPgModels] = useState<any[]>([]);
  const [pgAdvancedNodes, setPgAdvancedNodes] = useState<AdvancedNodesConfig>({
    enabled: false,
    preview_enabled: true,
    volc_enhance_enabled: false,
    director_enabled: false,
    presets_enabled: false,
    prompt_enabled: true,
    ai_video_enabled: true,
    ai_super_reality_enabled: true,
    ai_image_enabled: true,
    ai_audio_enabled: true,
    asset_enabled: true,
    opbar_enabled: true,
    opbar_node_shortcuts_enabled: true,
    opbar_move_enabled: true,
    opbar_section_enabled: true,
    opbar_auto_layout_enabled: true,
    opbar_shortcuts_enabled: true,
    opbar_ai_image_enabled: true,
    opbar_ai_video_enabled: true,
    opbar_ai_super_reality_enabled: true,
    opbar_prompt_enabled: true,
    opbar_asset_enabled: true,
    opbar_director_enabled: true,
    ui_dag_run_enabled: true,
    ui_template_io_enabled: true,
    ui_rail_nodes_enabled: true,
    ui_rail_assets_enabled: true,
    ui_canvas_settings_enabled: true,
    ui_minimap_enabled: true,
    ui_multi_toolbar_enabled: true,
    ui_empty_guide_enabled: true,
    ui_empty_blank_canvas_enabled: true,
    ui_empty_ai_image_enabled: true,
    ui_empty_ai_video_enabled: true,
    ui_empty_ai_super_reality_enabled: true,
    ui_empty_prompt_enabled: true,
    ui_empty_asset_enabled: true,
    ui_empty_director_enabled: true,
    agent_enabled: false,
    unified_limit_enabled: false,
    unified_limit_value: 10,
    preview_limit: 10,
    prompt_limit: 10,
    ai_video_limit: 10,
    ai_image_limit: 10,
    agent_limit: 10,
    volc_enhance_limit: 10,
    instance_limit: 50,
    agent_mode_enabled: false,
    agent_video_mode: 'track',
    agent_welcome_title: '',
    agent_welcome_desc: '',
    agent_system_prompt: '',
    agent_preset_prompts: [],
    agent_chat_models: [],
  });
  const [volcEnhancePluginActive, setVolcEnhancePluginActive] = useState<boolean>(false);
  const [pgSchemes, setPgSchemes] = useState<any[]>([]);
  const [savingPlayground, setSavingPlayground] = useState(false);
  const [savingWorkflowConfig, setSavingWorkflowConfig] = useState(false);
  const [pgDefaultModelMids, setPgDefaultModelMids] = useState<string[]>([]);
  // 分类过滤
  const [pgProvidersStats, setPgProvidersStats] = useState<any[]>([]);
  const [pgApiProvidersStats, setPgApiProvidersStats] = useState<any[]>([]);
  const [pgTypesStats, setPgTypesStats] = useState<any[]>([]);
  const [pgModelTypes, setPgModelTypes] = useState<{ id: number; name: string; default_features: string[] }[]>([]);
  const [pgVoiceCatalogs, setPgVoiceCatalogs] = useState<VoiceCatalogs>(() => getCachedVoiceCatalogs() || {});
  const [pgUserLevels, setPgUserLevels] = useState<{ id: number; name: string }[]>([]);
  const [pgVisibleUserProfiles, setPgVisibleUserProfiles] = useState<Record<string, string>>({});

  // ====== 模型广场管理 (Model Marketplace) 配置 ======
  const [mpModels, setMpModels] = useState<any[]>([]);
  const [savingMarketplace, setSavingMarketplace] = useState(false);
  const [mpDisplayMode, setMpDisplayMode] = useState<'whitelist' | 'blacklist'>('whitelist');
  const [mpShowHaChannelPricing, setMpShowHaChannelPricing] = useState<boolean>(true);
  const [mpAllowGuest, setMpAllowGuest] = useState<boolean>(false);
  const [mpAdminOpenAll, setMpAdminOpenAll] = useState<boolean>(true);
  const [mpOpenAllLevelIds, setMpOpenAllLevelIds] = useState<(number | string)[] | undefined>(undefined);
  const [mpDisabledLevelIds, setMpDisabledLevelIds] = useState<(number | string)[]>([MP_GUEST_LEVEL_ID]);
  const [mpTrendingConfig, setMpTrendingConfig] = useState<any>({ enabled: false, hero: {}, sections: [] });
  const [mpPriceHistoryConfig, setMpPriceHistoryConfig] = useState<PriceHistoryConfig>(() =>
    normalizePriceHistoryConfig(),
  );
  const [mpAvailabilityConfig, setMpAvailabilityConfig] = useState<MarketplaceAvailabilityConfig>(() =>
    normalizeAvailabilityConfig(),
  );

  const fetchMarketplaceConfig = async () => {
    try {
      const res = await (request.get(`/plugins/${name}/marketplace-models`) as Promise<any>);
      if (res.models) {
        const sorted = [...res.models].sort((a, b) => (Number(b.mp_sort_order) || 0) - (Number(a.mp_sort_order) || 0));
        setMpModels(sorted);
      }
      if (res.display_mode) setMpDisplayMode(res.display_mode);
      if (res.show_ha_channel_pricing !== undefined) {
        setMpShowHaChannelPricing(Boolean(res.show_ha_channel_pricing));
      }
      if (res.admin_open_all !== undefined) {
        setMpAdminOpenAll(Boolean(res.admin_open_all));
      }
      if (Array.isArray(res.open_all_level_ids)) {
        setMpOpenAllLevelIds(res.open_all_level_ids.map((lv: any) => normalizeMpLevelId(lv)));
      }
      if (Array.isArray(res.disabled_level_ids)) {
        const normalized = res.disabled_level_ids.map((lv: any) => normalizeMpLevelId(lv));
        setMpDisabledLevelIds(normalized);
      } else if (res.allow_guest !== undefined) {
        setMpDisabledLevelIds(res.allow_guest ? [] : [MP_GUEST_LEVEL_ID]);
      }
      if (res.allow_guest !== undefined) {
        setMpAllowGuest(res.allow_guest);
      }
      if (res.trending_config) {
        setMpTrendingConfig(res.trending_config);
      }
      if (res.price_history_config) {
        setMpPriceHistoryConfig(normalizePriceHistoryConfig(res.price_history_config));
      }
      if (res.availability_config) {
        setMpAvailabilityConfig(normalizeAvailabilityConfig(res.availability_config));
      }
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    if (canViewPlugin && name === 'model_marketplace') {
      fetchMarketplaceConfig();
    }
  }, [name, canViewPlugin]);

  const persistModelPageSort = async (id: number | string, sort: number) => {
    await request.put(`/models/${id}`, { sort_order: sort });
  };

  const handleSaveMarketplaceConfig = async () => {
    try {
      setSavingMarketplace(true);
      const normalizedDisabledIds = (mpDisabledLevelIds || []).map((lv: any) => normalizeMpLevelId(lv));
      const payload = {
        display_mode: mpDisplayMode,
        show_ha_channel_pricing: mpShowHaChannelPricing,
        admin_open_all: mpAdminOpenAll,
        ...(Array.isArray(mpOpenAllLevelIds)
          ? { open_all_level_ids: mpOpenAllLevelIds.map((lv: any) => normalizeMpLevelId(lv)) }
          : {}),
        disabled_level_ids: normalizedDisabledIds,
        trending_config: mpTrendingConfig,
        price_history_config: mpPriceHistoryConfig,
        availability_config: mpAvailabilityConfig,
        models: mpModels.map(m => ({
          id: typeof m.id === 'string' && /^\d+$/.test(m.id) && Number.isSafeInteger(Number(m.id)) ? Number(m.id) : m.id,
          enabled: !!m.mp_enabled,
          sort_order: Number(m.mp_sort_order) || 0,
          description: m.mp_description || '',
          description_en: m.mp_description_en || '',
          level_ids: (m.mp_level_ids || []).map((lv: any) => normalizeMpLevelId(lv)),
          level_mode: m.mp_level_mode === 'include' ? 'include' : 'exclude',
        }))
      };
      await request.post(`/plugins/${name}/marketplace-models`, payload);
      invalidateAdminPluginsCache();
      invalidateActivePluginsCache();
      invalidateCoalesce('pg2026:public-config-and-user-configs');
    } catch (e) {
      console.error(e);
      message.error('保存模型广场配置失败');
    } finally {
      setSavingMarketplace(false);
    }
  };

  const handleMpOpenAllLevelIdsChange = async (levelIds: (number | string)[]) => {
    const normalized = (levelIds || []).map((lv: any) => normalizeMpLevelId(lv));
    const prevIds = mpOpenAllLevelIds;
    setMpAdminOpenAll(true);
    setMpOpenAllLevelIds(normalized);
    try {
      await request.post('/plugins/model_marketplace/marketplace-models', {
        admin_open_all: true,
        open_all_level_ids: normalized,
      });
      invalidateAdminPluginsCache();
      invalidateActivePluginsCache();
      invalidateCoalesce('pg2026:public-config-and-user-configs');
    } catch (e) {
      console.error(e);
      message.error('更新不受限制查看等级失败');
      setMpOpenAllLevelIds(prevIds);
    }
  };

  const handleMpSortChange = async (id: number | string, sort: number) => {
    const prev = mpModels;
    setMpModels(list => list.map(m => String(m.id) === String(id) ? { ...m, mp_sort_order: sort } : m));
    try {
      await persistModelPageSort(id, sort);
      message.success('排序已保存');
    } catch (e) {
      console.error(e);
      setMpModels(prev);
      message.error('排序保存失败');
    }
  };

  const handleMpDescChange = (id: number | string, desc: string, language: 'zh' | 'en' = 'zh') => {
    const field = language === 'en' ? 'mp_description_en' : 'mp_description';
    setMpModels(prev => prev.map(m => String(m.id) === String(id) ? { ...m, [field]: desc } : m));
  };

  const fetchPlaygroundConfigBase = async () => {
    try {
      const res = await (request.get(`/plugins/${name}/playground-config`) as Promise<any>);
      if (res.models) {
        const sorted = [...res.models].sort(
          (a, b) => (b.pg_sort_order || 0) - (a.pg_sort_order || 0) || (Number(b.id) || 0) - (Number(a.id) || 0),
        );
        setPgModels(sorted);
      }
      if (res.schemes) setPgSchemes(res.schemes);
      if (Array.isArray(res.mp_disabled_level_ids)) {
        setMpDisabledLevelIds(res.mp_disabled_level_ids.map((lv: any) => normalizeMpLevelId(lv)));
      }
      if (name === 'playground_2026') {
        void fetchVoiceCatalogs().then(setPgVoiceCatalogs).catch(() => undefined);
      }
      if (Array.isArray(res.user_levels)) {
        setPgUserLevels(res.user_levels);
      }
      if (res.visible_user_profiles && typeof res.visible_user_profiles === 'object') {
        setPgVisibleUserProfiles(res.visible_user_profiles);
      }
      if (Array.isArray(res.model_types)) {
        setPgModelTypes(res.model_types.map((t: any) => ({
          id: t.id,
          name: t.name || '',
          default_features: (t.name || '').includes('图片')
            ? imageFeatureOptions(parseFeatureAttrList(t.default_features))
            : parseFeatureAttrList(t.default_features),
        })));
      }
      if (res.default_model_mids) {
        let midsArray: string[] = [];
        if (Array.isArray(res.default_model_mids)) {
          midsArray = res.default_model_mids;
        } else if (typeof res.default_model_mids === 'object' && res.default_model_mids !== null) {
          midsArray = Object.values(res.default_model_mids).filter(v => typeof v === 'string') as string[];
        }
        setPgDefaultModelMids(midsArray);
      }
      if (res.advanced_nodes) {
        setPgAdvancedNodes(prev => ({
          ...prev,
          ...res.advanced_nodes,
          enabled: !!res.advanced_nodes.enabled,
          preview_enabled: res.advanced_nodes.preview_enabled !== false,
          prompt_enabled: res.advanced_nodes.prompt_enabled !== false,
          ai_video_enabled: res.advanced_nodes.ai_video_enabled !== false,
          ai_super_reality_enabled: res.advanced_nodes.ai_super_reality_enabled !== false,
          ai_image_enabled: res.advanced_nodes.ai_image_enabled !== false,
          ai_audio_enabled: res.advanced_nodes.ai_audio_enabled !== false,
          asset_enabled: res.advanced_nodes.asset_enabled !== false,
          opbar_enabled: res.advanced_nodes.opbar_enabled !== false,
          opbar_node_shortcuts_enabled: res.advanced_nodes.opbar_node_shortcuts_enabled !== false,
          opbar_move_enabled: res.advanced_nodes.opbar_move_enabled !== false,
          opbar_section_enabled: res.advanced_nodes.opbar_section_enabled !== false,
          opbar_auto_layout_enabled: res.advanced_nodes.opbar_auto_layout_enabled !== false,
          opbar_shortcuts_enabled: res.advanced_nodes.opbar_shortcuts_enabled !== false,
          opbar_ai_image_enabled: res.advanced_nodes.opbar_ai_image_enabled !== false,
          opbar_ai_video_enabled: res.advanced_nodes.opbar_ai_video_enabled !== false,
          opbar_ai_super_reality_enabled: res.advanced_nodes.opbar_ai_super_reality_enabled !== false,
          opbar_prompt_enabled: res.advanced_nodes.opbar_prompt_enabled !== false,
          opbar_asset_enabled: res.advanced_nodes.opbar_asset_enabled !== false,
          opbar_director_enabled: res.advanced_nodes.opbar_director_enabled !== false,
          ui_dag_run_enabled: res.advanced_nodes.ui_dag_run_enabled !== false,
          ui_template_io_enabled: res.advanced_nodes.ui_template_io_enabled !== false,
          ui_rail_nodes_enabled: res.advanced_nodes.ui_rail_nodes_enabled !== false,
          ui_rail_assets_enabled: res.advanced_nodes.ui_rail_assets_enabled !== false,
          ui_canvas_settings_enabled: res.advanced_nodes.ui_canvas_settings_enabled !== false,
          ui_minimap_enabled: res.advanced_nodes.ui_minimap_enabled !== false,
          ui_multi_toolbar_enabled: res.advanced_nodes.ui_multi_toolbar_enabled !== false,
          ui_empty_guide_enabled: res.advanced_nodes.ui_empty_guide_enabled !== false,
          ui_empty_blank_canvas_enabled: res.advanced_nodes.ui_empty_blank_canvas_enabled !== false,
          ui_empty_ai_image_enabled: res.advanced_nodes.ui_empty_ai_image_enabled !== false,
          ui_empty_ai_video_enabled: res.advanced_nodes.ui_empty_ai_video_enabled !== false,
          ui_empty_ai_super_reality_enabled: res.advanced_nodes.ui_empty_ai_super_reality_enabled !== false,
          ui_empty_prompt_enabled: res.advanced_nodes.ui_empty_prompt_enabled !== false,
          ui_empty_asset_enabled: res.advanced_nodes.ui_empty_asset_enabled !== false,
          ui_empty_director_enabled: res.advanced_nodes.ui_empty_director_enabled !== false,
          agent_enabled: !!res.advanced_nodes.agent_enabled,
          director_enabled: !!res.advanced_nodes.director_enabled,
          presets_enabled: !!res.advanced_nodes.presets_enabled,
          agent_mode_enabled: !!res.advanced_nodes.agent_mode_enabled,
          agent_preset_prompts: Array.isArray(res.advanced_nodes.agent_preset_prompts) ? res.advanced_nodes.agent_preset_prompts : [],
          agent_chat_models: res.advanced_nodes.agent_chat_models || [],
        }));
        setVolcEnhancePluginActive(!!res.advanced_nodes.volc_enhance_plugin_active);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const fetchPgClassificationsStats = async () => {
    try {
      const resp = await (request.get('/classifications/stats') as any);
      setPgProvidersStats(resp.providers || []);
      setPgApiProvidersStats(resp.api_providers || []);
      setPgTypesStats(resp.types || []);
    } catch (e) {
      console.error(e);
    }
  };

  const isPlaygroundLike = name === 'playground' || name === 'playground_2026';

  useEffect(() => {
    if (canViewPlugin && isPlaygroundLike) {
      fetchPlaygroundConfigBase();
    }
  }, [name, canViewPlugin]);

  // Playground: 等级被选中时，将其配额初始化为当前全局默认值的快照（确保等级配额与全局默认互不影响）
  useEffect(() => {
    if (!isPlaygroundLike || isAllLevels || levels.length === 0) return;
    let changed = false;
    const nq = { ...levelQuotas }, np = { ...levelMaxProjects }, na = { ...levelMaxAssets };
    for (const lv of levels) {
      const key = lv.id.toString();
      if (!selectedLevels.includes(key) && !selectedLevels.includes(lv.group_key)) continue;
      if (nq[key] == null) { nq[key] = defaultQuota; changed = true; }
      if (np[key] == null) { np[key] = defaultMaxProjects; changed = true; }
      if (na[key] == null) { na[key] = defaultMaxAssets; changed = true; }
    }
    if (changed) {
      setLevelQuotas(nq);
      setLevelMaxProjects(np);
      setLevelMaxAssets(na);
    }
  }, [selectedLevels, levels]);

  useEffect(() => {
    if (canViewPlugin && (isPlaygroundLike || name === 'model_marketplace')) {
      fetchPgClassificationsStats();
    }
  }, [name, canViewPlugin]);

  const buildPlaygroundModelsPayload = (models: any[]) => models.map(m => ({
    id: m.id,
    mid: m.mid || '',
    enabled: m.pg_enabled,
    scheme_id: m.pg_scheme_id || null,
    ...(name === 'playground_2026'
      ? {
          scheme_unbound: !!m.pg_scheme_unbound,
          display_mode: m.pg_display_mode || 'follow_marketplace',
        }
      : {}),
    param_overrides: m.pg_param_overrides || null,
    io_overrides: m.pg_io_overrides || null,
    sort_order: m.pg_sort_order || 0,
    ...(name === 'playground_2026' && featureKindFromTypeName(m.type_name) ? {
      feature_attributes: parseFeatureAttrList(m.feature_attributes),
      feature_keys: Array.isArray(m.pg_feature_keys) ? m.pg_feature_keys : [],
    } : {}),
    ...(name === 'playground_2026' && featureKindFromTypeName(m.type_name) === 'image' && m.pg_image_special_params && typeof m.pg_image_special_params === 'object' ? {
      image_special_params: m.pg_image_special_params,
    } : {}),
    ...(name === 'playground_2026' && featureKindFromTypeName(m.type_name) === 'chat' ? {
      ...(typeof m.pg_input_protocol === 'string' && m.pg_input_protocol
        ? { input_protocol: m.pg_input_protocol }
        : {}),
      ...(typeof m.pg_thinking_profile === 'string' && m.pg_thinking_profile
        ? { thinking_profile: m.pg_thinking_profile }
        : {}),
    } : {}),
    ...(name === 'playground_2026' && (featureKindFromTypeName(m.type_name) === 'image' || featureKindFromTypeName(m.type_name) === 'video') ? {
      prompt_optimize: m.pg_prompt_optimize && typeof m.pg_prompt_optimize === 'object' ? m.pg_prompt_optimize : null,
    } : {}),
    ...(name === 'playground_2026' && pgSchemes.find((s: any) => s.id === m.pg_scheme_id)?.type === 'audio' ? {
      voice_library: m.pg_voice_library && typeof m.pg_voice_library === 'object' ? m.pg_voice_library : null,
    } : {}),
  }));

  /** 统一构造 2026 工作流（画布节点 + 底部工具栏 + 界面配置）保存载荷，杜绝多处散落漏字段 */
  const buildPg2026WorkflowFlagsPayload = () => ({
    preview_enabled: pgAdvancedNodes.preview_enabled !== false,
    volc_enhance_enabled: !!pgAdvancedNodes.volc_enhance_enabled,
    director_enabled: !!pgAdvancedNodes.director_enabled,
    presets_enabled: !!pgAdvancedNodes.presets_enabled,
    prompt_enabled: pgAdvancedNodes.prompt_enabled !== false,
    ai_video_enabled: pgAdvancedNodes.ai_video_enabled !== false,
    ai_super_reality_enabled: pgAdvancedNodes.ai_super_reality_enabled !== false,
    ai_image_enabled: pgAdvancedNodes.ai_image_enabled !== false,
    ai_audio_enabled: pgAdvancedNodes.ai_audio_enabled !== false,
    asset_enabled: pgAdvancedNodes.asset_enabled !== false,
    opbar_enabled: pgAdvancedNodes.opbar_enabled !== false,
    opbar_node_shortcuts_enabled: pgAdvancedNodes.opbar_node_shortcuts_enabled !== false,
    opbar_move_enabled: pgAdvancedNodes.opbar_move_enabled !== false,
    opbar_section_enabled: pgAdvancedNodes.opbar_section_enabled !== false,
    opbar_auto_layout_enabled: pgAdvancedNodes.opbar_auto_layout_enabled !== false,
    opbar_shortcuts_enabled: pgAdvancedNodes.opbar_shortcuts_enabled !== false,
    opbar_ai_image_enabled: pgAdvancedNodes.opbar_ai_image_enabled !== false,
    opbar_ai_video_enabled: pgAdvancedNodes.opbar_ai_video_enabled !== false,
    opbar_ai_super_reality_enabled: pgAdvancedNodes.opbar_ai_super_reality_enabled !== false,
    opbar_prompt_enabled: pgAdvancedNodes.opbar_prompt_enabled !== false,
    opbar_asset_enabled: pgAdvancedNodes.opbar_asset_enabled !== false,
    opbar_director_enabled: pgAdvancedNodes.opbar_director_enabled !== false,
    ui_dag_run_enabled: pgAdvancedNodes.ui_dag_run_enabled !== false,
    ui_template_io_enabled: pgAdvancedNodes.ui_template_io_enabled !== false,
    ui_rail_nodes_enabled: pgAdvancedNodes.ui_rail_nodes_enabled !== false,
    ui_rail_assets_enabled: pgAdvancedNodes.ui_rail_assets_enabled !== false,
    ui_canvas_settings_enabled: pgAdvancedNodes.ui_canvas_settings_enabled !== false,
    ui_minimap_enabled: pgAdvancedNodes.ui_minimap_enabled !== false,
    ui_multi_toolbar_enabled: pgAdvancedNodes.ui_multi_toolbar_enabled !== false,
    ui_empty_guide_enabled: pgAdvancedNodes.ui_empty_guide_enabled !== false,
    ui_empty_blank_canvas_enabled: pgAdvancedNodes.ui_empty_blank_canvas_enabled !== false,
    ui_empty_ai_image_enabled: pgAdvancedNodes.ui_empty_ai_image_enabled !== false,
    ui_empty_ai_video_enabled: pgAdvancedNodes.ui_empty_ai_video_enabled !== false,
    ui_empty_ai_super_reality_enabled: pgAdvancedNodes.ui_empty_ai_super_reality_enabled !== false,
    ui_empty_prompt_enabled: pgAdvancedNodes.ui_empty_prompt_enabled !== false,
    ui_empty_asset_enabled: pgAdvancedNodes.ui_empty_asset_enabled !== false,
    ui_empty_director_enabled: pgAdvancedNodes.ui_empty_director_enabled !== false,
  });

  /** 创作中心 2026：方案/调参/IO/特性确认后立刻落库，不再依赖「保存全部配置」 */
  const handleSavePlaygroundConfig = async () => {
    try {
      setSavingPlayground(true);
      const payload = {
        default_model_mids: pgDefaultModelMids,
        models: buildPlaygroundModelsPayload(pgModels),
        advanced_nodes: name === 'playground_2026'
          ? {
              // 2026 已移除「高级节点配置 / AI智能体配置」Tab：总节点引擎默认开启；限额走 workflow_node_limit
              enabled: true,
              ...buildPg2026WorkflowFlagsPayload(),
              agent_enabled: false,
            }
          : {
              ...pgAdvancedNodes,
              preview_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.preview_limit,
              prompt_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.prompt_limit,
              ai_video_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.ai_video_limit,
              ai_image_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.ai_image_limit,
              agent_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.agent_limit,
              volc_enhance_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.volc_enhance_limit,
              instance_limit: pgAdvancedNodes.unified_limit_enabled ? pgAdvancedNodes.unified_limit_value : pgAdvancedNodes.instance_limit,
            },
      };
      await request.post(`/plugins/${name}/playground-config`, payload);
      invalidateCoalesce('pg2026:public-config-and-user-configs');
      message.success(name === 'playground_2026' ? pg2026T('admin_saved', '创作配置保存成功') : '创作配置保存成功');
    } catch (e) {
      console.error(e);
    } finally {
      setSavingPlayground(false);
    }
  };



  // ====== 创作方案列表由 PlaygroundSchemesTab 自治管理 ======
  const [defaultSchemeList, setDefaultSchemeList] = useState<any[]>([]);

  useEffect(() => {
    if (!canViewPlugin) {
      setLoading(false);
      return;
    }
    fetchData();
  }, [name, canViewPlugin]);

  const fetchData = async () => {
    try {
      setLoading(true);
      const [pluginRes, levelRes, storageRes] = await Promise.all([
        fetchAdminPlugins(),
        isMarketHome ? [] : request.get('/user_levels') as any,
        request.get(`/plugins/${name}/storage-config`) as any,
      ]);

      const found = pluginRes.plugins?.find((p: Plugin) => p.name === name);
      if (found) {
        setPlugin(found);
        if ((found as any).mp_allow_guest != null) {
          setDocsApiAllowGuest(!!(found as any).mp_allow_guest);
          if (name === 'model_marketplace') setMpAllowGuest(!!(found as any).mp_allow_guest);
        }
        setShowInAdminMenu(found.show_in_admin_menu === 1);
        setAdminMenuSort(found.admin_menu_sort ?? 0);
        setAdminMenuTitle(found.admin_menu_title ?? '');
        setAdminMenuDefaultTab(found.admin_menu_default_tab ?? '');
        if (found.category === 'system' || found.category === 'system_builtin') {
          // 系统增强插件：解析管理员等级权限
          if (found.allowed_levels === 'all') {
            setIsAllAdminGroups(true);
            setSelectedAdminGroups([]);
          } else {
            const parsedGroups = found.allowed_levels.split(',').filter(Boolean).map(Number).filter((n: number) => !isNaN(n));
            if (parsedGroups.length === 0) {
              setIsAllAdminGroups(true);
              setSelectedAdminGroups([]);
            } else {
              setIsAllAdminGroups(false);
              setSelectedAdminGroups(parsedGroups);
            }
          }
        } else {
          if (found.allowed_levels === 'all') {
            setIsAllLevels(true);
            setSelectedLevels([]);
          } else if (found.allowed_levels === 'none') {
            setIsAllLevels(false);
            setSelectedLevels([]);
          } else {
            setIsAllLevels(false);
            setSelectedLevels(found.allowed_levels.split(',').filter(Boolean));
          }
        }
      }

      if (name === 'mcp_service') {
        try {
          const mcpRes = await (request.get('/plugins/mcp/settings') as Promise<{
            guide_enabled?: boolean;
            oauth_stats?: { clients?: number; active_sessions?: number; expired_records?: number };
          }>);
          setMcpGuideEnabled(mcpRes?.guide_enabled !== false);
          if (mcpRes?.oauth_stats) {
            setMcpOauthStats({
              clients: Number(mcpRes.oauth_stats.clients) || 0,
              active_sessions: Number(mcpRes.oauth_stats.active_sessions) || 0,
              expired_records: Number(mcpRes.oauth_stats.expired_records) || 0,
            });
          }
        } catch { /* 忽略 */ }
      }

      const allLevels = Array.isArray(levelRes) ? levelRes : (levelRes.data || levelRes.levels || []);
      setLevels(allLevels);

      // 系统增强插件：加载管理员等级
      try {
        const agRes = await (request.get('/admin_groups') as any);
        const groups = agRes?.data || agRes || [];
        if (Array.isArray(groups)) setAdminGroups(groups);
      } catch { /* 忽略 */ }

      if (storageRes) {
        setStorageConfig(storageRes);
        if (storageRes.docs_api_allow_guest != null) {
          setDocsApiAllowGuest(storageRes.docs_api_allow_guest);
          if (name === 'model_marketplace') setMpAllowGuest(storageRes.docs_api_allow_guest);
        }
        if (isMarketPlugin) {
          const parseAdminLevelRule = (rawVal: unknown) => {
            const raw = String(rawVal ?? 'all').trim();
            if (!raw || raw.toLowerCase() === 'all') return { isAll: true, selected: [] as number[] };
            if (raw.toLowerCase() === 'none') return { isAll: false, selected: [] as number[] };
            return {
              isAll: false,
              selected: raw
                .split(',')
                .map((s: string) => Number(s.trim()))
                .filter((n: number) => Number.isFinite(n) && n !== 0),
            };
          };
          const accessRule = parseAdminLevelRule(
            storageRes.mp_allowed_admin_levels ?? (found as any)?.mp_allowed_admin_levels ?? 'all',
          );
          setMpIsAllAdminLevels(accessRule.isAll);
          setMpSelectedAdminLevels(accessRule.selected);
          if (name === 'model_marketplace') {
            setMpLevelSwitchEnabled(storageRes.mp_level_switch_enabled !== false);
            setMpAdminLevelSwitchRule(String(storageRes.mp_admin_level_switch_levels ?? 'all'));
            setMpUserLevelSwitchRule(String(storageRes.mp_user_level_switch_levels ?? 'none'));
          }
        }

        // 延迟设置表单值，等待 Tabs 内的 Form 组件渲染完毕
        setTimeout(() => {
          const initialFields: Record<string, string> = {
            default_provider: storageRes.default_provider || 'tos',
          };
          for (const p of STORAGE_PROVIDERS) {
            for (const fk of [
              p.fieldKeys.keyId,
              p.fieldKeys.keySecret,
              p.fieldKeys.endpoint,
              p.fieldKeys.region,
              p.fieldKeys.bucket,
              p.fieldKeys.pathPrefix,
              p.fieldKeys.customDomain,
            ]) {
              initialFields[fk] = String(storageRes[fk] || '');
            }
          }
          storageForm.setFieldsValue(initialFields);
        }, 0);
        if (isMarketHome) return;
        // 加载等级配额 (统一使用 ULID key 即 lv.id.toString())
        if (storageRes.level_quotas) {
          const lq: Record<string, number> = {};
          allLevels.forEach((lv: any) => {
            const key = lv.id.toString();
            lq[key] = storageRes.level_quotas[key] ?? storageRes.level_quotas[lv.group_key];
          });
          setLevelQuotas(lq);
        }
        if (storageRes.default_quota != null) {
          setDefaultQuota(storageRes.default_quota);
        }
        if (storageRes.level_max_folders) {
          const lmf: Record<string, number> = {};
          allLevels.forEach((lv: any) => {
            const key = lv.id.toString();
            lmf[key] = storageRes.level_max_folders[key] ?? storageRes.level_max_folders[lv.group_key];
          });
          setLevelMaxFolders(lmf);
        }
        if (storageRes.default_max_folders != null) {
          setDefaultMaxFolders(storageRes.default_max_folders);
        }
        if (storageRes.level_max_files_per_folder) {
          const lmfpf: Record<string, number> = {};
          allLevels.forEach((lv: any) => {
            const key = lv.id.toString();
            lmfpf[key] = storageRes.level_max_files_per_folder[key] ?? storageRes.level_max_files_per_folder[lv.group_key];
          });
          setLevelMaxFilesPerFolder(lmfpf);
        }
        if (storageRes.default_max_files_per_folder != null) {
          setDefaultMaxFilesPerFolder(storageRes.default_max_files_per_folder);
        }

        if (storageRes.level_max_projects) {
          const lmp: Record<string, number> = {};
          allLevels.forEach((lv: any) => {
            const key = lv.id.toString();
            lmp[key] = storageRes.level_max_projects[key] ?? storageRes.level_max_projects[lv.group_key];
          });
          setLevelMaxProjects(lmp);
        }
        if (storageRes.default_max_projects != null) setDefaultMaxProjects(storageRes.default_max_projects);

        if (storageRes.level_max_assets) {
          const lma: Record<string, number> = {};
          allLevels.forEach((lv: any) => {
            const key = lv.id.toString();
            lma[key] = storageRes.level_max_assets[key] ?? storageRes.level_max_assets[lv.group_key];
          });
          setLevelMaxAssets(lma);
        }
        if (storageRes.default_max_assets != null) setDefaultMaxAssets(storageRes.default_max_assets);
        if (storageRes.default_max_account_keys != null) {
          const parsedDefaultKeys = Number(storageRes.default_max_account_keys);
          setDefaultMaxAccountKeys(
            Number.isFinite(parsedDefaultKeys) && parsedDefaultKeys >= 1 ? parsedDefaultKeys : 3,
          );
        }
        if (storageRes.level_max_account_keys && typeof storageRes.level_max_account_keys === 'object') {
          const lmak: Record<string, number | null> = {};
          allLevels.forEach((lv: UserLevel) => {
            const key = lv.id.toString();
            const raw = storageRes.level_max_account_keys[key] ?? storageRes.level_max_account_keys[lv.group_key];
            if (raw != null && Number(raw) >= 1) {
              lmak[key] = Number(raw);
            }
          });
          setLevelMaxAccountKeys(lmak);
        } else {
          setLevelMaxAccountKeys({});
        }
        if (storageRes.workflow_node_limit != null) {
          setWorkflowNodeLimit(Number(storageRes.workflow_node_limit) || 200);
        }
        if (name === 'playground_2026') {
          setUserNavModules(normalizeUserNavModules(storageRes.user_nav_modules, {
            audioEnabled: storageRes.audio_enabled,
            workflowEnabled: storageRes.workflow_enabled,
            workflowMenuTitle: storageRes.workflow_menu_title,
            imageEditEnabled: storageRes.image_edit_enabled,
          }));
          setHomeToolkitChips(normalizeHomeToolkitChips(storageRes.home_toolkit_chips));
          setSiteDefaultEnabled(storageRes.site_default_enabled === true);
          setVideoEditEnabled(storageRes.video_edit_workbench_enabled === true);
          setLipsyncEnabled(storageRes.lipsync_enabled === true);
          setMcpServicePluginEnabled(storageRes.mcp_service_enabled === true);
        } else if (storageRes.workflow_enabled != null) {
          setUserNavModules(patchUserNavModule(defaultUserNavModules(), 'workflow', {
            enabled: !!storageRes.workflow_enabled,
            title: storageRes.workflow_menu_title || '',
          }));
        }
        if (storageRes.show_in_playground_prompt != null) setShowInPlaygroundPrompt(storageRes.show_in_playground_prompt);
      }


    } catch (error) {
      // 全局拦截器已统一弹出错误提示
    } finally {
      setLoading(false);
    }
  };


  const handleToggle = async (checked: boolean) => {
    if (!plugin || toggling) return;
    setToggling(true);
    try {
      const { disabled_titles } = await request.post<unknown, { disabled_titles?: string[] }>(
        `/plugins/${plugin.name}/toggle`, { is_enabled: checked ? 1 : 0 },
      );
      invalidateActivePluginsCache();
      invalidateAdminPluginsCache();
      message.success(disabled_titles?.length
        ? `已启用「${plugin.title}」，已自动停用${disabled_titles.join('、')}`
        : checked ? '插件已开启' : '插件已关闭');
      await fetchData();
    } catch (error) {
      // 全局拦截器已统一弹出错误提示
    } finally {
      setToggling(false);
    }
  };

  const handleCleanupMcpOAuth = async (revokeAll: boolean) => {
    setCleaningMcpOAuth(true);
    try {
      const res: any = await request.post('/plugins/mcp/oauth/cleanup', { revoke_all: revokeAll });
      if (res?.oauth_stats) {
        setMcpOauthStats({
          clients: Number(res.oauth_stats.clients) || 0,
          active_sessions: Number(res.oauth_stats.active_sessions) || 0,
          expired_records: Number(res.oauth_stats.expired_records) || 0,
        });
      }
      const cleaned = Number(res?.cleaned) || 0;
      message.success(
        t('mcp_service:oauth_cleanup_done', {
          count: cleaned,
          defaultValue: `已清理 ${cleaned} 条记录`,
        }),
      );
    } finally {
      setCleaningMcpOAuth(false);
    }
  };

  // ================= 辅助快捷选择逻辑 =================
  const handleSelectAllLevels = () => {
    const allLvs = levels.map(lv => lv.id.toString());
    setSelectedLevels(allLvs);
  };

  const handleClearAllLevels = () => {
    setSelectedLevels([]);
  };

  const handleSelectAllAdminGroups = () => {
    const allGroups = adminGroups.map(ag => ag.id);
    setSelectedAdminGroups(allGroups);
  };

  const handleClearAllAdminGroups = () => {
    setSelectedAdminGroups([]);
  };

  const handleSelectAllMpAdminLevels = () => {
    setMpSelectedAdminLevels([MP_SUPER_ADMIN_LEVEL_ID, ...adminGroups.map((ag) => ag.id)]);
  };

  const handleClearAllMpAdminLevels = () => {
    setMpSelectedAdminLevels([]);
  };

  const handleSaveMpLevelSwitch = async (next: {
    enabled: boolean;
    adminLevelsRule: string;
    userLevelsRule: string;
  }) => {
    if (!plugin) return;
    try {
      setSavingMpLevelSwitch(true);
      await request.post(`/plugins/${plugin.name}/config`, {
        mp_level_switch_enabled: next.enabled,
        mp_admin_level_switch_levels: next.adminLevelsRule,
        mp_user_level_switch_levels: next.userLevelsRule,
      });
      setMpLevelSwitchEnabled(next.enabled);
      setMpAdminLevelSwitchRule(next.adminLevelsRule);
      setMpUserLevelSwitchRule(next.userLevelsRule);
      invalidateAdminPluginsCache();
      invalidateActivePluginsCache();
      message.success('广场用户视角配置已保存');
    } catch (error) {
      // 全局拦截器已统一弹出错误提示
    } finally {
      setSavingMpLevelSwitch(false);
    }
  };

  const handleSaveBasic = async () => {
    if (!plugin) return;
    let allowed: string | undefined;
    let mpAllowedAdminLevels: string | undefined;
    if (isMarketPlugin) {
      if (!isMarketHome) allowed = isAllLevels ? 'all' : (selectedLevels.length > 0 ? selectedLevels.join(',') : 'none');
      mpAllowedAdminLevels = mpIsAllAdminLevels
        ? 'all'
        : (mpSelectedAdminLevels.length > 0 ? mpSelectedAdminLevels.join(',') : 'none');
    } else if (plugin.category === 'system' || plugin.category === 'system_builtin') {
      // 系统增强插件：保存管理员等级 ID
      allowed = isAllAdminGroups ? 'all' : selectedAdminGroups.join(',');
      if (!isAllAdminGroups && selectedAdminGroups.length === 0) {
        message.warning('请至少选择一个管理员等级');
        return;
      }
    } else {
      allowed = isAllLevels ? 'all' : selectedLevels.join(',');
      if (!isAllLevels && selectedLevels.length === 0) {
        message.warning('请至少选择一个用户等级');
        return;
      }
    }
    try {
      setSaving(true);
      if (plugin.name === 'merchant_center') {
        if (!merchantSettingsRef.current) return;
        await merchantSettingsRef.current.save();
      }
      const userConfig = isMarketHome ? {} : {
        level_quotas: levelQuotas,
        default_quota: defaultQuota,
        level_max_folders: levelMaxFolders,
        default_max_folders: defaultMaxFolders,
        level_max_files_per_folder: levelMaxFilesPerFolder,
        default_max_files_per_folder: defaultMaxFilesPerFolder,
        level_max_projects: levelMaxProjects,
        default_max_projects: defaultMaxProjects,
        level_max_assets: levelMaxAssets,
        default_max_assets: defaultMaxAssets,
        ...(plugin.name === 'site_advanced_api'
          ? {
              default_max_account_keys: defaultMaxAccountKeys,
              level_max_account_keys: Object.fromEntries(
                Object.entries(levelMaxAccountKeys).filter(
                  ([, v]) => typeof v === 'number' && Number.isFinite(v) && v >= 1,
                ),
              ),
            }
          : {}),
        ...(name === 'playground_2026'
          ? {
              workflow_node_limit: workflowNodeLimit,
              workflow_enabled: workflowEnabled,
              workflow_menu_title: workflowMenuTitle.trim(),
              ...buildPg2026WorkflowFlagsPayload(),
              audio_enabled: userNavModules.some((m) => m.id === 'audio' && m.enabled),
              site_default_enabled: siteDefaultEnabled,
              image_edit_enabled: imageEditEnabled,
              video_edit_workbench_enabled: videoEditEnabled,
              lipsync_enabled: lipsyncEnabled,
              user_nav_modules: userNavModules,
              home_toolkit_chips: homeToolkitChips,
            }
          : {}),
        show_in_playground_prompt: showInPlaygroundPrompt,
      };
      const menuConfig = {
        show_in_admin_menu: showInAdminMenu ? 1 : 0,
        admin_menu_sort: adminMenuSort,
        admin_menu_title: adminMenuTitle.trim(),
        admin_menu_default_tab: resolvePluginAdminDefaultTab(
          plugin.name,
          adminMenuDefaultTab,
          dynamicPlugins[plugin.name],
        ),
      };
      await request.post(`/plugins/${plugin.name}/config`, {
        ...userConfig,
        ...menuConfig,
        docs_api_allow_guest: docsApiAllowGuest,
        ...(allowed !== undefined ? { allowed_levels: allowed } : {}),
        ...(mpAllowedAdminLevels !== undefined ? { mp_allowed_admin_levels: mpAllowedAdminLevels } : {}),
      });
      if (plugin.name === 'model_marketplace') {
        setMpAllowGuest(docsApiAllowGuest);
      }
      if (plugin.name === 'mcp_service') {
        await request.put('/plugins/mcp/settings', { guide_enabled: mcpGuideEnabled });
      }
      // 同步本地插件状态，供「API 接口调用」Tab 正确展示开放等级标签
      setPlugin((prev) => (prev ? {
        ...prev,
        ...(allowed !== undefined ? { allowed_levels: allowed } : {}),
        ...menuConfig,
      } : prev));
      invalidateAdminPluginsCache();
      invalidateActivePluginsCache();
      if (name === 'playground_2026') {
        invalidateStorageStatsCache?.();
      }
      message.success('配置已保存');
    } catch (error) {
      // 全局拦截器已统一弹出错误提示
    } finally {
      setSaving(false);
    }
  };

  const handleSaveStorage = async () => {
    try {
      const values = storageForm.getFieldsValue(true);
      setSavingStorage(true);
      await request.post(`/plugins/${name}/storage-config`, values);
      const freshStorage = await (request.get(`/plugins/${name}/storage-config`) as Promise<any>);
      if (freshStorage) setStorageConfig(freshStorage);
      invalidateAdminPluginsCache();
      message.success('存储配置已保存');
    } catch (error: any) {
      if (error?.errorFields) return;
    } finally {
      setSavingStorage(false);
    }
  };

  if (loading) {
    return <div style={{ textAlign: 'center', padding: 80 }}><Spin size="large" /></div>;
  }

  if (!canViewPlugin) {
    return (
      <div style={{ textAlign: 'center', padding: 80 }}>
        <Space vertical size={12}>
          <Text type="secondary">{t('admin_perm.no_plugin_view', '当前管理员等级无权查看该插件配置')}</Text>
          <Button size="small" onClick={() => navigate(`/${adminPath}/dashboard`)}>
            {t('common.back', '返回')}
          </Button>
        </Space>
      </div>
    );
  }

  if (!plugin) {
    return <div style={{ textAlign: 'center', padding: 80 }}><Text type="secondary">插件不存在</Text></div>;
  }

  const isSystemPlugin = plugin.category === 'system' || plugin.category === 'system_builtin';
  const isEnabled = plugin.is_enabled === 1;

  // ====== 基本配置 Tab ======
  const basicTab = (
    <div>
      {/* 启用状态 */}
      <div style={{
        background: _isLight ? '#fff' : '#141414', borderRadius: 8,
        border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
        padding: '16px 20px', marginBottom: 16,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>{pg2026T('admin_basic_enable_status', '启用状态')}</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              {isMarketHome ? (
                <>{plugin.description}<br />报价与详情沿用模型广场的访问权限。启用模型广场的价格变动记录后，首页将展示有历史数据的涨跌与走势。</>
              ) : name === 'mcp_service'
                ? t('mcp_service:basic_enable_desc', '开启后，/mcp 协议端点与独立接入单页生效，客户端可在此调用当前用户与密钥权限允许的所有已上架聊天、图片、视频、音频和向量模型，按网关中继标准计费。关闭后单页与协议调用同步停用。')
                : name === 'site_portal' || name === 'site_portal_pro'
                  ? '开启此门户时，已启用的模型站点门户会自动停用。'
                : isSystemPlugin
                  ? '开启后，有权限的管理员将在管理后台看到此插件'
                  : pg2026T('admin_basic_enable_user_desc', '开启后，符合等级要求的用户将在菜单中看到此功能')}
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Tag color={isEnabled ? 'success' : 'default'} style={{ margin: 0 }}>{isEnabled ? pg2026T('admin_basic_status_running', '运行中') : pg2026T('admin_basic_status_stopped', '已停用')}</Tag>
            <Switch checked={isEnabled} loading={toggling} onChange={handleToggle} />
          </div>
        </div>

        <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <div>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>{pg2026T('admin_basic_left_menu', '左侧菜单显示')}</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              {pg2026T('admin_basic_left_menu_desc', '开启后，管理后台「站点插件」下出现二级菜单，点击可直达本插件配置页。插件启用状态关闭时，此处开启也不会显示入口。')}
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Tag color={showInAdminMenu && isEnabled ? 'success' : 'default'} style={{ margin: 0 }}>
              {showInAdminMenu ? (isEnabled ? pg2026T('admin_enabled', '已开启') : pg2026T('admin_basic_enabled_hidden', '已开启（停用中不显示）')) : pg2026T('admin_disabled', '已关闭')}
            </Tag>
            <Switch checked={showInAdminMenu} onChange={setShowInAdminMenu} />
          </div>
        </div>

        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 16, marginTop: 14 }}>
          {showInAdminMenu && (
            <>
              <div style={{ flex: '1 1 220px', minWidth: 180 }}>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, display: 'block', marginBottom: 6 }}>{pg2026T('admin_basic_left_menu_title', '左侧菜单名称')}</Text>
                <Input
                  value={adminMenuTitle}
                  maxLength={64}
                  placeholder={plugin.title}
                  onChange={(e) => setAdminMenuTitle(e.target.value)}
                />
              </div>
              <div style={{ flex: '1 1 200px', minWidth: 180 }}>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, display: 'block', marginBottom: 6 }}>{pg2026T('admin_basic_default_tab', '默认跳转 Tab')}</Text>
                <Select
                  value={resolvePluginAdminDefaultTab(plugin.name, adminMenuDefaultTab, dynamicPlugins[plugin.name])}
                  onChange={setAdminMenuDefaultTab}
                  options={getPluginAdminTabs(plugin.name, dynamicPlugins[plugin.name], (k, fb) => t(k, { defaultValue: fb }))
                    .map((tab) => ({
                      value: tab.key,
                      label: tab.label,
                    }))}
                  style={{ width: '100%' }}
                />
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 11, display: 'block', marginTop: 4 }}>{pg2026T('admin_basic_default_tab_hint', '点击左侧菜单后打开该 Tab，默认第一个')}</Text>
              </div>
            </>
          )}
          <div style={{ width: 160 }}>
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, display: 'block', marginBottom: 6 }}>{pg2026T('admin_basic_sort_weight', '排序权重')}</Text>
            <InputNumber
              value={adminMenuSort}
              onChange={(v) => setAdminMenuSort(typeof v === 'number' ? v : 0)}
              style={{ width: '100%' }}
            />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 11, display: 'block', marginTop: 4 }}>{pg2026T('admin_basic_sort_weight_hint', '数字越大越靠前（菜单与插件列表共用）')}</Text>
          </div>
        </div>
      </div>

      {name === 'merchant_center' && (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px', marginBottom: 16,
        }}>
          <MerchantSettingsPanel playgroundOnly ref={merchantSettingsRef} />
        </div>
      )}

      {name === 'mcp_service' && (
        <>
          <div style={{
            background: _isLight ? '#fff' : '#141414', borderRadius: 8,
            border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
            padding: '16px 20px', marginBottom: 16,
            display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16, flexWrap: 'wrap',
          }}>
            <div style={{ flex: '1 1 320px' }}>
              <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>
                {t('mcp_service:standalone_page_title', 'MCP 独立接入单页 (/mcp)')}
              </Text><br />
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
                {t('mcp_service:standalone_page_desc', '独立单页，与站点门户无关。开启后浏览器访问 /mcp 展示接入向导、常规 API 令牌选择与支持模型列表；关闭后仅隐藏单页说明，不影响客户端 /mcp 协议调用。')}
              </Text>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <Tag color={mcpGuideEnabled ? 'success' : 'default'} style={{ margin: 0 }}>
                {mcpGuideEnabled ? pg2026T('admin_enabled', '已开启') : pg2026T('admin_disabled', '已关闭')}
              </Tag>
              <Switch checked={mcpGuideEnabled} onChange={setMcpGuideEnabled} />
              <Button icon={<EyeOutlined />} href="/mcp" target="_blank">
                {t('mcp_service:open_standalone_page', '打开 /mcp 单页')}
              </Button>
            </div>
          </div>

          <div style={{
            background: _isLight ? '#fff' : '#141414', borderRadius: 8,
            border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
            padding: '16px 20px', marginBottom: 16,
            display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16, flexWrap: 'wrap',
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>
                {t('mcp_service:oauth_bar_label', 'OAuth 授权状态')}
              </Text>
              <Tag style={{ margin: 0 }}>
                {t('mcp_service:oauth_clients', { count: mcpOauthStats.clients, defaultValue: `已注册客户端 ${mcpOauthStats.clients}` })}
              </Tag>
              <Tag color="blue" style={{ margin: 0 }}>
                {t('mcp_service:oauth_active_sessions', { count: mcpOauthStats.active_sessions, defaultValue: `活跃会话 ${mcpOauthStats.active_sessions}` })}
              </Tag>
              <Tag color={mcpOauthStats.expired_records > 0 ? 'warning' : 'default'} style={{ margin: 0 }}>
                {t('mcp_service:oauth_expired_records', { count: mcpOauthStats.expired_records, defaultValue: `过期记录 ${mcpOauthStats.expired_records}` })}
              </Tag>
            </div>
            <Space size={8} wrap>
              <Button
                size="small"
                loading={cleaningMcpOAuth}
                disabled={mcpOauthStats.expired_records === 0}
                onClick={() => handleCleanupMcpOAuth(false)}
              >
                {t('mcp_service:oauth_cleanup_expired', '清理过期记录')}
              </Button>
              <Popconfirm
                title={t('mcp_service:oauth_revoke_confirm_title', '确认吊销全部 OAuth 会话？')}
                description={t(
                  'mcp_service:oauth_revoke_confirm_desc',
                  '吊销后，通过 OAuth 登录的客户端需重新授权连接；使用 Bearer 密钥直连的客户端不受影响。',
                )}
                onConfirm={() => handleCleanupMcpOAuth(true)}
              >
                <Button
                  size="small"
                  danger
                  loading={cleaningMcpOAuth}
                  disabled={mcpOauthStats.active_sessions === 0}
                >
                  {t('mcp_service:oauth_revoke_all', '吊销全部会话')}
                </Button>
              </Popconfirm>
            </Space>
          </div>
        </>
      )}

      {name === 'playground_2026' && (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px', marginBottom: 16,
        }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <div>
              <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>{pg2026T('admin_site_default', '站点默认创作中心')}</Text><br />
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
                {pg2026T('admin_site_default_desc', '开启后，普通用户登录成功会自动进入创作中心 2026 主页。插件未启用，或该用户等级未开放时，仍进入控制台。默认关闭。')}
              </Text>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <Tag color={siteDefaultEnabled ? 'success' : 'default'} style={{ margin: 0 }}>{siteDefaultEnabled ? pg2026T('admin_enabled', '已开启') : pg2026T('admin_disabled', '已关闭')}</Tag>
              <Switch checked={siteDefaultEnabled} onChange={setSiteDefaultEnabled} />
            </div>
          </div>
        </div>
      )}

      {name === 'playground_2026' && (
        <PluginModule>
          <PlaygroundUserNavConfig
            items={userNavModules}
            onChange={setUserNavModules}
            isLight={_isLight}
            mcpServiceEnabled={mcpServicePluginEnabled}
          />
        </PluginModule>
      )}

      {/* 模型创作中心提示词输入窗口加载显示 (仅限素材资产管理插件) */}
      {isEnabled && (name === 'asset_manager' || name === 'asset_manager_intl') && (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px', marginBottom: 16,
          display: 'flex', alignItems: 'center', justifyContent: 'space-between'
        }}>
          <div>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>模型创作中心提示词输入窗口加载显示</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              开启后，在模型创作中心的提示词输入窗口将会加载并显示此插件功能
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Tag color={showInPlaygroundPrompt ? 'success' : 'default'} style={{ margin: 0 }}>{showInPlaygroundPrompt ? '已开启' : '已关闭'}</Tag>
            <Switch checked={showInPlaygroundPrompt} onChange={setShowInPlaygroundPrompt} />
          </div>
        </div>
      )}

      {/* 模型广场模块访问权限与模型浏览权限说明 */}
      {name === 'model_marketplace' && (
        <div style={{
          background: _isLight ? 'rgba(22,119,255,0.05)' : 'rgba(22,119,255,0.1)',
          border: '1px solid rgba(22,119,255,0.22)',
          borderRadius: 8,
          padding: '12px 16px',
          marginBottom: 16,
        }}>
          <Text strong style={{ color: _isLight ? '#1677ff' : '#69b1ff', fontSize: 13 }}>
            模块访问权限与模型浏览权限说明
          </Text>
          <Text style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.75)', fontSize: 12, display: 'block', marginTop: 4 }}>
            1. <strong>模型广场插件模块访问权限（当前页配置）</strong>：控制<strong>游客</strong>、<strong>普通用户等级</strong>、<strong>管理员用户等级</strong>是否允许进入「模型广场」模块及是否显示前台导航入口。<br />
            2. <strong>模型广场展示的查看权限 / 模型浏览权限（「模型列表」标签页配置）</strong>：通过「不受限制查看等级」、「高级展示配置」与「选择勾选编辑」控制进入模型广场后具体可浏览哪些模型。两项权限相互独立、互不覆盖。<br />
            3. <strong>广场用户视角（「广场用户视角」标签页配置）</strong>：控制管理员及指定普通用户等级是否可在模型广场左侧菜单切换预览不同用户等级可见的模型与定价。
          </Text>
        </div>
      )}

      {isMarketPlugin && (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px', marginBottom: 16,
          display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12
        }}>
          <div style={{ flex: '1 1 240px', minWidth: 0 }}>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>游客访问权限（不登录直接访问{isMarketHome ? '模型站点门户' : '模型广场模块'}）</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              {isMarketHome
                ? '开启后，游客可直接访问模型站点门户。公开报价的范围由模型广场的游客访问权限和模型列表决定。'
                : '开启后，未登录游客可直接访问进入模型广场插件模块（游客在广场内可浏览的具体模型范围请在「模型列表」中设置）'}
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
            <Tag color={docsApiAllowGuest ? 'success' : 'default'} style={{ margin: 0 }}>{docsApiAllowGuest ? '允许游客访问' : '禁止游客访问'}</Tag>
            <Switch aria-label="游客访问权限" checked={docsApiAllowGuest} onChange={setDocsApiAllowGuest} />
          </div>
        </div>
      )}

      {/* 模型广场：普通用户等级模块访问权限 */}
      {name === 'model_marketplace' && (
          <div style={{
            background: _isLight ? '#fff' : '#141414', borderRadius: 8,
            border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
          }}>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>普通用户等级模块访问权限</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              设置哪些普通用户等级可以访问进入模型广场插件模块（不影响各模型在广场内的具体浏览权限配置）
            </Text>
            <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: isAllLevels ? '1px solid rgba(22,119,255,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: isAllLevels ? 'rgba(22,119,255,0.06)' : 'transparent', cursor: 'pointer', marginBottom: 8, transition: 'all 0.15s' }}
              onClick={() => setIsAllLevels(true)}
            >
              <Checkbox checked={isAllLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>对所有普通用户等级开放访问</Text></Checkbox>
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>包含当前及以后新增的所有普通用户等级均可进入模型广场模块</Text>
            </div>
            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: !isAllLevels ? '1px solid rgba(22,119,255,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: !isAllLevels ? 'rgba(22,119,255,0.06)' : 'transparent', cursor: 'pointer', transition: 'all 0.15s' }}
              onClick={() => setIsAllLevels(false)}
            >
              <Checkbox checked={!isAllLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>按普通用户等级单独设置访问权限</Text></Checkbox>
            </div>

            {!isAllLevels && (
              <div style={{ marginTop: 14 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
                  <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12 }}>
                    已选择 {selectedLevels.length} 个普通用户等级{selectedLevels.length === 0 ? '（未选任何等级时普通用户均不可进入模块）' : ''}
                  </Text>
                  <div style={{ display: 'flex', alignItems: 'center' }}>
                    <Button
                      type="link"
                      size="small"
                      onClick={handleSelectAllLevels}
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#1677ff' }}
                    >
                      全选
                    </Button>
                    <Divider type="vertical" style={{ margin: '0 8px', borderColor: _isLight ? 'rgba(0,0,0,0.1)' : 'rgba(255,255,255,0.15)' }} />
                    <Button
                      type="link"
                      size="small"
                      danger
                      onClick={handleClearAllLevels}
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                    >
                      清除
                    </Button>
                  </div>
                </div>
                {levels.map(lv => {
                  const lvIdStr = lv.id.toString();
                  const isSelected = selectedLevels.includes(lvIdStr) || selectedLevels.includes(lv.group_key);
                  return (
                    <div
                      key={lv.group_key}
                      style={{ padding: '10px 14px', borderRadius: 6, border: isSelected ? '1px solid rgba(22,119,255,0.3)' : (_isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)'), background: isSelected ? 'rgba(22,119,255,0.04)' : 'transparent', marginBottom: 6, cursor: 'pointer', transition: 'all 0.15s' }}
                      onClick={() => setSelectedLevels(prev => prev.includes(lvIdStr) || prev.includes(lv.group_key) ? prev.filter(k => k !== lvIdStr && k !== lv.group_key) : [...prev, lvIdStr])}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Checkbox checked={isSelected} />
                        <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                          {lv.name}
                          <span style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginLeft: 6 }}>
                            (ULID: {lvIdStr.padStart(4, '0')}{lv.discount != null ? `，折扣倍率: ${lv.discount}` : ''})
                          </span>
                        </Text>
                      </div>
                    </div>
                  );
                })}
                {levels.length === 0 && <Text style={{ color: _isLight ? 'rgba(0,0,0,0.25)' : 'rgba(255,255,255,0.25)', display: 'block', textAlign: 'center', padding: 16, fontSize: 13 }}>暂无用户等级，请先在「用户管理 → 用户等级」中创建</Text>}
              </div>
            )}
          </div>
      )}

      {/* 模型站点门户与模型广场分别保存管理员等级权限 */}
      {isMarketPlugin && (
          <div
            style={{
              background: _isLight ? '#fff' : '#141414', borderRadius: 8,
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
            }}
          >
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>管理员用户等级模块访问权限</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              {isMarketHome
                ? '选择可以查看首页行情的管理员等级。可浏览的模型范围由模型广场的访问权限决定。'
                : '设置哪些管理员等级可以访问进入模型广场插件模块（管理员在广场内可浏览的具体模型范围请在「模型列表 → 不受限制查看等级 / 选择勾选编辑」中设置）'}
            </Text>
            <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: mpIsAllAdminLevels ? '1px solid rgba(114,46,209,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: mpIsAllAdminLevels ? 'rgba(114,46,209,0.06)' : 'transparent', cursor: 'pointer', marginBottom: 8, transition: 'all 0.15s' }}
              onClick={() => setMpIsAllAdminLevels(true)}
            >
              <Checkbox checked={mpIsAllAdminLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>对所有管理员等级开放访问</Text></Checkbox>
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>
                {isMarketHome ? '超级管理员及所有管理员等级均可访问模型站点门户' : '超级管理员及所有管理员等级均可进入模型广场模块'}
              </Text>
            </div>
            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: !mpIsAllAdminLevels ? '1px solid rgba(114,46,209,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: !mpIsAllAdminLevels ? 'rgba(114,46,209,0.06)' : 'transparent', cursor: 'pointer', transition: 'all 0.15s' }}
              onClick={() => setMpIsAllAdminLevels(false)}
            >
              <Checkbox checked={!mpIsAllAdminLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>按管理员等级单独设置访问权限</Text></Checkbox>
            </div>

            {!mpIsAllAdminLevels && (
              <div style={{ marginTop: 14 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
                  <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12 }}>
                    已选择 {mpSelectedAdminLevels.length} 个管理员等级{mpSelectedAdminLevels.length === 0 ? '（未选任何等级时管理员均不可进入模块）' : ''}
                  </Text>
                  <div style={{ display: 'flex', alignItems: 'center' }}>
                    <Button
                      type="link"
                      size="small"
                      onClick={handleSelectAllMpAdminLevels}
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#722ed1' }}
                    >
                      全选
                    </Button>
                    <Divider type="vertical" style={{ margin: '0 8px', borderColor: _isLight ? 'rgba(0,0,0,0.1)' : 'rgba(255,255,255,0.15)' }} />
                    <Button
                      type="link"
                      size="small"
                      danger
                      onClick={handleClearAllMpAdminLevels}
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                    >
                      清除
                    </Button>
                  </div>
                </div>
                {[
                  { id: MP_SUPER_ADMIN_LEVEL_ID, name: MP_SUPER_ADMIN_LEVEL_NAME, description: '系统最高权限管理员', isSuper: true },
                  ...adminGroups.map((ag) => ({ id: ag.id, name: ag.name, description: ag.description, isSuper: false })),
                ].map((item) => {
                  const isSelected = mpSelectedAdminLevels.includes(item.id);
                  return (
                    <div
                      key={item.id}
                      style={{ padding: '10px 14px', borderRadius: 6, border: isSelected ? '1px solid rgba(114,46,209,0.35)' : (_isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)'), background: isSelected ? 'rgba(114,46,209,0.05)' : 'transparent', marginBottom: 6, cursor: 'pointer', transition: 'all 0.15s' }}
                      onClick={() => setMpSelectedAdminLevels(prev => prev.includes(item.id) ? prev.filter(id => id !== item.id) : [...prev, item.id])}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Checkbox checked={isSelected} />
                        <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>{item.name}</Text>
                        <Tag color="purple" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 5px', borderRadius: 4 }}>
                          {item.isSuper ? '系统内置' : '管理员组'}
                        </Tag>
                        {item.description && <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12 }}>({item.description})</Text>}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
      )}
      {isEnabled && name === 'docs_api' && (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)',
          padding: '16px 20px', marginBottom: 16,
          display: 'flex', alignItems: 'center', justifyContent: 'space-between'
        }}>
          <div>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>不登录可以直接访问</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>
              开启后，即使在没有登陆状态的情况下，游客也可以直接访问该内容
            </Text>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Tag color={docsApiAllowGuest ? 'success' : 'default'} style={{ margin: 0 }}>{docsApiAllowGuest ? '已开启' : '已关闭'}</Tag>
            <Switch checked={docsApiAllowGuest} onChange={(val) => {
              setDocsApiAllowGuest(val);
            }} />
          </div>
        </div>
      )}

      {/* 系统增强插件：管理员等级权限 */}
      {isSystemPlugin ? (
        <div style={{
          background: _isLight ? '#fff' : '#141414', borderRadius: 8,
          border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
        }}>
          <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>管理员等级权限</Text><br />
          <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>设置哪些管理员等级可以在管理后台看到并管理此插件</Text>
          <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

          <div
            style={{ padding: '12px 16px', borderRadius: 6, border: isAllAdminGroups ? '1px solid rgba(250,140,22,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: isAllAdminGroups ? 'rgba(250,140,22,0.06)' : 'transparent', cursor: 'pointer', marginBottom: 8, transition: 'all 0.15s' }}
            onClick={() => { setIsAllAdminGroups(true); }}
          >
            <Checkbox checked={isAllAdminGroups}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>所有管理员等级可见</Text></Checkbox>
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>所有管理员等级均可管理此插件</Text>
          </div>
          <div
            style={{ padding: '12px 16px', borderRadius: 6, border: !isAllAdminGroups ? '1px solid rgba(250,140,22,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: !isAllAdminGroups ? 'rgba(250,140,22,0.06)' : 'transparent', cursor: 'pointer', transition: 'all 0.15s' }}
            onClick={() => setIsAllAdminGroups(false)}
          >
            <Checkbox checked={!isAllAdminGroups}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>仅指定管理员等级可见</Text></Checkbox>
          </div>

          {!isAllAdminGroups && (
            <div style={{ marginTop: 14 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12 }}>
                  已选择 {selectedAdminGroups.length} 个分组
                </Text>
                <div style={{ display: 'flex', alignItems: 'center' }}>
                  <Button 
                    type="link" 
                    size="small" 
                    onClick={handleSelectAllAdminGroups} 
                    style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#fa8c16' }}
                  >
                    全选
                  </Button>
                  <Divider type="vertical" style={{ margin: '0 8px', borderColor: _isLight ? 'rgba(0,0,0,0.1)' : 'rgba(255,255,255,0.15)' }} />
                  <Button 
                    type="link" 
                    size="small" 
                    danger 
                    onClick={handleClearAllAdminGroups} 
                    style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                  >
                    清除
                  </Button>
                </div>
              </div>
              {adminGroups.map(ag => {
                const isSelected = selectedAdminGroups.includes(ag.id);
                return (
                  <div key={ag.id}
                    style={{ padding: '10px 14px', borderRadius: 6, border: isSelected ? '1px solid rgba(250,140,22,0.3)' : (_isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)'), background: isSelected ? 'rgba(250,140,22,0.04)' : 'transparent', marginBottom: 6, cursor: 'pointer', transition: 'all 0.15s' }}
                    onClick={() => setSelectedAdminGroups(prev => prev.includes(ag.id) ? prev.filter(id => id !== ag.id) : [...prev, ag.id])}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <Checkbox checked={isSelected} />
                      <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>{ag.name}</Text>
                      {ag.description && <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12 }}>({ag.description})</Text>}
                    </div>
                  </div>
                );
              })}
              {adminGroups.length === 0 && <Text style={{ color: _isLight ? 'rgba(0,0,0,0.25)' : 'rgba(255,255,255,0.25)', display: 'block', textAlign: 'center', padding: 16, fontSize: 13 }}>暂无管理员等级，请先在「站点设置 → 管理员等级」中创建</Text>}
            </div>
          )}
        </div>
      ) : !isMarketPlugin ? (
        <>

          {/* 用户增强插件：用户等级 */}
          <div style={{
            background: _isLight ? '#fff' : '#141414', borderRadius: 8,
            border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
          }}>
            <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>{pg2026T('admin_basic_open_levels', '开放用户等级')}</Text><br />
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>{pg2026T('admin_basic_open_levels_desc', '设置哪些用户等级可以使用此插件功能')}</Text>
            <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: isAllLevels ? '1px solid rgba(22,119,255,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: isAllLevels ? 'rgba(22,119,255,0.06)' : 'transparent', cursor: 'pointer', marginBottom: 8, transition: 'all 0.15s' }}
              onClick={() => { setIsAllLevels(true); }}
            >
              <Checkbox checked={isAllLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>{pg2026T('admin_basic_all_levels', '对所有用户等级开放')}</Text></Checkbox>
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12, display: 'block', marginLeft: 24, marginTop: 2 }}>{pg2026T('admin_basic_all_levels_desc', '包含当前及以后新增的所有用户等级')}</Text>
            </div>
            <div
              style={{ padding: '12px 16px', borderRadius: 6, border: !isAllLevels ? '1px solid rgba(22,119,255,0.4)' : (_isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)'), background: !isAllLevels ? 'rgba(22,119,255,0.06)' : 'transparent', cursor: 'pointer', transition: 'all 0.15s' }}
              onClick={() => setIsAllLevels(false)}
            >
              <Checkbox checked={!isAllLevels}><Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>{pg2026T('admin_basic_per_level', '按等级单独设置（覆盖全局默认值）')}</Text></Checkbox>
            </div>

            {name === 'site_advanced_api' && (
              <div style={{ marginTop: 14 }}>
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    flexWrap: 'wrap',
                    gap: 12,
                    padding: '10px 14px',
                    borderRadius: 6,
                    border: '1px solid rgba(22,119,255,0.28)',
                    background: 'rgba(22,119,255,0.04)',
                    marginBottom: isAllLevels && levels.length > 0 ? 10 : 0,
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13, fontWeight: 500 }}>
                        默认可创建密钥数量上限
                      </Text>
                      <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>默认值</Tag>
                    </div>
                    <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12 }}>
                      未单独设置上限的用户等级默认最多可创建 {defaultMaxAccountKeys} 个账户权限密钥（默认 3 个）
                    </Text>
                  </div>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                    <InputNumber
                      size="small"
                      min={1}
                      max={100}
                      precision={0}
                      value={defaultMaxAccountKeys}
                      onChange={(val) => setDefaultMaxAccountKeys(typeof val === 'number' && val >= 1 ? Math.floor(val) : 3)}
                      style={{ width: 84 }}
                    />
                    <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12 }}>个</Text>
                  </div>
                </div>

                {isAllLevels && levels.length > 0 && (
                  <div>
                    <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12, display: 'block', marginBottom: 8 }}>
                      按用户等级单独设置密钥数量上限（留空则沿用默认上限 {defaultMaxAccountKeys} 个）
                    </Text>
                    {levels.map(lv => {
                      const lvIdStr = lv.id.toString();
                      return (
                        <div
                          key={lv.group_key}
                          style={{
                            padding: '9px 14px',
                            borderRadius: 6,
                            border: _isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)',
                            background: 'transparent',
                            marginBottom: 6,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            flexWrap: 'wrap',
                            gap: 10,
                          }}
                        >
                          <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                            {lv.name}
                            <span style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginLeft: 6 }}>
                              (ULID: {lvIdStr.padStart(4, '0')}{lv.discount != null ? `，折扣倍率: ${lv.discount}` : ''})
                            </span>
                          </Text>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, whiteSpace: 'nowrap' }}>
                              密钥上限
                            </Text>
                            <InputNumber
                              size="small"
                              min={1}
                              max={100}
                              precision={0}
                              placeholder={`默认 ${defaultMaxAccountKeys}`}
                              value={levelMaxAccountKeys[lvIdStr] ?? null}
                              onChange={(val) =>
                                setLevelMaxAccountKeys(prev => ({
                                  ...prev,
                                  [lvIdStr]: typeof val === 'number' && val >= 1 ? Math.floor(val) : null,
                                }))
                              }
                              style={{ width: 92 }}
                            />
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12 }}>个</Text>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}

            {!isAllLevels && (
              <div style={{ marginTop: 14 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginBottom: 10 }}>
                  <Text style={{ color: _isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.4)', fontSize: 12 }}>
                    {pg2026T('admin_basic_selected_levels_count', `已选择 ${selectedLevels.length} 个等级`, { count: selectedLevels.length })}
                  </Text>
                  <div style={{ display: 'flex', alignItems: 'center' }}>
                    <Button 
                      type="link" 
                      size="small" 
                      onClick={handleSelectAllLevels} 
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1, color: '#1677ff' }}
                    >
                      {pg2026T('common_select_all', '全选')}
                    </Button>
                    <Divider type="vertical" style={{ margin: '0 8px', borderColor: _isLight ? 'rgba(0,0,0,0.1)' : 'rgba(255,255,255,0.15)' }} />
                    <Button 
                      type="link" 
                      size="small" 
                      danger 
                      onClick={handleClearAllLevels} 
                      style={{ padding: '0 4px', fontSize: 12, height: 'auto', lineHeight: 1 }}
                    >
                      {pg2026T('admin_basic_clear', '清除')}
                    </Button>
                  </div>
                </div>
                {levels.map(lv => {
                  const lvIdStr = lv.id.toString();
                  const isSelected = selectedLevels.includes(lvIdStr) || selectedLevels.includes(lv.group_key);
                  const showLimits = name !== 'team_marketing' && name !== 'playground' && name !== 'playground_2026' && name !== 'model_marketplace';
                  return (
                    <div key={lv.group_key}
                      style={{ padding: '10px 14px', borderRadius: 6, border: isSelected ? '1px solid rgba(22,119,255,0.3)' : (_isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)'), background: isSelected ? 'rgba(22,119,255,0.04)' : 'transparent', marginBottom: 6, transition: 'all 0.15s' }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 10 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer', flex: 1, minWidth: 180 }}
                          onClick={() => setSelectedLevels(prev => prev.includes(lvIdStr) || prev.includes(lv.group_key) ? prev.filter(k => k !== lvIdStr && k !== lv.group_key) : [...prev, lvIdStr])}
                        >
                          <Checkbox checked={isSelected} />
                          <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                            {lv.name}
                            <span style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginLeft: 6 }}>
                              (ULID: {lvIdStr.padStart(4, '0')}{lv.discount != null ? `，${pg2026T('admin_basic_discount_rate', '折扣倍率')}: ${lv.discount}` : ''})
                            </span>
                          </Text>
                        </div>
                        {name === 'site_advanced_api' && (
                          <div
                            style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}
                            onClick={(e) => e.stopPropagation()}
                          >
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, whiteSpace: 'nowrap' }}>
                              密钥上限
                            </Text>
                            <InputNumber
                              size="small"
                              min={1}
                              max={100}
                              precision={0}
                              disabled={!isSelected}
                              placeholder={`默认 ${defaultMaxAccountKeys}`}
                              value={levelMaxAccountKeys[lvIdStr] ?? null}
                              onChange={(val) =>
                                setLevelMaxAccountKeys(prev => ({
                                  ...prev,
                                  [lvIdStr]: typeof val === 'number' && val >= 1 ? Math.floor(val) : null,
                                }))
                              }
                              style={{ width: 92 }}
                            />
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12 }}>个</Text>
                          </div>
                        )}
                      </div>
                      {showLimits && (name === 'asset_manager' || name === 'asset_manager_intl') && (
                        <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 8, marginLeft: 24, flexWrap: 'wrap' }} onClick={(e) => e.stopPropagation()}>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, whiteSpace: 'nowrap' }}>存储空间</Text>
                            <InputNumber size="small" min={1} max={10240}
                              value={levelQuotas[lv.group_key] ?? 100}
                              onChange={(val) => setLevelQuotas(prev => ({ ...prev, [lv.group_key]: val ?? 100 }))}
                              style={{ width: 72 }}
                              addonAfter="MB"
                            />
                          </div>
                          <div style={{ width: 1, height: 16, background: _isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)' }} />
                          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, whiteSpace: 'nowrap' }}>文件夹</Text>
                            <InputNumber size="small" min={1} max={1000}
                              value={levelMaxFolders[lv.group_key] ?? 20}
                              onChange={(val) => setLevelMaxFolders(prev => ({ ...prev, [lv.group_key]: val ?? 20 }))}
                              style={{ width: 68 }}
                              addonAfter="个"
                            />
                          </div>
                          <div style={{ width: 1, height: 16, background: _isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)' }} />
                          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, whiteSpace: 'nowrap' }}>每夹文件</Text>
                            <InputNumber size="small" min={1} max={10000}
                              value={levelMaxFilesPerFolder[lv.group_key] ?? 100}
                              onChange={(val) => setLevelMaxFilesPerFolder(prev => ({ ...prev, [lv.group_key]: val ?? 100 }))}
                              style={{ width: 72 }}
                              addonAfter="个"
                            />
                          </div>
                        </div>
                      )}

                    </div>
                  );
                })}
                {levels.length === 0 && <Text style={{ color: _isLight ? 'rgba(0,0,0,0.25)' : 'rgba(255,255,255,0.25)', display: 'block', textAlign: 'center', padding: 16, fontSize: 13 }}>{pg2026T('admin_basic_no_levels', '暂无用户等级，请先在「用户管理 → 用户等级」中创建')}</Text>}
              </div>
            )}
          </div>

          {isPlaygroundLike && (
            <div style={{
              background: _isLight ? '#fff' : '#141414', borderRadius: 8,
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
            }}>
              <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>{pg2026T('admin_quota_title', '资源配额管理')}</Text><br />
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>{isAllLevels ? pg2026T('admin_quota_all_desc', '全局默认的模型创作中心配额（对所有用户生效）') : pg2026T('admin_quota_per_level_desc', '按已选等级单独设置资源配额')}</Text>
              <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

              {/* 表头 */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '0 14px 8px', alignItems: 'center' }}>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11 }}>{pg2026T('admin_quota_col_level', '等级')}</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>{pg2026T('admin_quota_col_storage', '存储空间')}</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>{pg2026T('admin_quota_col_projects', '项目限制')}</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>{pg2026T('admin_quota_col_assets', '每个项目素材')}</Text>
              </div>

              {/* 全局默认行（仅在对所有用户等级开放时显示） */}
              {isAllLevels && (
                <div style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '10px 14px', borderRadius: 6, border: '1px solid rgba(22,119,255,0.3)', background: 'rgba(22,119,255,0.04)', marginBottom: 8, alignItems: 'center' }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13, fontWeight: 500 }}>{pg2026T('admin_quota_global_default', '全局默认')}</Text>
                    <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>{pg2026T('admin_quota_default_tag', '默认值')}</Tag>
                  </div>
                  <InputNumber size="small" min={1} max={10240}
                    value={defaultQuota} onChange={(val) => setDefaultQuota(val ?? 100)}
                    style={{ width: '100%' }}
                    addonAfter="MB"
                  />
                  <InputNumber size="small" min={1} max={1000}
                    value={defaultMaxProjects} onChange={(val) => setDefaultMaxProjects(val ?? 3)}
                    style={{ width: '100%' }}
                    addonAfter={pg2026T('admin_wf_node_unit', '个')}
                  />
                  <InputNumber size="small" min={1} max={1000}
                    value={defaultMaxAssets} onChange={(val) => setDefaultMaxAssets(val ?? 10)}
                    style={{ width: '100%' }}
                    addonAfter={pg2026T('admin_wf_node_unit', '个')}
                  />
                </div>
              )}

              {/* 按等级覆盖（仅"按等级单独设置"模式且有已选等级时显示） */}
              {!isAllLevels && (() => {
                const selected = levels.filter(lv => selectedLevels.includes(lv.id.toString()) || selectedLevels.includes(lv.group_key));
                return selected.length > 0 ? (
                  <>

                    {selected.map(lv => (
                      <div key={lv.id.toString()}
                        style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '8px 14px', borderRadius: 6, border: _isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)', background: 'transparent', marginBottom: 6, alignItems: 'center' }}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                          <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                            {lv.name}
                            <span style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginLeft: 6 }}>
                              (ULID: {lv.id.toString().padStart(4, '0')}{lv.discount != null ? `，${pg2026T('admin_basic_discount_rate', '折扣倍率')}: ${lv.discount}` : ''})
                            </span>
                          </Text>
                        </div>
                        <InputNumber size="small" min={1} max={10240}
                          value={levelQuotas[lv.id.toString()] ?? defaultQuota}
                          onChange={(val) => setLevelQuotas(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultQuota }))}
                          style={{ width: '100%' }}
                          addonAfter="MB"
                        />
                        <InputNumber size="small" min={1} max={1000}
                          value={levelMaxProjects[lv.id.toString()] ?? defaultMaxProjects}
                          onChange={(val) => setLevelMaxProjects(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultMaxProjects }))}
                          style={{ width: '100%' }}
                          addonAfter={pg2026T('admin_wf_node_unit', '个')}
                        />
                        <InputNumber size="small" min={1} max={1000}
                          value={levelMaxAssets[lv.id.toString()] ?? defaultMaxAssets}
                          onChange={(val) => setLevelMaxAssets(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultMaxAssets }))}
                          style={{ width: '100%' }}
                          addonAfter={pg2026T('admin_wf_node_unit', '个')}
                        />
                      </div>
                    ))}
                  </>
                ) : null;
              })()}
            </div>
          )}

          {isAllLevels && (name === 'asset_manager' || name === 'asset_manager_intl') && (
            <div style={{
              background: _isLight ? '#fff' : '#141414', borderRadius: 8,
              border: _isLight ? '1px solid rgba(0,0,0,0.08)' : '1px solid rgba(255,255,255,0.08)', padding: '20px', marginBottom: 16
            }}>
              <Text strong style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 14 }}>资源配额管理</Text><br />
              <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12 }}>设置每位用户的存储空间、文件夹数量、每文件夹文件数上限，可按等级单独覆盖</Text>
              <Divider style={{ borderColor: _isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.06)', margin: '14px 0' }} />

              {/* 表头 */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '0 14px 8px', alignItems: 'center' }}>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11 }}>等级</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>存储空间</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>文件夹上限</Text>
                <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 11, textAlign: 'center' }}>每夹文件上限</Text>
              </div>

              {/* 全局默认行 */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '10px 14px', borderRadius: 6, border: '1px solid rgba(22,119,255,0.3)', background: 'rgba(22,119,255,0.04)', marginBottom: 8, alignItems: 'center' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13, fontWeight: 500 }}>全局默认</Text>
                  <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>默认值</Tag>
                </div>
                <InputNumber size="small" min={1} max={10240}
                  value={defaultQuota} onChange={(val) => setDefaultQuota(val ?? 100)}
                  style={{ width: '100%' }}
                  addonAfter="MB"
                />
                <InputNumber size="small" min={1} max={1000}
                  value={defaultMaxFolders} onChange={(val) => setDefaultMaxFolders(val ?? 20)}
                  style={{ width: '100%' }}
                  addonAfter="个"
                />
                <InputNumber size="small" min={1} max={10000}
                  value={defaultMaxFilesPerFolder} onChange={(val) => setDefaultMaxFilesPerFolder(val ?? 100)}
                  style={{ width: '100%' }}
                  addonAfter="个"
                />
              </div>

              {/* 按等级覆盖 */}
              {levels.length > 0 && (
                <>
                  <Text style={{ color: _isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)', fontSize: 12, display: 'block', margin: '12px 0 8px' }}>按等级单独设置（覆盖全局默认值）</Text>
                  {levels.map(lv => (
                    <div key={lv.id.toString()}
                      style={{ display: 'grid', gridTemplateColumns: '1fr repeat(3, 140px)', gap: 8, padding: '8px 14px', borderRadius: 6, border: _isLight ? '1px solid rgba(0,0,0,0.06)' : '1px solid rgba(255,255,255,0.06)', background: 'transparent', marginBottom: 6, alignItems: 'center' }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <Text style={{ color: _isLight ? '#1f2937' : '#fff', fontSize: 13 }}>
                          {lv.name}
                          <span style={{ color: _isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)', fontSize: 12, marginLeft: 6 }}>
                            (ULID: {lv.id.toString().padStart(4, '0')}{lv.discount != null ? `，折扣倍率: ${lv.discount}` : ''})
                          </span>
                        </Text>
                      </div>
                      <InputNumber size="small" min={1} max={10240}
                        value={levelQuotas[lv.id.toString()] ?? levelQuotas[lv.group_key] ?? defaultQuota}
                        onChange={(val) => setLevelQuotas(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultQuota }))}
                        style={{ width: '100%' }}
                        addonAfter="MB"
                      />
                      <InputNumber size="small" min={1} max={1000}
                        value={levelMaxFolders[lv.id.toString()] ?? defaultMaxFolders}
                        onChange={(val) => setLevelMaxFolders(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultMaxFolders }))}
                        style={{ width: '100%' }}
                        addonAfter="个"
                      />
                      <InputNumber size="small" min={1} max={10000}
                        value={levelMaxFilesPerFolder[lv.id.toString()] ?? defaultMaxFilesPerFolder}
                        onChange={(val) => setLevelMaxFilesPerFolder(prev => ({ ...prev, [lv.id.toString()]: val ?? defaultMaxFilesPerFolder }))}
                        style={{ width: '100%' }}
                        addonAfter="个"
                      />
                    </div>
                  ))}
                </>
              )}
            </div>
          )}
        </>
      ) : null}

      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
        <Button type="primary" icon={<SaveOutlined />} loading={saving} onClick={handleSaveBasic}>{pg2026T('admin_save_config', '保存配置')}</Button>
      </div>
    </div>
  );

  const storageTab = (
    <PluginStorageConfigTab
      name={name || ''}
      adminPath={adminPath}
      storageForm={storageForm}
      storageConfig={storageConfig}
      savingStorage={savingStorage}
      onSaveStorage={handleSaveStorage}
      isLight={_isLight}
      isPlaygroundLike={isPlaygroundLike}
    />
  );







  const playground2026ModelTab = (
    <PluginModule>
      <Playground2026ModelsTab
        name={name || ''}
        pgModels={pgModels}
        setPgModels={setPgModels}
        pgSchemes={pgSchemes}
        pgProvidersStats={pgProvidersStats}
        pgApiProvidersStats={pgApiProvidersStats}
        pgTypesStats={pgTypesStats}
        pgModelTypes={pgModelTypes}
        pgDefaultModelMids={pgDefaultModelMids}
        setPgDefaultModelMids={setPgDefaultModelMids}
        defaultSchemeList={defaultSchemeList}
        pgVoiceCatalogs={pgVoiceCatalogs}
        pgUserLevels={pgUserLevels}
        pgVisibleUserProfiles={pgVisibleUserProfiles}
        savingPlayground={savingPlayground}
        setSavingPlayground={setSavingPlayground}
        handleSavePlaygroundConfig={handleSavePlaygroundConfig}
        _isLight={_isLight}
      />
    </PluginModule>
  );

  const playgroundLegacyModelTab = (
    <PlaygroundLegacyModelsTab
      name={name || ''}
      pgModels={pgModels}
      setPgModels={setPgModels}
      pgSchemes={pgSchemes}
      pgProvidersStats={pgProvidersStats}
      pgApiProvidersStats={pgApiProvidersStats}
      pgTypesStats={pgTypesStats}
      pgModelTypes={pgModelTypes}
      pgDefaultModelMids={pgDefaultModelMids}
      setPgDefaultModelMids={setPgDefaultModelMids}
      defaultSchemeList={defaultSchemeList}
      savingPlayground={savingPlayground}
      setSavingPlayground={setSavingPlayground}
      handleSavePlaygroundConfig={handleSavePlaygroundConfig}
      _isLight={_isLight}
    />
  );

  // ====== 创作方案配置 Tab ======
  const handlePg2026SchemesChange = (nextSchemes: any[]) => {
    setPgSchemes(nextSchemes);
    invalidateCoalesce('pg2026:public-config-and-user-configs');
    setPgModels((prev) =>
      prev.map((m) => {
        if (m.pg_scheme_unbound) return m;
        // 已绑定方案遵循模型 MID 持久管理：只要目标方案仍存在，绝不因默认模型 ID 变更而改绑或丢失
        if (m.pg_scheme_id) {
          const exists = nextSchemes.some((s: any) => s?.id === m.pg_scheme_id);
          return exists ? m : { ...m, pg_scheme_id: '', pg_scheme_auto_matched: false };
        }
        // 仅对尚未绑定且未手动取消绑定的模型按默认模型 ID 首次自动绑定
        const matchedId = findDefaultMatchedSchemeId(nextSchemes, m.model_id);
        if (!matchedId) return m;
        return {
          ...m,
          pg_scheme_id: matchedId,
          pg_scheme_auto_matched: false,
        };
      }),
    );
  };

  const playground2026SchemeTab = (
    <PluginModule>
      <Playground2026SchemesTab
        name={name || ''}
        isLight={_isLight}
        pgModels={pgModels}
        pgVoiceCatalogs={pgVoiceCatalogs}
        onSchemesChange={handlePg2026SchemesChange}
        onDefaultSchemesChange={setDefaultSchemeList}
      />
    </PluginModule>
  );

  const playgroundLegacySchemeTab = (
    <PlaygroundLegacySchemesTab
      name={name || ''}
      isLight={_isLight}
      onSchemesChange={setPgSchemes}
      onDefaultSchemesChange={setDefaultSchemeList}
    />
  );

  const playgroundAdvancedNodesTab = (
    <PlaygroundAdvancedNodesTab
      config={pgAdvancedNodes}
      onChange={setPgAdvancedNodes}
      volcEnhancePluginActive={volcEnhancePluginActive}
      savingPlayground={savingPlayground}
      onSavePlaygroundConfig={handleSavePlaygroundConfig}
      adminPath={adminPath}
      _isLight={_isLight}
    />
  );

  const playgroundAgentConfigTab = (
    <PlaygroundAgentConfigTab
      config={pgAdvancedNodes}
      onChange={setPgAdvancedNodes}
      pgModels={pgModels}
      savingPlayground={savingPlayground}
      onSavePlaygroundConfig={handleSavePlaygroundConfig}
      _isLight={_isLight}
    />
  );

  const handleSaveWorkflowConfig = async () => {
    try {
      setSavingWorkflowConfig(true);
      await request.post(`/plugins/${name}/config`, {
        allowed_levels: isAllLevels ? 'all' : selectedLevels.join(','),
        level_quotas: levelQuotas,
        default_quota: defaultQuota,
        level_max_folders: levelMaxFolders,
        default_max_folders: defaultMaxFolders,
        level_max_files_per_folder: levelMaxFilesPerFolder,
        default_max_files_per_folder: defaultMaxFilesPerFolder,
        level_max_projects: levelMaxProjects,
        default_max_projects: defaultMaxProjects,
        level_max_assets: levelMaxAssets,
        default_max_assets: defaultMaxAssets,
        workflow_node_limit: workflowNodeLimit,
        workflow_enabled: workflowEnabled,
        workflow_menu_title: workflowMenuTitle.trim(),
        image_edit_enabled: imageEditEnabled,
        user_nav_modules: userNavModules,
        ...buildPg2026WorkflowFlagsPayload(),
        show_in_playground_prompt: showInPlaygroundPrompt,
        docs_api_allow_guest: docsApiAllowGuest,
        show_in_admin_menu: showInAdminMenu ? 1 : 0,
        admin_menu_sort: adminMenuSort,
        admin_menu_title: adminMenuTitle.trim(),
        admin_menu_default_tab: resolvePluginAdminDefaultTab(
          plugin?.name || name || '',
          adminMenuDefaultTab,
          name ? dynamicPlugins[name] : undefined,
        ),
      });
      // 同步保存到 playground-config
      try {
        await request.post(`/plugins/${name}/playground-config`, {
          default_model_mids: pgDefaultModelMids,
          models: pgModels.map(m => ({
            id: m.id,
            mid: m.mid || '',
            enabled: m.pg_enabled,
            scheme_id: m.pg_scheme_id || null,
            ...(name === 'playground_2026' ? { scheme_unbound: !!m.pg_scheme_unbound } : {}),
            param_overrides: m.pg_param_overrides || null,
            io_overrides: m.pg_io_overrides || null,
            sort_order: m.pg_sort_order || 0,
            ...(featureKindFromTypeName(m.type_name) ? {
              feature_attributes: parseFeatureAttrList(m.feature_attributes),
              feature_keys: Array.isArray(m.pg_feature_keys) ? m.pg_feature_keys : [],
            } : {}),
            ...(name === 'playground_2026' && featureKindFromTypeName(m.type_name) === 'chat' ? {
              ...(typeof m.pg_input_protocol === 'string' && m.pg_input_protocol
                ? { input_protocol: m.pg_input_protocol }
                : {}),
              ...(typeof m.pg_thinking_profile === 'string' && m.pg_thinking_profile
                ? { thinking_profile: m.pg_thinking_profile }
                : {}),
            } : {}),
          })),
          advanced_nodes: {
            enabled: true,
            ...buildPg2026WorkflowFlagsPayload(),
            agent_enabled: false,
          },
        });
      } catch (e) {
        console.error('sync playground-config failed', e);
      }
      invalidateCoalesce('pg2026:public-config-and-user-configs');
      invalidateActivePluginsCache();
      invalidateStorageStatsCache?.();
      message.success(pg2026T('admin_wf_save_ok', '工作流配置已保存'));
    } catch (e: any) {
      message.error(name === 'playground_2026' ? `${pg2026T('admin_sort_save_failed', '保存失败')}: ${e?.message || ''}` : ('保存失败: ' + (e?.message || '未知错误')));
    } finally {
      setSavingWorkflowConfig(false);
    }
  };

  const handleSaveImageEditConfig = async () => {
    try {
      setSavingImageEditConfig(true);
      await request.post(`/plugins/${name}/config`, {
        user_nav_modules: userNavModules,
        image_edit_enabled: imageEditEnabled,
        workflow_enabled: workflowEnabled,
        audio_enabled: userNavModules.some((m) => m.id === 'audio' && m.enabled),
      });
      invalidateActivePluginsCache();
      invalidateStorageStatsCache?.();
      message.success(pg2026T('admin_image_edit_save_ok', '图片编辑配置已保存'));
    } catch (e: any) {
      message.error(pg2026T('admin_save_failed', '保存失败: {{error}}', { error: e?.message || '未知错误' }));
    } finally {
      setSavingImageEditConfig(false);
    }
  };





  const currentDyn = plugin ? dynamicPlugins[plugin.name] : undefined;
  const storageHint = plugin ? PLUGIN_STORAGE_HINTS[plugin.name] : undefined;
  const isStorageMissing = Boolean(storageHint && storageConfig && !storageConfig.is_configured);
  const hasIndependentStorageTab = Boolean(
    plugin && INDEPENDENT_STORAGE_PLUGINS.has(plugin.name) && storageHint?.storageTabKey,
  );
  const jumpToPluginStorage = () => {
    if (hasIndependentStorageTab && storageHint?.storageTabKey) {
      handleTabChange(storageHint.storageTabKey);
    } else {
      navigate(`/${adminPath}/settings?tab=database&subtab=storage`);
    }
  };
  const renderPluginStoragePill = () => {
    if (!storageHint || !storageConfig) return null;
    const ready = storageConfig.is_configured;
    const providerKey = storageConfig.own_configured
      ? (storageConfig.default_provider || 'tos')
      : (storageConfig.global_provider || 'tos');
    const scope = hasIndependentStorageTab
      ? (storageConfig.own_configured ? ' · 独立桶' : ' · 跟随站点')
      : '';
    return (
      <Tooltip title={ready ? `${storageHint.usage}（点击查看）` : `${storageHint.usage}（点击配置）`}>
        <Tag
          color={ready ? 'success' : 'warning'}
          icon={<CloudServerOutlined />}
          onClick={jumpToPluginStorage}
          style={{ margin: 0, cursor: 'pointer', fontSize: 12 }}
        >
          {ready ? `存储已配 · ${getStorageProvider(providerKey).shortName}${scope}` : '存储未配'}
        </Tag>
      </Tooltip>
    );
  };
  const renderStorageTabLabel = (text: string) =>
    isStorageMissing ? (
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
        <span>{text}</span>
        <Tag color="warning" style={{ margin: 0, fontSize: 11, lineHeight: '16px', padding: '0 4px' }}>
          未配置
        </Tag>
      </span>
    ) : (
      text
    );

  return (

    <div>
      {/* 页头 */}
      <div style={{
        display: 'flex', alignItems: 'center', justifyContent: 'space-between',
        marginBottom: 4,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <Button type="text" icon={<ArrowLeftOutlined />} onClick={() => navigate(`/${adminPath}/plugins`)} style={{ color: _isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.65)', padding: '4px 8px' }} />
          <div style={{
            width: 36, height: 36, borderRadius: 8, background: 'rgba(22,119,255,0.1)',
            display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#1677ff'
          }}>
            {pluginIcons[plugin.name] || <AppstoreOutlined style={{ fontSize: 20 }} />}
          </div>
          <div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              <Title level={4} style={{ margin: 0, color: _isLight ? '#1f2937' : '#fff', lineHeight: 1.3 }}>{t(`plugin_titles.${plugin.name}`, plugin.title)}</Title>
              {renderPluginStoragePill()}
            </div>
            <Text style={{ color: _isLight ? 'rgba(0,0,0,0.3)' : 'rgba(255,255,255,0.3)', fontSize: 12 }}>{plugin.name}</Text>
          </div>
        </div>
        {plugin.name === 'model_market_home' && isEnabled && (
          <Button icon={<EyeOutlined />} href="/" target="_blank" rel="noopener noreferrer">预览门户</Button>
        )}
        {(plugin.name === 'site_portal' || plugin.name === 'site_portal_pro') && (
          <div>
            <Button
              icon={<EyeOutlined />}
              onClick={() => window.open(plugin.name === 'site_portal_pro' ? '/home-pro' : '/home', '_blank')}
            >
              预览门户
            </Button>
          </div>
        )}
        {plugin.name === 'mcp_service' && (
          <div>
            <Button icon={<EyeOutlined />} href="/mcp" target="_blank">
              {t('mcp_service:open_standalone_page', '打开 /mcp 单页')}
            </Button>
          </div>
        )}
      </div>

      {isStorageMissing && activeTabKey !== storageHint?.storageTabKey && (
        <Alert
          type="warning"
          showIcon
          style={{ marginTop: 8, marginBottom: 8, padding: '8px 12px', fontSize: 12 }}
          message={`未配置存储桶：${storageHint!.usage}。`}
          action={
            <Button size="small" type="primary" ghost onClick={jumpToPluginStorage}>
              {hasIndependentStorageTab ? '去配置存储' : '去配置站点存储'}
            </Button>
          }
        />
      )}



      {/* Tabs */}
      <Tabs
        activeKey={activeTabKey}
        onChange={handleTabChange}
        onTabClick={handleTabClick}
        tabBarStyle={{ marginBottom: name === 'playground_2026' && activeTabKey === 'playground_schemes' ? 4 : 12 }}
        items={
          isMarketHome ? [
            { key: 'basic', label: '基本配置', children: basicTab },
            { key: 'portal_manager', label: '门户设置', children: <PluginModule><ModelPortalManager /></PluginModule> },
            { key: 'storage', label: '门户存储配置', forceRender: true, children: storageTab },
          ] : currentDyn
            ? (() => {
              const dynBasicTab = {
                key: 'basic',
                label: plugin.name === 'mcp_service' ? t('mcp_service:tab_basic', '基本配置') : '基本配置',
                children: basicTab,
              };
              const dynTabs = [
                ...(currentDyn.tabs
                  ? currentDyn.tabs.flatMap((tab: any) => [
                      {
                        key: tab.key,
                        label: plugin.name === 'mcp_service'
                          ? t(`mcp_service:tab_${tab.key}`, tab.label)
                          : tab.label,
                        // 仅激活时挂载：离开 tab 卸载面板，停掉轮询/定时请求
                        children: activeTabKey === tab.key ? (
                          <PluginModule>
                            {React.createElement(cachedLazy(`${name}:${tab.key}`, tab.component))}
                          </PluginModule>
                        ) : null,
                      },
                      ...(((name === 'upstream_asset_relay' && tab.key === 'uar_bindings')
                        || (name === 'kling_extension_apis' && tab.key === 'bindings')
                        || (name === 'file_library' && tab.key === 'quota_policy'))
                        ? [
                            {
                              key: 'api_access',
                              label: 'API 接口调用',
                              children: (
                                <ApiAccessConfig
                                  key={`${plugin.name}-${plugin.allowed_levels || 'all'}`}
                                  pluginNs={plugin.name}
                                  levels={levels}
                                  allowedLevels={plugin.allowed_levels || 'all'}
                                />
                              ),
                            },
                          ]
                        : []),
                    ])
                  : currentDyn.component
                    ? [
                        {
                          key: 'plugin_panel',
                          label: currentDyn.title,
                          children: activeTabKey === 'plugin_panel' ? (
                            <PluginModule>
                              {React.createElement(cachedLazy(`${name}:plugin_panel`, currentDyn.component!))}
                            </PluginModule>
                          ) : null,
                        }
                      ]
                    : []),
                // 独立 TOS/COS 表单（可单独配置或跟随站点存储）
                ...((name === 'upstream_asset_relay' || name === 'file_library' || name === 'merchant_center')
                  ? [
                      { key: 'storage', label: renderStorageTabLabel('存储配置'), children: storageTab },
                    ]
                  : []),
              ];
              return plugin.name === 'tkeapi_model_source' || plugin.name === 'api_hosting'
                ? [...dynTabs, dynBasicTab]
                : [dynBasicTab, ...dynTabs];
            })()
            : plugin.name === 'playground_2026'
              ? [
                { key: 'basic', label: pg2026T('admin_tab_basic', '基本配置'), children: basicTab },
                { key: 'playground_basic_features', label: pg2026T('admin_tab_basic_features', '创作基本功能'), children: (
                  <PluginModule>
                    <PlaygroundChatConfigTab
                      key={basicFeaturesResetKey}
                      items={userNavModules}
                      homeToolkitChips={homeToolkitChips}
                      onHomeToolkitChipsChange={setHomeToolkitChips}
                      videoEditEnabled={videoEditEnabled}
                      onVideoEditEnabled={setVideoEditEnabled}
                      lipsyncEnabled={lipsyncEnabled}
                      onLipsyncEnabled={setLipsyncEnabled}
                      isLight={_isLight}
                    />
                  </PluginModule>
                ) },
                { key: 'playground_models', label: pg2026T('admin_tab_models', '创作模型管理'), children: playground2026ModelTab },
                { key: 'playground_schemes', label: pg2026T('admin_tab_schemes', '创作方案配置'), children: playground2026SchemeTab },
                { key: 'playground_image_edit', label: pg2026T('admin_image_edit', '图片编辑器配置'), children: (
                  <PluginModule>
                    <PlaygroundImageEditConfigTab
                      imageEditEnabled={imageEditEnabled}
                      onImageEditEnabled={setImageEditEnabled}
                      saving={savingImageEditConfig}
                      onSave={handleSaveImageEditConfig}
                      isLight={_isLight}
                    />
                  </PluginModule>
                ) },
                { key: 'playground_workflow', label: pg2026T('admin_tab_workflow', '工作流配置'), children: (
                  <PluginModule>
                    <PlaygroundWorkflowConfigTab
                      userNavModules={userNavModules}
                      setUserNavModules={setUserNavModules}
                      workflowNodeLimit={workflowNodeLimit}
                      setWorkflowNodeLimit={setWorkflowNodeLimit}
                      volcEnhancePluginActive={volcEnhancePluginActive}
                      pgAdvancedNodes={pgAdvancedNodes}
                      setPgAdvancedNodes={setPgAdvancedNodes}
                      savingWorkflowConfig={savingWorkflowConfig}
                      onSaveWorkflowConfig={handleSaveWorkflowConfig}
                      isLight={_isLight}
                    />
                  </PluginModule>
                ) },
                { key: 'playground_theme_style', label: pg2026T('admin_tab_theme_style', '主题风格'), children: <PluginModule><PlaygroundThemeStyleConfigTab isLight={_isLight} /></PluginModule> },
                { key: 'pg_storage', label: renderStorageTabLabel(pg2026T('admin_tab_storage', '存储配置')), children: storageTab },
              ]
            : plugin.name === 'playground'
              ? [
                { key: 'basic', label: '基本配置', children: basicTab },
                { key: 'pg_storage', label: renderStorageTabLabel('存储配置'), children: storageTab },
                { key: 'playground_models', label: '创作模型管理', children: playgroundLegacyModelTab },
                { key: 'playground_schemes', label: '创作方案配置', children: playgroundLegacySchemeTab },
                { key: 'playground_advanced_nodes', label: '高级节点配置', children: playgroundAdvancedNodesTab },
                { key: 'playground_agent_config', label: 'AI智能体配置', children: playgroundAgentConfigTab },
              ]
                  : plugin.name === 'model_marketplace'
                    ? [
                      { key: 'basic', label: '基本配置', children: basicTab },
                      {
                        key: 'marketplace_models',
                        label: '模型列表',
                        children: (
                          <MarketplaceModelsTab
                            mpModels={mpModels}
                            setMpModels={setMpModels}
                            pgModels={pgModels}
                            setPgModels={setPgModels}
                            providersStats={pgProvidersStats}
                            apiProvidersStats={pgApiProvidersStats}
                            typesStats={pgTypesStats}
                            levels={levels}
                            adminGroups={adminGroups}
                            pgSchemes={pgSchemes}
                            mpOpenAllLevelIds={mpOpenAllLevelIds}
                            mpDisplayMode={mpDisplayMode}
                            setMpDisplayMode={setMpDisplayMode}
                            mpShowHaChannelPricing={mpShowHaChannelPricing}
                            setMpShowHaChannelPricing={setMpShowHaChannelPricing}
                            savingMarketplace={savingMarketplace}
                            onSaveMarketplaceConfig={handleSaveMarketplaceConfig}
                            onSortChange={handleMpSortChange}
                            onDescChange={handleMpDescChange}
                            onOpenAllLevelIdsChange={handleMpOpenAllLevelIdsChange}
                            _isLight={_isLight}
                            pluginName={name}
                          />
                        ),
                      },
                      { key: 'marketplace_trending', label: '热门推荐', children: <PluginModule><MarketplaceTrendingTab config={mpTrendingConfig} onChange={setMpTrendingConfig} onSave={handleSaveMarketplaceConfig} saving={savingMarketplace} allModels={mpModels} allProviders={pgProvidersStats} /></PluginModule> },
                      { key: 'marketplace_price_history', label: '模型价格变动', children: <PluginModule><MarketplacePriceHistoryTab config={mpPriceHistoryConfig} onChange={setMpPriceHistoryConfig} onSave={handleSaveMarketplaceConfig} saving={savingMarketplace} pluginName={name} /></PluginModule> },
                      { key: 'marketplace_availability', label: '模型可用度', children: <PluginModule><MarketplaceAvailabilityTab config={mpAvailabilityConfig} onChange={setMpAvailabilityConfig} onSave={handleSaveMarketplaceConfig} saving={savingMarketplace} pluginName={name} /></PluginModule> },
                      {
                        key: 'marketplace_user_view',
                        label: '广场用户视角',
                        children: (
                          <PluginModule>
                            <MarketplaceUserViewTab
                              enabled={mpLevelSwitchEnabled}
                              adminLevelsRule={mpAdminLevelSwitchRule}
                              userLevelsRule={mpUserLevelSwitchRule}
                              levels={levels}
                              adminGroups={adminGroups}
                              isLight={_isLight}
                              saving={savingMpLevelSwitch}
                              onSave={handleSaveMpLevelSwitch}
                            />
                          </PluginModule>
                        ),
                      },
                    ]
                        : plugin.name === 'site_portal'
                          ? [
                            { key: 'portal_manager', label: '门户管理', children: <PluginModule><PortalManager /></PluginModule> },
                            { key: 'style_selection', label: '风格选择', children: <PluginModule><PortalStyleSelection /></PluginModule> },
                            { key: 'basic', label: '基本配置', children: basicTab },
                            { key: 'storage', label: renderStorageTabLabel('门户存储配置'), children: storageTab },
                          ]
                        : plugin.name === 'site_portal_pro'
                          ? [
                            { key: 'portal_manager', label: '门户管理', children: <PluginModule><PortalManagerPro /></PluginModule> },
                            {
                              key: 'article_manager',
                              label: '栏目文章',
                              children: activeTabKey === 'article_manager' ? (
                                <PluginModule>
                                  <PortalArticleManagerPro key={articleTabResetKey} />
                                </PluginModule>
                              ) : null,
                            },
                            { key: 'docs_manager', label: 'DOCS文档', children: <PluginModule><PortalDocsManager /></PluginModule> },
                            { key: 'style_selection', label: '风格选择', children: <PluginModule><PortalStyleSelectionPro /></PluginModule> },
                            { key: 'basic', label: '基本配置', children: basicTab },
                            { key: 'storage', label: renderStorageTabLabel('门户存储配置'), children: storageTab },
                          ]
                        : (plugin.name === 'asset_manager' || plugin.name === 'asset_manager_intl')
                            ? [
                              { key: 'basic', label: '基本配置', children: basicTab },
                              { key: 'api_access', label: 'API 接口调用', children: (
                                <ApiAccessConfig
                                  key={`${plugin.name}-${plugin.allowed_levels || 'all'}`}
                                  pluginNs={plugin.name}
                                  levels={levels}
                                  allowedLevels={plugin.allowed_levels || 'all'}
                                />
                              )},
                              { key: 'storage', label: renderStorageTabLabel('存储配置'), children: storageTab },
                              { key: 'moderation', label: '素材配置', children: <AssetModerationTab pluginNs={name || 'asset_manager'} isLight={_isLight} /> },
                              {
                                key: 'moderation_query',
                                label: '风控查询',
                                // 仅激活时挂载，避免 Tabs 保活导致抢焦点/多余渲染
                                children: activeTabKey === 'moderation_query'
                                  ? <ModerationQuery key={plugin.name} pluginNs={plugin.name} />
                                  : null,
                              },
                              { key: 'audit_log', label: '审核日志', children: <AssetAuditLogsTab pluginNs={name || 'asset_manager'} isLight={_isLight} /> },
                              { key: 'preset', label: '预设素材', children: <AdminPresetAssets pluginNs={plugin.name} /> },
                              { key: 'relay_convert', label: '转换素材', children: <RelayConvertAssets pluginNs={plugin.name} /> },
                              { key: 'api_proxy', label: 'API 素材', children: <ApiProxyAssets pluginNs={plugin.name} /> },
                              { key: 'cloud_assets', label: '云端素材', children: <CloudAssetsTab pluginNs={plugin.name} /> },
                              { key: 'api_log', label: '接口日志', children: <AssetApiLogsTab pluginNs={plugin.name} isLight={_isLight} /> },
                            ]
                            : [
                              { key: 'basic', label: '基本配置', children: basicTab },
                            ]
        }
      />


    </div>
  );
};

const PluginConfig: React.FC = () => {
  const { name } = useParams();
  return (
    <App style={{ height: '100%', width: '100%' }}>
      <AppMessageBridge>
        <PluginConfigInner key={name} />
      </AppMessageBridge>
    </App>
  );
};

export default PluginConfig;
