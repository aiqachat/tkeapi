/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState, useMemo, startTransition } from 'react';
import { Table, Button, Space, Tag, Modal, Form, Input, InputNumber, message, Popconfirm, Card, Typography, Select, Progress, Grid, Radio, Tabs, Timeline, Row, Col, Tooltip, DatePicker, Statistic, Spin, Switch, Alert, Checkbox, App, theme, Avatar, Upload } from 'antd';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import { listPagination, useListPager } from '../../components/ListPagination';
import BatchExitButton from '../../components/BatchExitButton';
import BatchToolbarCollapse from '../../components/BatchToolbarCollapse';
import ModelSelector from '../../components/ModelSelector';
import WalletBalanceDisplay from '../../components/WalletBalanceDisplay';
import WalletDetailsView from '../../components/WalletDetailsView';
import UserKycListManager from '../../components/UserKycListManager';
import UserCouponPanel from './UserCouponPanel';
import UserTeamPanel from './UserTeamPanel';
import {
  getModelEffectiveSiteFloor,
  getSeedance2Resolutions,
  isModelResolutionDiscountActive,
  sortResolutionKeys,
} from '../Models/discountSchedule';
import { billingRuleHasCacheRead } from '../Models/RateDisplay';
import { FilterOutlined } from '@ant-design/icons';
import { DISC_SITE_FLOOR, decodeUserLevelDiscountMask } from '../../utils/userLevelDiscount';
import {
  buildUserDiscountEndPickerProps,
  computeQuickExpiryWallTime,
  isUserDiscountExpired,
  packUserModelDiscounts,
  parseUserModelDiscounts,
  QUICK_EXPIRY_PRESETS,
  type UserModelDiscountConfig,
} from './userModelDiscounts';
import IpbotDetailModal, { IpbotInlineExtras, normalizeIpbotKey } from './IpbotDetailModal';
import type { IpbotHealthInfo } from './IpbotDetailModal';
import AvatarCropModal from '../../components/AvatarCropModal';
import { KYC_FILTER_KEYS, kycFilterColor, kycFilterLabel, matchesKycFilter, type UserKycFilter, UserNameCell, UserRemark, UserRegistrationCell, UserLevelCell, userTypeColumnFilter, isRealEmail, isLevelDiscountEnabled, KycStatusTags, ModelDiscountHoverTag, USER_TYPE_META, USER_TYPE_OPTIONS, renderUserTypeTag } from './UserListCells';
import { PlusOutlined, EditOutlined, EyeOutlined, DeleteOutlined, UserOutlined, WalletOutlined, LoginOutlined, ArrowLeftOutlined, CloseOutlined, SearchOutlined, IdcardOutlined, CheckSquareOutlined, CheckCircleOutlined, StopOutlined, CreditCardOutlined, SettingOutlined, FileTextOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import i18n from '../../i18n';
import { useLocation, useNavigate, useParams, useSearchParams } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import { usePlainTokenAction } from '../../components/usePlainTokenAction';
import { buildSensitiveGuardHeaders } from '../../utils/tokenSecret';
import { findCoveringIpRule, findExactIpRule } from '../admin/SecurityIpModal';

const TAB_KEY_TO_SLUG: Record<string, string> = {
  '1': 'basic',
  '2': 'detail',
  '3': 'binding',
  '5': 'payment',
  '9': 'team',
  '4': 'discount',
  '6': 'kyc',
  '7': 'invoices',
  '8': 'coupons',
};

const SLUG_TO_TAB_KEY: Record<string, string> = {
  basic: '1',
  '1': '1',
  detail: '2',
  '2': '2',
  binding: '3',
  bind: '3',
  '3': '3',
  payment: '5',
  pay: '5',
  '5': '5',
  discount: '4',
  '4': '4',
  kyc: '6',
  '6': '6',
  team: '9',
  '9': '9',
  invoices: '7',
  invoice: '7',
  '7': '7',
  coupons: '8',
  '8': '8',
};
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { isCardPoolMode } from '../../utils/siteMode';
import { useThemeStore } from '../../store/theme';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import generateUUID from '../../utils/uuid';

import type { User, UserKyc, UserLevel } from '../../types';
import dayjs from 'dayjs';
import { formatApiDateTime } from '../../utils/timedisplay';
import { formatRate } from '../../utils/timeMultipliers';
import { timedisplayNow, toAbsoluteDateParam } from '../../utils/dateRangeParams';
import { Resizable } from 'react-resizable';
import type { ResizeCallbackData } from 'react-resizable';

function birthYmPayload(value: unknown): string {
  if (dayjs.isDayjs(value)) {
    return value.isValid() ? value.format('YYYY-MM') : '';
  }
  if (typeof value === 'string') return value.trim();
  return '';
}

const ResizableTitle = (props: any) => {
  const { onResize, width, ...restProps } = props;
  const thRef = React.useRef<HTMLTableCellElement>(null);

  if (!width) {
    return <th {...restProps} />;
  }

  return (
    <Resizable
      width={width}
      height={0}
      handle={
        <span
          className="react-resizable-handle"
          onClick={(e) => {
            e.stopPropagation();
          }}
          style={{
            position: 'absolute',
            right: 0,
            bottom: 0,
            zIndex: 1,
            width: '10px',
            height: '100%',
            cursor: 'col-resize',
            display: 'block'
          }}
        />
      }
      onResize={(e, { size }) => {
        // Bypass React state for 60fps native performance during dragging
        if (thRef.current) {
          const index = Array.from(thRef.current.parentNode!.children).indexOf(thRef.current);
          const tableContainer = thRef.current.closest('.ant-table');
          if (tableContainer) {
            const colgroups = tableContainer.querySelectorAll('colgroup');
            colgroups.forEach(cg => {
              const col = cg.children[index] as HTMLElement;
              if (col) {
                col.style.width = `${Math.max(size.width, 80)}px`;
                col.style.minWidth = `${Math.max(size.width, 80)}px`;
              }
            });
          }
        }
      }}
      onResizeStop={onResize}
      draggableOpts={{ enableUserSelectHack: false }}
    >
      <th ref={thRef} {...restProps} style={{ ...restProps.style, position: 'relative' }} />
    </Resizable>
  );
};

const { Title, Text } = Typography;
const { Option } = Select;
const { useBreakpoint } = Grid;

// Helper: check if email is a real user-bound email (not a placeholder)

type ContactKind = 'email' | 'mobile' | 'wechat';
type ClickFilterKind = ContactKind | 'ip';
type ContactFilter = { kind: ClickFilterKind; value: string };
type ContactBindInfo = {
  kind: ContactKind;
  value: string;
  bound_count: number;
  limit: number;
  default_limit: number;
  is_override: boolean;
};

/** 超级管理员：role=admin 且未绑定管理员等级 */
const isSuperAdminUser = (user?: Pick<User, 'role' | 'admin_group_id'> | null) =>
  !!user && user.role === 'admin' && !user.admin_group_id;

/** 判断用户等级是否为单选「模型站点折扣限价」模式 */
function isSiteFloorDiscountMode(discountType?: number | null) {
  return decodeUserLevelDiscountMask(discountType) === DISC_SITE_FLOOR;
}

/** 已配置至少一条用户模型单独折扣 */
function hasConfiguredModelDiscount(modelDiscounts?: string | null) {
  return Object.keys(parseUserModelDiscounts(modelDiscounts)).length > 0;
}

/** 现金账户是否已欠费（与后端 money::is_cash_in_arrears 一致：balance + credit_limit < 0；当天/当月模式仅筛期内新进入欠费的用户） */
function isUserInArrears(
  user: Pick<User, 'balance' | 'credit_limit'>,
  walletTimeFilter: 'all' | 'month' | 'day' = 'all',
  periodStat?: { system_cost: number; gift_cost: number; cash_credit_delta?: number },
) {
  const currentAvail = (user.balance || 0) + (user.credit_limit || 0);
  if (Math.round(currentAvail * 1_000_000) >= 0) return false;
  if (walletTimeFilter === 'all') return true;
  const systemCost = periodStat?.system_cost || 0;
  const cashCreditDelta = periodStat?.cash_credit_delta || 0;
  const prevAvail = currentAvail + systemCost - cashCreditDelta;
  return Math.round(prevAvail * 1_000_000) >= 0;
}

type UserFeatureFilter = 'all' | 'credit' | 'model_discount' | 'arrears';

const REGISTER_SOURCE_CHANNEL_META: Record<string, { readonly label: string; color?: string }> = {
  system_add: { get label() { return i18n.t('users.reg_source_system_add', '系统添加'); }, color: 'purple' },
  username: { get label() { return i18n.t('users.reg_source_username', '用户名注册'); } },
  email: { get label() { return i18n.t('users.reg_source_email', '邮箱注册'); }, color: 'cyan' },
  mobile: { get label() { return i18n.t('users.reg_source_mobile', '手机号注册'); }, color: 'geekblue' },
  wechat: { get label() { return i18n.t('users.reg_source_wechat', '微信授权'); }, color: 'success' },
  google: { get label() { return i18n.t('users.reg_source_google', 'Google 授权'); }, color: 'blue' },
  invite: { get label() { return i18n.t('users.reg_source_invite', '邀请注册'); }, color: 'green' },
};

function renderRegisterSource(registerSource?: string | null) {
  const src = (registerSource || '').trim();
  if (!src) {
    return <Typography.Text>{i18n.t('users.ipbot_unknown', '未知')}</Typography.Text>;
  }
  if (src.startsWith('invite_')) {
    const channel = src.slice('invite_'.length);
    const chMeta = REGISTER_SOURCE_CHANNEL_META[channel];
    return (
      <Space size={6} wrap>
        <Tag color="green" style={{ margin: 0 }}>{i18n.t('users.reg_source_invite', '邀请注册')}</Tag>
        {chMeta ? (
          <Tag color={chMeta.color} style={{ margin: 0 }}>{chMeta.label}</Tag>
        ) : (
          <Tag style={{ margin: 0 }}>{channel}</Tag>
        )}
      </Space>
    );
  }
  const meta = REGISTER_SOURCE_CHANNEL_META[src];
  if (meta) {
    return <Tag color={meta.color} style={{ margin: 0 }}>{meta.label}</Tag>;
  }
  return <Typography.Text>{src}</Typography.Text>;
}

const USER_LIST_SORT_ROWS = [
  { key: 'balance', get label() { return i18n.t('users.sort_balance', '系统钱包余额'); } },
  { key: 'gift_balance', get label() { return i18n.t('users.sort_gift_balance', '赠送钱包余额'); } },
  { key: 'credit_limit', get label() { return i18n.t('users.sort_credit_limit', '信控额度'); } },
  { key: 'consumption', get label() { return i18n.t('users.sort_consumption', '消费合计'); } },
  { key: 'commission', get label() { return i18n.t('users.sort_commission', '佣金钱包'); } },
] as const;

type UserListSort =
  | 'default'
  | 'balance_desc' | 'balance_asc'
  | 'gift_balance_desc' | 'gift_balance_asc'
  | 'credit_limit_desc' | 'credit_limit_asc'
  | 'consumption_desc' | 'consumption_asc'
  | 'commission_desc' | 'commission_asc';

const userListSortOptions: { value: UserListSort; readonly label: string }[] = [
  { value: 'default', get label() { return i18n.t('users.sort_default', '默认排序'); } },
  ...USER_LIST_SORT_ROWS.flatMap((row) => [
    { value: `${row.key}_desc` as UserListSort, get label() { return `${row.label} ↓`; } },
    { value: `${row.key}_asc` as UserListSort, get label() { return `${row.label} ↑`; } },
  ]),
];

const IP_REGION_CACHE_KEY = 'tke_ip_region_cache_v1';
const MAX_IP_REGION_CACHE_ENTRIES = 2500;

function readLocalIpRegionCache(): Record<string, string> {
  try {
    const raw = localStorage.getItem(IP_REGION_CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return {};
    return parsed as Record<string, string>;
  } catch {
    return {};
  }
}

function writeLocalIpRegionCache(cache: Record<string, string>): void {
  try {
    const keys = Object.keys(cache);
    const next =
      keys.length > MAX_IP_REGION_CACHE_ENTRIES
        ? Object.fromEntries(keys.slice(-MAX_IP_REGION_CACHE_ENTRIES).map((k) => [k, cache[k]]))
        : cache;
    localStorage.setItem(IP_REGION_CACHE_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota errors
  }
}

function isCacheableIpRegion(label?: string | null): boolean {
  const t = (label || '').trim();
  return Boolean(t && t !== '查询中...' && t !== '待查询');
}

const Users: React.FC = () => {
  const { themeMode } = useThemeStore();
  const _isLight = themeMode === 'light';
  const { modal } = App.useApp();
  const { token } = theme.useToken();
  const { t } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const { actionId, tab: routeTab } = useParams<{ actionId?: string; tab?: string }>();
  const [searchParams, setSearchParams] = useSearchParams();
  const queryTab = searchParams.get('tab');
  const [userLoading, setUserLoading] = useState(false);
  const loadingUserIdRef = React.useRef<string | null>(null);

  const screens = useBreakpoint();
  const isAdminPage = /^\/[^/]+\/admins(\/|$)/.test(location.pathname);
  const targetRole = isAdminPage ? 'admin' : 'user';
  const currentUser = useAuthStore((s) => s.user);
  const canEdit = canEditAdminMenu(currentUser, 'users', isAdminPage ? 'users.admins' : 'users.list');
  const canEditBasicSettings = canEditAdminMenu(currentUser, 'settings', 'settings.basic');
  
  const { settings, updateStoreSettings, fetchSettings } = useSettingsStore();

  useEffect(() => {
    fetchSettings();
  }, [fetchSettings]);
  const adminPath = settings?.site?.admin_path || 'admin1688';
  const basePath = isAdminPage ? 'admins' : 'users';
  const isInvoiceEnabled = settings?.invoices?.invoice_enabled !== false;
  const isChinaInvoiceMode = settings?.invoices?.invoice_mode === 'china';
  const invoiceBtnTitle = isChinaInvoiceMode
    ? t('users.invoice_btn_china', '增值税开票历史')
    : t('users.invoice_btn_intl', '商业发票与付款收据');

  const rawTab = routeTab || queryTab;
  const resolvedTabKey = useMemo(() => {
    if (!rawTab) return '1';
    return SLUG_TO_TAB_KEY[rawTab.toLowerCase()] || rawTab;
  }, [rawTab]);
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const [allUsers, setAllUsers] = useState<User[]>([]);
  const [users, setUsers] = useState<User[]>([]);
  const [userLevels, setUserLevels] = useState<UserLevel[]>([]);
  const [adminGroups, setAdminGroups] = useState<any[]>([]);
  const [loading, setLoading] = useState(true);
  const [isModalVisible, setIsModalVisible] = useState(false);
  const [editingUser, setEditingUser] = useState<User | null>(null);
  const [saveMode, setSaveMode] = useState<'stay' | 'exit' | null>(null);
  const saveLoading = saveMode !== null;
  const saveIntentRef = React.useRef<'stay' | 'exit'>('stay');
  const [avatarUploading, setAvatarUploading] = useState(false);
  const [avatarCropFile, setAvatarCropFile] = useState<File | null>(null);
  const [isRechargeModalVisible, setIsRechargeModalVisible] = useState(false);
  const [rechargingUser, setRechargingUser] = useState<User | null>(null);
  const [rechargeLoading, setRechargeLoading] = useState(false);
  const { runWithTotpRetry, totpModal } = usePlainTokenAction();

  const [walletTimeFilter, setWalletTimeFilter] = useState<'all' | 'month' | 'day'>(() => {
    const saved = localStorage.getItem('walletTimeFilter');
    return saved === 'all' || saved === 'month' || saved === 'day' ? saved : 'month';
  });
  const [monthConsumptionMap, setMonthConsumptionMap] = useState<Record<string, { system_cost: number; gift_cost: number; cash_credit_delta?: number }>>({});
  const [consumptionStatsReady, setConsumptionStatsReady] = useState<boolean>(false);
  const [usersVersion, setUsersVersion] = useState<number>(0);
  const [isBatchEditMode, setIsBatchEditMode] = useState<boolean>(false);
  const [selectedRowKeys, setSelectedRowKeys] = useState<React.Key[]>([]);
  const [batchLoading, setBatchLoading] = useState<boolean>(false);
  const [batchProgress, setBatchProgress] = useState<{
    label: string;
    total: number;
    processed: number;
    succeeded: number;
    failed: number;
  } | null>(null);
  const batchCancelRef = React.useRef<boolean>(false);
  const { page: currentPage, pageSize, setPage: setCurrentPage, onChange: onPageChange } = useListPager();

  useEffect(() => {
    if (users.length === 0 || walletTimeFilter === 'all') {
      setMonthConsumptionMap({});
      setConsumptionStatsReady(true);
      return;
    }
    let cancelled = false;
    setConsumptionStatsReady(false);
    const userIds = users.map(u => u.id);
    const unit = walletTimeFilter === 'day' ? 'day' : 'month';
    const now = timedisplayNow();
    request.post('/users/consumption/stats_batch', {
      user_ids: userIds,
      start_date: toAbsoluteDateParam(now.startOf(unit)),
      end_date: toAbsoluteDateParam(now.endOf(unit), true),
    }, { skipErrorHandler: true } as any).then((res: any) => {
      if (cancelled) return;
      setMonthConsumptionMap(res || {});
      setConsumptionStatsReady(true);
    }).catch((e) => {
      if (cancelled) return;
      console.error('Failed to fetch month consumption stats', e);
      setMonthConsumptionMap({});
      setConsumptionStatsReady(true);
    });
    return () => {
      cancelled = true;
    };
  }, [walletTimeFilter, usersVersion]);

  const [columnsWidths, setColumnsWidths] = useState<Record<string, number>>({
    uid: 100,
    username: 320,
    registration_info: 340,
    user_group: 150,
    balance: 320,
    actions: 120,
  });

  const handleResize = (key: string) => (_e: React.SyntheticEvent<Element>, { size }: ResizeCallbackData) => {
    setColumnsWidths((prev) => ({ ...prev, [key]: Math.max(size.width, 80) }));
  };
  const [searchText, setSearchText] = useState('');
  const [contactFilter, setContactFilter] = useState<ContactFilter | null>(null);
  const [contactBind, setContactBind] = useState<ContactBindInfo | null>(null);
  const [limitModalOpen, setLimitModalOpen] = useState(false);
  const [limitSaving, setLimitSaving] = useState(false);
  const [limitDraft, setLimitDraft] = useState(5);
  const queryGroupParam = searchParams.get('group') || searchParams.get('user_group') || searchParams.get('level');
  const [filterGroup, setFilterGroup] = useState<string>(() => queryGroupParam || 'all');

  useEffect(() => {
    const qGroup = searchParams.get('group') || searchParams.get('user_group') || searchParams.get('level');
    if (isAdminPage) {
      setFilterGroup(qGroup || 'all');
      return;
    }
    if (qGroup) {
      if (userLevels.length > 0) {
        const matched = userLevels.find((l: any) => l.group_key === qGroup || String(l.id) === qGroup);
        if (matched) {
          setFilterGroup(matched.group_key);
          return;
        }
      }
      setFilterGroup(qGroup);
    } else {
      setFilterGroup('all');
    }
  }, [searchParams, userLevels, isAdminPage]);

  const handleFilterGroupChange = (val: string) => {
    setFilterGroup(val);
    const newParams = new URLSearchParams(searchParams);
    if (val && val !== 'all') {
      newParams.set('group', val);
      newParams.delete('user_group');
      newParams.delete('level');
    } else {
      newParams.delete('group');
      newParams.delete('user_group');
      newParams.delete('level');
    }
    setSearchParams(newParams, { replace: true });
  };

  const [filterReferrer, setFilterReferrer] = useState('');
  const [featureFilter, setFeatureFilter] = useState<UserFeatureFilter>('all');
  const [userTypeFilter, setUserTypeFilter] = useState<string>('all');
  const [kycFilter, setKycFilter] = useState<UserKycFilter>('all');
  /** 排序：默认 / 系统钱包 / 赠送钱包 / 信控 / 消费合计 / 佣金钱包，升降序各一个值 */
  const [listSort, setListSort] = useState<UserListSort>('default');
  const [sortMenuOpen, setSortMenuOpen] = useState(false);
  const [form] = Form.useForm();
  const watchedEmail = Form.useWatch('email', form);
  const watchedMobile = Form.useWatch('mobile', form);
  const watchedWechatId = Form.useWatch('wechat_id', form);
  const [rechargeForm] = Form.useForm();
  const rechargeActionType = Form.useWatch('actionType', rechargeForm);
  const rechargeWalletType = Form.useWatch('walletType', rechargeForm) || 'system';

  // ── 钱包明细弹窗状态 ──
  const [walletDetailUser, setWalletDetailUser] = useState<User | null>(null);
  const [walletDetailTab, setWalletDetailTab] = useState('system');
  const [walletRecharges, setWalletRecharges] = useState<any[]>([]);
  const [walletDetailLoading, setWalletDetailLoading] = useState(false);
  // 缓存：{ userId: { data: [...], time: timestamp } }
  const walletCacheRef = React.useRef<Record<string, { data: any[]; time: number }>>({});
  const walletDetailReqRef = React.useRef(0);
  const WALLET_CACHE_TTL = 30 * 1000; // 30秒

  // ── 模型折扣 Tab 相关状态 ──
  const [availableModels, setAvailableModels] = useState<any[]>([]);
  const [unlistedModels, setUnlistedModels] = useState<any[]>([]);
  const [billingRules, setBillingRules] = useState<any[]>([]);
  /** 当前编辑用户的模型折扣数据（支持单值、Seedance 2 按分辨率折扣与到期时间） */
  const [discountMap, setDiscountMap] = useState<Record<string, UserModelDiscountConfig>>({});
  /** 已选用于设置折扣的模型 mid 列表 */
  const [discountMids, setDiscountMids] = useState<string[]>([]);
  const siteOperationTz = settings?.site?.default_timezone?.trim() || 'Asia/Shanghai';

  const billingRuleById = useMemo(() => {
    const map = new Map<number, any>();
    for (const br of billingRules) {
      if (br?.id != null) map.set(Number(br.id), br);
    }
    return map;
  }, [billingRules]);

  const unlistedByKey = useMemo(() => {
    const map = new Map<string, any>();
    for (const m of unlistedModels) {
      if (m.mid) map.set(String(m.mid), m);
      if (m.model_id && (!map.has(String(m.model_id)) || m.library_kind === 'unlisted')) {
        map.set(String(m.model_id), m);
      }
    }
    return map;
  }, [unlistedModels]);

  // ── 等级、用户类型与账号激活/禁用变更历史 ──
  const [levelLogs, setLevelLogs] = useState<any[]>([]);
  const [levelLogsLoading, setLevelLogsLoading] = useState(false);
  const [typeLogs, setTypeLogs] = useState<any[]>([]);
  const [typeLogsLoading, setTypeLogsLoading] = useState(false);
  const [statusLogs, setStatusLogs] = useState<any[]>([]);
  const [statusLogsLoading, setStatusLogsLoading] = useState(false);
  // ── 用户编辑与实名 Tab 控制 ──
  const [userEditActiveTab, setUserEditActiveTab] = useState('1');
  const [kycCount, setKycCount] = useState(0);

  const [localIpRegions, setLocalIpRegions] = useState<Record<string, string>>(() =>
    readLocalIpRegionCache(),
  );

  const hydrateUsersIpRegions = (rawUsers: User[]): User[] => {
    const baseCache = readLocalIpRegionCache();
    let cacheMutated = false;

    for (const u of rawUsers) {
      const regKey = normalizeIpbotKey(u.register_ip);
      const regDb = (u.register_ip_region || '').trim();
      if (regKey && isCacheableIpRegion(regDb) && baseCache[regKey] !== regDb) {
        baseCache[regKey] = regDb;
        cacheMutated = true;
      }
      const actKey = normalizeIpbotKey(u.last_active_ip);
      const actDb = (u.last_active_ip_region || '').trim();
      if (actKey && isCacheableIpRegion(actDb) && baseCache[actKey] !== actDb) {
        baseCache[actKey] = actDb;
        cacheMutated = true;
      }
    }

    if (cacheMutated) {
      writeLocalIpRegionCache(baseCache);
      setLocalIpRegions({ ...baseCache });
    }

    return rawUsers.map((u) => {
      const regKey = normalizeIpbotKey(u.register_ip);
      const actKey = normalizeIpbotKey(u.last_active_ip);
      const nextReg = (u.register_ip_region || '').trim() || (regKey ? baseCache[regKey] : '') || '';
      const nextAct =
        (u.last_active_ip_region || '').trim() || (actKey ? baseCache[actKey] : '') || '';
      if (
        nextReg === (u.register_ip_region || '') &&
        nextAct === (u.last_active_ip_region || '')
      ) {
        return u;
      }
      return {
        ...u,
        ...(nextReg ? { register_ip_region: nextReg } : {}),
        ...(nextAct ? { last_active_ip_region: nextAct } : {}),
      };
    });
  };

  const fetchUsers = async () => {
    setLoading(true);
    try {
      const resp = await (request.get('/users', { params: isAdminPage ? { role: 'admin' } : {} }) as unknown as Promise<{ data: User[] }>);
      const hydrated = hydrateUsersIpRegions(resp.data || []);
      setAllUsers(hydrated);
      // Filter by role
      const filteredUsers = hydrated.filter(u => u.role === targetRole);
      if (filteredUsers.length > 0 && walletTimeFilter !== 'all') {
        setConsumptionStatsReady(false);
      }
      setUsers(filteredUsers);
      setUsersVersion(v => v + 1);
      
      const levelsResp = await (request.get('/user_levels') as unknown as Promise<{ data: UserLevel[] }>);
      setUserLevels(levelsResp.data || []);

      const adminGroupsResp = await (request.get('/admin_groups') as unknown as Promise<{ data: any[] }>);
      setAdminGroups(adminGroupsResp.data);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    setIsBatchEditMode(false);
    setSelectedRowKeys([]);
    setContactFilter(null);
    setContactBind(null);
    setUserTypeFilter('all');
    setKycFilter('all');
    fetchUsers();
    // 加载模型列表用于折扣标识显示模型名称（仅首次）
    if (availableModels.length === 0) {
      request.get('/models').then((resp: any) => {
        if (resp?.data) setAvailableModels(resp.data);
      }).catch(() => {});
    }
    if (unlistedModels.length === 0) {
      request.get('/models', { params: { source: 'library' } }).then((resp: any) => {
        const rows = Array.isArray(resp?.data) ? resp.data : [];
        setUnlistedModels(rows);
      }).catch(() => {});
    }
    if (billingRules.length === 0) {
      request.get('/billing-rules').then((resp: any) => {
        const rows = Array.isArray(resp) ? resp : (Array.isArray(resp?.data) ? resp.data : []);
        setBillingRules(rows);
      }).catch(() => {});
    }
  }, [isAdminPage]);

  const displayedUsers = useMemo(() => {
    let result = users;
    
    if (filterGroup && filterGroup !== 'all') {
      result = isAdminPage
        ? result.filter(user => user.admin_group_id != null && String(user.admin_group_id) === filterGroup)
        : result.filter(user => user.user_group === filterGroup);
    }

    if (!isAdminPage && userTypeFilter !== 'all') {
      result = result.filter(user => (user.user_type || 'official') === userTypeFilter);
    }

    if (!isAdminPage && kycFilter !== 'all') {
      result = result.filter(user => matchesKycFilter(user, kycFilter));
    }

    if (!isAdminPage && featureFilter === 'credit') {
      result = result.filter(user => (user.credit_limit || 0) > 0);
    } else if (!isAdminPage && featureFilter === 'model_discount') {
      result = result.filter(user => hasConfiguredModelDiscount(user.model_discounts));
    } else if (!isAdminPage && featureFilter === 'arrears') {
      if (walletTimeFilter !== 'all' && !consumptionStatsReady) {
        result = [];
      } else {
        result = result.filter(user => isUserInArrears(user, walletTimeFilter, monthConsumptionMap[user.id]));
      }
    }

    const trimmedFilterReferrer = filterReferrer.trim();
    if (trimmedFilterReferrer) {
      const lowerRef = trimmedFilterReferrer.toLowerCase();
      result = result.filter(user => {
        if (!user.referred_by) return false;
        const referrerObj = allUsers.find(u => u.id === user.referred_by || u.uid === user.referred_by || u.username === user.referred_by);
        if (referrerObj) {
          return referrerObj.uid?.toLowerCase().includes(lowerRef) || 
                 referrerObj.username?.toLowerCase().includes(lowerRef) || 
                 (referrerObj.nickname && referrerObj.nickname.toLowerCase().includes(lowerRef));
        }
        return user.referred_by.toLowerCase().includes(lowerRef);
      });
    }
    
    if (contactFilter) {
      if (contactFilter.kind === 'email') {
        const want = contactFilter.value.toLowerCase();
        result = result.filter(user => isRealEmail(user.email) && user.email!.trim().toLowerCase() === want);
      } else if (contactFilter.kind === 'mobile') {
        result = result.filter(user => (user.mobile || '').trim() === contactFilter.value);
      } else if (contactFilter.kind === 'wechat') {
        result = result.filter(user => (user.wechat_id || '').trim() === contactFilter.value);
      } else {
        const want = contactFilter.value.toLowerCase();
        result = result.filter(user => (user.register_ip || '').trim().toLowerCase() === want);
      }
    }

    const trimmedSearchText = searchText.trim();
    if (trimmedSearchText) {
      const lower = trimmedSearchText.toLowerCase();
      result = result.filter(user => 
        user.username?.toLowerCase().includes(lower) ||
        user.uid?.toLowerCase().includes(lower) ||
        user.nickname?.toLowerCase().includes(lower) ||
        (isRealEmail(user.email) && user.email!.toLowerCase().includes(lower)) ||
        user.mobile?.toLowerCase().includes(lower) ||
        user.wechat_id?.toLowerCase().includes(lower) ||
        user.wechat_name?.toLowerCase().includes(lower) ||
        user.register_ip?.toLowerCase().includes(lower) ||
        user.admin_remark?.toLowerCase().includes(lower)
      );
    }

    if (listSort === 'balance_desc' || listSort === 'balance_asc') {
      result = [...result].sort((a, b) => {
        const balA = a.balance || 0;
        const balB = b.balance || 0;
        return listSort === 'balance_desc' ? balB - balA : balA - balB;
      });
    } else if (listSort === 'gift_balance_desc' || listSort === 'gift_balance_asc') {
      result = [...result].sort((a, b) => {
        const giftA = a.gift_balance || 0;
        const giftB = b.gift_balance || 0;
        return listSort === 'gift_balance_desc' ? giftB - giftA : giftA - giftB;
      });
    } else if (listSort === 'credit_limit_desc' || listSort === 'credit_limit_asc') {
      // 信控为 0 的用户不参与排序，固定排在有信控额度的用户之后
      const withCredit: typeof result = [];
      const noCredit: typeof result = [];
      for (const u of result) {
        if ((u.credit_limit || 0) > 0) withCredit.push(u);
        else noCredit.push(u);
      }
      withCredit.sort((a, b) => {
        const creditA = a.credit_limit || 0;
        const creditB = b.credit_limit || 0;
        return listSort === 'credit_limit_desc' ? creditB - creditA : creditA - creditB;
      });
      result = [...withCredit, ...noCredit];
    } else if (listSort === 'consumption_desc' || listSort === 'consumption_asc') {
      result = [...result].sort((a, b) => {
        const costA = walletTimeFilter !== 'all'
          ? (monthConsumptionMap[a.id]?.system_cost || 0)
          : (a.used_quota || 0);
        const costB = walletTimeFilter !== 'all'
          ? (monthConsumptionMap[b.id]?.system_cost || 0)
          : (b.used_quota || 0);
        return listSort === 'consumption_desc' ? costB - costA : costA - costB;
      });
    } else if (listSort === 'commission_desc' || listSort === 'commission_asc') {
      result = [...result].sort((a, b) => {
        const commA = a.commission_balance || 0;
        const commB = b.commission_balance || 0;
        return listSort === 'commission_desc' ? commB - commA : commA - commB;
      });
    }
    
    return result;
  }, [users, searchText, contactFilter, filterGroup, userTypeFilter, kycFilter, featureFilter, filterReferrer, allUsers, listSort, walletTimeFilter, monthConsumptionMap, consumptionStatsReady, isAdminPage]);

  // ===== 当前页用户列表（全选时仅全选当前页） =====
  const currentPageUsers = useMemo(() => {
    const startIndex = (currentPage - 1) * pageSize;
    return displayedUsers.slice(startIndex, startIndex + pageSize);
  }, [displayedUsers, currentPage, pageSize]);

  const [ipbotMap, setIpbotMap] = useState<Record<string, IpbotHealthInfo>>({});
  const [ipbotBatchLoading, setIpbotBatchLoading] = useState(false);
  const [ipbotModalOpen, setIpbotModalOpen] = useState(false);
  const [ipbotModalIp, setIpbotModalIp] = useState<string | null>(null);
  const [ipbotModalLoading, setIpbotModalLoading] = useState(false);
  const ipbotKnownRef = React.useRef<Set<string>>(new Set());
  const ipbotInflightRef = React.useRef<Set<string>>(new Set());
  const ipbotMountedRef = React.useRef(true);

  useEffect(() => {
    ipbotMountedRef.current = true;
    return () => {
      ipbotMountedRef.current = false;
    };
  }, []);

  // 统一读取单个 IP 的归属地（列表与「用户详细」100% 共用同一份落库 + 本地缓存数据）
  const resolveUserIpRegion = React.useCallback(
    (rawIp?: string | null, dbRegion?: string | null): string => {
      const saved = (dbRegion || '').trim();
      if (saved) return saved;
      const key = normalizeIpbotKey(rawIp);
      return key ? localIpRegions[key] || '' : '';
    },
    [localIpRegions],
  );

  const persistResolvedIpRegions = React.useCallback((entries: Record<string, string>) => {
    const validEntries: Record<string, string> = {};
    for (const [rawKey, label] of Object.entries(entries)) {
      const k = normalizeIpbotKey(rawKey);
      const trimmedLabel = (label || '').trim();
      if (k && isCacheableIpRegion(trimmedLabel)) {
        validEntries[k] = trimmedLabel;
      }
    }
    if (Object.keys(validEntries).length === 0) return;

    setLocalIpRegions((prev) => {
      let changed = false;
      const next = { ...prev };
      for (const [k, v] of Object.entries(validEntries)) {
        if (next[k] !== v) {
          next[k] = v;
          changed = true;
        }
      }
      if (!changed) return prev;
      writeLocalIpRegionCache(next);
      return next;
    });

    const patchUser = (u: User): User => {
      const regKey = normalizeIpbotKey(u.register_ip);
      const actKey = normalizeIpbotKey(u.last_active_ip);
      const regNext = regKey ? validEntries[regKey] : undefined;
      const actNext = actKey ? validEntries[actKey] : undefined;
      const regChanged = Boolean(regNext && u.register_ip_region !== regNext);
      const actChanged = Boolean(actNext && u.last_active_ip_region !== actNext);
      if (!regChanged && !actChanged) return u;
      return {
        ...u,
        ...(regChanged ? { register_ip_region: regNext } : {}),
        ...(actChanged ? { last_active_ip_region: actNext } : {}),
      };
    };

    setUsers((prev) => prev.map(patchUser));
    setAllUsers((prev) => prev.map(patchUser));
    setEditingUser((prev) => (prev ? patchUser(prev) : prev));
  }, []);

  // 仅针对既未落库也未写入本地缓存的全新 IP 补齐一次归属地；已获取过的 IP 0 在线请求直出
  const unresolvedIpSignature = useMemo(() => {
    if (isAdminPage) return '';
    const seen = new Set<string>();
    const list: string[] = [];
    const pushIfUnresolved = (rawIp?: string | null, dbRegion?: string | null) => {
      const raw = (rawIp || '').trim();
      const key = normalizeIpbotKey(raw);
      if (!key || seen.has(key)) return;
      if (resolveUserIpRegion(raw, dbRegion)) return;
      seen.add(key);
      list.push(raw);
    };

    if (isModalVisible) {
      if (editingUser) {
        pushIfUnresolved(editingUser.register_ip, editingUser.register_ip_region);
        pushIfUnresolved(editingUser.last_active_ip, editingUser.last_active_ip_region);
      }
    } else {
      for (const u of currentPageUsers) {
        pushIfUnresolved(u.register_ip, u.register_ip_region);
      }
    }
    return list.join('\n');
  }, [currentPageUsers, editingUser, isAdminPage, isModalVisible, resolveUserIpRegion]);

  useEffect(() => {
    if (!unresolvedIpSignature) return;
    const rawList = unresolvedIpSignature.split('\n').filter(Boolean);
    const missing = rawList.filter((raw) => {
      const k = normalizeIpbotKey(raw);
      return !ipbotKnownRef.current.has(k) && !ipbotInflightRef.current.has(k);
    });
    if (missing.length === 0) return;

    for (const raw of missing) {
      ipbotInflightRef.current.add(normalizeIpbotKey(raw));
    }
    setIpbotBatchLoading(true);

    request
      .post('/users/ipbot/batch', { ips: missing }, { skipErrorHandler: true } as any)
      .then((res: any) => {
        if (!ipbotMountedRef.current) return;
        const map = (res || {}) as Record<string, IpbotHealthInfo>;
        const resolvedRegions: Record<string, string> = {};
        for (const [k, info] of Object.entries(map)) {
          if (!info || info.rate_limited || (info.error && !info.is_private)) {
            continue;
          }
          ipbotKnownRef.current.add(k);
          if (isCacheableIpRegion(info.region_label)) {
            resolvedRegions[k] = info.region_label;
          }
        }
        persistResolvedIpRegions(resolvedRegions);
      })
      .catch((e) => {
        console.error('Failed to batch resolve IP regions:', e);
      })
      .finally(() => {
        for (const raw of missing) {
          ipbotInflightRef.current.delete(normalizeIpbotKey(raw));
        }
        if (ipbotMountedRef.current && ipbotInflightRef.current.size === 0) {
          setIpbotBatchLoading(false);
        }
      });
  }, [unresolvedIpSignature, persistResolvedIpRegions]);

  // 点击后面的 ipbot 小按钮时才在线请求加载完整情报详情
  const fetchSingleIpbot = async (rawIp: string, forceRefresh = false) => {
    const trimmed = rawIp.trim();
    const key = normalizeIpbotKey(trimmed);
    if (!key) return;
    setIpbotModalLoading(true);
    try {
      const info = (await request.get('/users/ipbot/health', {
        params: { ip: trimmed, refresh: forceRefresh },
      })) as unknown as IpbotHealthInfo;
      if (info && ipbotMountedRef.current) {
        if (!info.rate_limited && (!info.error || info.is_private)) {
          ipbotKnownRef.current.add(key);
          persistResolvedIpRegions({ [key]: info.region_label });
        }
        setIpbotMap((prev) => ({ ...prev, [key]: info }));
      }
    } catch (e) {
      console.error('Failed to fetch IPBot detail:', e);
    } finally {
      if (ipbotMountedRef.current) {
        setIpbotModalLoading(false);
      }
    }
  };

  const openIpbotModal = (rawIp: string) => {
    const trimmed = rawIp.trim();
    if (!trimmed) return;
    const existing = ipbotMap[normalizeIpbotKey(trimmed)];
    const needsFetch =
      !existing || existing.rate_limited || Boolean(existing.error && !existing.is_private);
    setIpbotModalIp(trimmed);
    setIpbotModalLoading(needsFetch);
    setIpbotModalOpen(true);
    if (needsFetch) {
      void fetchSingleIpbot(trimmed, false);
    }
  };

  useEffect(() => {
    setCurrentPage(1);
  }, [searchText, contactFilter, filterGroup, userTypeFilter, kycFilter, featureFilter, filterReferrer, listSort, walletTimeFilter]);

  useEffect(() => {
    const maxPage = Math.ceil(displayedUsers.length / pageSize);
    if (maxPage > 0 && currentPage > maxPage) {
      setCurrentPage(maxPage);
    }
  }, [displayedUsers.length, pageSize, currentPage]);

  const applyContactFilter = (kind: ClickFilterKind, value: string) => {
    const trimmed = value.trim();
    if (!trimmed) return;
    setSearchText('');
    setFilterGroup('all');
    const newParams = new URLSearchParams(searchParams);
    if (newParams.has('group') || newParams.has('user_group') || newParams.has('level')) {
      newParams.delete('group');
      newParams.delete('user_group');
      newParams.delete('level');
      setSearchParams(newParams, { replace: true });
    }
    setFilterReferrer('');
    setFeatureFilter('all');
    setUserTypeFilter('all');
    setKycFilter('all');
    setContactFilter({ kind, value: trimmed });
  };

  useEffect(() => {
    if (!contactFilter) {
      setContactBind(null);
      return;
    }
    if (contactFilter.kind === 'ip') {
      setContactBind(null);
      let cancelled = false;
      request
        .get('/settings/full')
        .then((res: any) => {
          if (!cancelled && res) updateStoreSettings(res);
        })
        .catch(() => {});
      return () => {
        cancelled = true;
      };
    }
    let cancelled = false;
    request
      .get('/users/contact-bind', { params: { kind: contactFilter.kind, value: contactFilter.value } })
      .then((res: any) => {
        if (!cancelled && res) setContactBind(res as ContactBindInfo);
      })
      .catch(() => {
        if (!cancelled) setContactBind(null);
      });
    return () => {
      cancelled = true;
    };
  }, [contactFilter]);

  useEffect(() => {
    if (limitModalOpen && contactBind) {
      setLimitDraft(contactBind.limit);
    }
  }, [contactBind, limitModalOpen]);

  const openLimitModal = () => {
    if (!canEdit) return;
    setLimitDraft(contactBind?.limit ?? 5);
    setLimitModalOpen(true);
  };

  const saveContactLimit = async () => {
    if (!contactFilter || contactFilter.kind === 'ip') return;
    const maxAccounts = Number(limitDraft);
    setLimitSaving(true);
    try {
      const res: any = await request.put('/users/contact-bind', {
        kind: contactFilter.kind,
        value: contactFilter.value,
        max_accounts: maxAccounts,
      });
      if (res) setContactBind(res as ContactBindInfo);
      setLimitModalOpen(false);
      message.success(t('users.bind_limit_updated', '已更新绑定上限'));
    } catch (e) {
      console.error(e);
    } finally {
      setLimitSaving(false);
    }
  };

  const resetContactLimit = async () => {
    if (!contactFilter || contactFilter.kind === 'ip') return;
    setLimitSaving(true);
    try {
      const res: any = await request.delete('/users/contact-bind', {
        params: { kind: contactFilter.kind, value: contactFilter.value },
      });
      if (res) {
        setContactBind(res as ContactBindInfo);
        setLimitDraft(res.limit);
      } else {
        setContactBind(null);
      }
      setLimitModalOpen(false);
      message.success(t('users.bind_limit_reset', '已恢复站点默认上限'));
    } catch (e) {
      console.error(e);
    } finally {
      setLimitSaving(false);
    }
  };

  const [blacklistLoading, setBlacklistLoading] = useState(false);

  const handleAddIpToBlacklist = async (ipToAdd: string) => {
    const ip = ipToAdd.trim();
    if (!ip) return;
    setBlacklistLoading(true);
    try {
      const fullSettings = (await request.get('/settings/full')) as any;
      const currentList: string[] = (fullSettings?.site?.ip_blacklist || [])
        .map((item: string) => item.trim())
        .filter(Boolean);
      const whitelist: string[] = (fullSettings?.site?.ip_whitelist || [])
        .map((item: string) => item.trim())
        .filter(Boolean);
      const blackCovering = findCoveringIpRule(ip, currentList);
      if (fullSettings?.site?.ip_blacklist_enabled && blackCovering) {
        updateStoreSettings(fullSettings);
        message.info(
          blackCovering === ip
            ? t('users.ip_already_blacklisted', 'IP {{ip}} 已在黑名单列表中', { ip })
            : t('users.ip_covered_by_blacklist_rule', 'IP {{ip}} 已包含在黑名单规则「{{rule}}」中', { ip, rule: blackCovering })
        );
        return;
      }
      const exactWhite = findExactIpRule(ip, whitelist);
      const whiteCovering = findCoveringIpRule(ip, whitelist);
      const nextBlacklist = blackCovering ? currentList : [...currentList, ip];
      const nextWhitelist = exactWhite
        ? whitelist.filter((item: string) => item !== exactWhite)
        : whitelist;
      const payload = {
        site: {
          ip_blacklist_enabled: true,
          ip_blacklist: nextBlacklist,
          ...(exactWhite ? { ip_whitelist: nextWhitelist } : {}),
        },
      };
      const updated = (await request.post('/settings', payload)) as any;
      updateStoreSettings(updated);
      if (exactWhite) {
        message.success(t('users.ip_moved_white_to_black', '已将 IP {{ip}} 从白名单移出，并加入注册黑名单立即生效拦截', { ip }));
      } else if (whiteCovering) {
        message.success(t('users.ip_added_blacklist_override', '已将 IP {{ip}} 加入注册黑名单并立即生效拦截（单 IP 精确匹配优先于白名单网段 {{rule}}）', { ip, rule: whiteCovering }));
      } else {
        message.success(t('users.ip_added_blacklist', '已将 IP {{ip}} 快捷加入注册黑名单并立即生效拦截', { ip }));
      }
    } catch (error) {
      console.error('Failed to add IP to blacklist:', error);
    } finally {
      setBlacklistLoading(false);
    }
  };

  const handleRemoveIpFromBlacklist = async (ipToRemove: string) => {
    const ip = ipToRemove.trim();
    if (!ip) return;
    setBlacklistLoading(true);
    try {
      const fullSettings = (await request.get('/settings/full')) as any;
      const currentList: string[] = (fullSettings?.site?.ip_blacklist || [])
        .map((item: string) => item.trim())
        .filter(Boolean);
      const nextList = currentList.filter((item: string) => item !== ip);
      const payload = {
        site: {
          ip_blacklist: nextList,
        },
      };
      const updated = (await request.post('/settings', payload)) as any;
      updateStoreSettings(updated);
      message.success(t('users.ip_removed_blacklist', '已将 IP {{ip}} 从注册黑名单中移除', { ip }));
    } catch (error) {
      console.error('Failed to remove IP from blacklist:', error);
    } finally {
      setBlacklistLoading(false);
    }
  };

  const duplicateContactCounts = useMemo(() => {
    const emailCounts = new Map<string, number>();
    const ipCounts = new Map<string, number>();
    const mobileCounts = new Map<string, number>();
    for (const u of users) {
      if (isRealEmail(u.email)) {
        const email = u.email!.trim().toLowerCase();
        if (email) {
          emailCounts.set(email, (emailCounts.get(email) || 0) + 1);
        }
      }
      const ip = (u.register_ip || '').trim().toLowerCase();
      if (ip) {
        ipCounts.set(ip, (ipCounts.get(ip) || 0) + 1);
      }
      const mobile = (u.mobile || '').trim();
      if (mobile) {
        mobileCounts.set(mobile, (mobileCounts.get(mobile) || 0) + 1);
      }
    }
    return { emailCounts, ipCounts, mobileCounts };
  }, [users]);

  const renderContactLink = (kind: ClickFilterKind, value: string, opts?: { compact?: boolean; displayText?: string }) => {
    const normalize = (v: string) => (kind === 'mobile' || kind === 'wechat' ? v.trim() : v.trim().toLowerCase());
    const normalizedVal = normalize(value);
    const active = contactFilter?.kind === kind && normalize(contactFilter.value) === normalizedVal;
    const label =
      kind === 'email'
        ? t('users.email', '邮箱')
        : kind === 'mobile'
          ? t('users.mobile', '手机号')
          : kind === 'wechat'
            ? t('users.wechat', '微信')
            : t('users.register_ip', '注册 IP');
    const dupCount =
      kind === 'email'
        ? (duplicateContactCounts.emailCounts.get(normalizedVal) || 0)
        : kind === 'ip'
          ? (duplicateContactCounts.ipCounts.get(normalizedVal) || 0)
          : kind === 'mobile'
            ? (duplicateContactCounts.mobileCounts.get(normalizedVal) || 0)
            : 0;
    return (
      <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, minWidth: 0, maxWidth: '100%' }}>
        <Button
          type="link"
          size="small"
          style={{
            padding: 0,
            height: 'auto',
            fontSize: opts?.compact ? 12 : 13,
            maxWidth: 220,
            minWidth: 0,
            overflow: 'hidden',
            justifyContent: 'flex-start',
            color: active ? '#1677ff' : undefined,
          }}
          title={t('users.click_filter_contact_tooltip', '点击筛选该{{kind}}下的账号 ({{value}})', { kind: label, value })}
          onClick={(e) => {
            e.stopPropagation();
            applyContactFilter(kind, value);
          }}
        >
          <span style={{ display: 'block', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0 }}>
            {opts?.displayText || value}
          </span>
        </Button>
        {dupCount > 1 && (
          <Tooltip title={t('users.dup_contact_tooltip', '共有 {{count}} 个账号使用相同{{kind}}，点击筛选', { count: dupCount, kind: label })}>
            <Tag
              color="orange"
              style={{
                margin: 0,
                padding: '0 5px',
                fontSize: 11,
                lineHeight: '18px',
                borderRadius: 10,
                cursor: 'pointer',
                flexShrink: 0,
              }}
              onClick={(e) => {
                e.stopPropagation();
                applyContactFilter(kind, value);
              }}
            >
              {dupCount}
            </Tag>
          </Tooltip>
        )}
      </span>
    );
  };

  // 查找推荐人用户对象（支持通过 id、uid 或 username 匹配）
  const findReferrerUser = (refVal?: string | null) => {
    if (!refVal) return null;
    const trimmed = String(refVal).trim();
    if (!trimmed) return null;
    return allUsers.find(u =>
      String(u.id) === trimmed ||
      (u.uid && String(u.uid) === trimmed) ||
      u.username === trimmed
    ) || null;
  };

  // 将表单推荐人值解析规范为对应的统一 id (UUID)，使 Select 的 value 精准匹配
  const resolveReferrerFormValue = (refVal?: string | null): string | undefined => {
    if (!refVal) return undefined;
    const trimmed = String(refVal).trim();
    if (!trimmed) return undefined;
    const matched = findReferrerUser(trimmed);
    return matched ? String(matched.id) : trimmed;
  };

  // 上级推荐人下拉列表候选项：排除自身，统一展示“用户名 (昵称) - UID: xxxx”
  const referrerOptions = useMemo(() => {
    // 过滤掉当前正在编辑的用户自己，不能自己推荐自己
    const filtered = allUsers.filter(u => {
      if (!isAdminPage && u.role === 'admin') return false;
      if (!editingUser) return true;
      if (u.id === editingUser.id) return false;
      if (editingUser.uid && String(u.uid) === String(editingUser.uid)) return false;
      if (editingUser.username && u.username === editingUser.username) return false;
      return true;
    });

    const formatLabel = (u: User) => {
      const nickPart = u.nickname ? ` (${u.nickname})` : '';
      const emailPart = isRealEmail(u.email) ? ` (${u.email})` : '';
      return `${u.username}${nickPart} - UID: ${u.uid || u.id}${emailPart}`;
    };

    const options = filtered.map(u => ({
      value: String(u.id),
      label: formatLabel(u),
      searchKey: `${u.username} ${u.nickname || ''} ${u.uid || ''} ${u.id} ${u.email || ''}`.toLowerCase(),
    }));

    // 若当前正在编辑的用户已有推荐人，且该推荐人未在候选列表中（例如老数据、异常数据等，但非自身），追加兜底项保证回显正常
    if (editingUser?.referred_by) {
      const currentRefId = resolveReferrerFormValue(editingUser.referred_by);
      const isSelf = currentRefId && (
        currentRefId === editingUser.id ||
        (editingUser.uid && currentRefId === String(editingUser.uid)) ||
        (editingUser.username && currentRefId === editingUser.username)
      );
      if (currentRefId && !isSelf && !options.some(opt => opt.value === currentRefId)) {
        const matched = findReferrerUser(currentRefId);
        if (matched) {
          const adminReferrer = !isAdminPage && matched.role === 'admin';
          options.unshift({
            value: String(matched.id),
            label: adminReferrer ? `${formatLabel(matched)}${t('users.referrer_admin_forbidden_paren', '（管理员，不能作为上级）')}` : formatLabel(matched),
            searchKey: `${matched.username} ${matched.nickname || ''} ${matched.uid || ''} ${matched.id} ${matched.email || ''}`.toLowerCase(),
          });
        } else {
          options.unshift({
            value: currentRefId,
            label: t('users.unknown_referrer', '未知推荐人 ({{id}})', { id: currentRefId }),
            searchKey: currentRefId.toLowerCase(),
          });
        }
      }
    }

    return options;
  }, [allUsers, editingUser, isAdminPage]);

  // 编辑/新建普通用户时的「普通用户等级」下拉候选项：包含完整等级信息（ULID、标志 ID、倍率与折扣规则、权益配额及完整备注）
  const userLevelOptions = useMemo(() => {
    const rateLabel = t('user_levels.rate_prefix', '倍率');
    const notEnabledTag = t('user_levels.not_enabled_paren', ' (未启用)');
    const remarkPrefix = t('user_levels.remark_prefix', '备注:');
    const defaultRegTag = t('user_levels.default_register_tag', '默认注册');
    const levelSourceLabel = t('user_levels.disc_src_level', '本等级');
    const levelNameByKey = new Map(userLevels.map((lv) => [lv.group_key, lv.name]));

    const options = userLevels.map((level) => {
      const ulid = String(level.id).padStart(4, '0');
      const discountVal = Number.isFinite(Number(level.discount)) ? Number(level.discount) : 1;
      const rateNumText = formatRate(discountVal);
      const mask = decodeUserLevelDiscountMask(level.discount_type);
      const isSiteFloorOnly = mask === DISC_SITE_FLOOR;
      const hasLevelDisc = (mask & 1) !== 0;
      const off = Number(((1 - discountVal) * 100).toFixed(1));
      const up = Number(((discountVal - 1) * 100).toFixed(1));
      const sources = [
        hasLevelDisc ? levelSourceLabel : '',
        (mask & 2) ? t('user_levels.disc_src_user_model', '用户模型') : '',
        (mask & 4) ? t('user_levels.disc_src_site_model', '模型全站') : '',
        (mask & 8) ? t('user_levels.disc_src_channel', '渠道倍率') : '',
      ].filter(Boolean);
      const isLockedLevelOnly = mask === 1;
      const hasLowerRiskOnSurcharge = hasLevelDisc && up > 0 && (mask & (4 | 8)) !== 0;

      let ruleSummary = '';
      if (isSiteFloorOnly) {
        ruleSummary = t('user_levels.disc_summary_site_floor', '仅按模型站点折扣限价');
      } else if (mask === 0) {
        ruleSummary = t('user_levels.disc_summary_none', '不享受折扣 · 固定 1.00x 原价');
      } else if (isLockedLevelOnly) {
        ruleSummary = t('user_levels.disc_summary_locked', '锁定仅按本等级（忽略全站/用户/渠道折扣）');
      } else if (sources.length === 1) {
        ruleSummary = t('user_levels.disc_summary_single', '仅按「{{source}}」（无配置则 1.00x 原价）', { source: sources[0] });
      } else {
        ruleSummary = t('user_levels.disc_summary_multi', '{{count}}项取最低：{{sources}}', { count: sources.length, sources: sources.join(' / ') });
      }

      const rateTagKind: 'discount' | 'surcharge' | 'original' | undefined = !hasLevelDisc
        ? undefined
        : off > 0
          ? 'discount'
          : up > 0
            ? 'surcharge'
            : 'original';
      const rateTagText = rateTagKind === 'discount'
        ? t('user_levels.badge_discount_off', '优惠 {{pct}}%', { pct: off })
        : rateTagKind === 'surcharge'
          ? t('user_levels.badge_surcharge_up', '加价 {{pct}}%', { pct: up })
          : rateTagKind === 'original'
            ? t('user_levels.badge_original_price', '原价')
            : '';

      const metaTags: Array<{ text: string; tone?: 'default' | 'active' | 'warn' }> = [
        { text: `${t('admin_groups.col_user_count', '用户数')}: ${level.user_count ?? 0}` },
      ];
      if (typeof level.max_token_count === 'number') {
        metaTags.push({
          text: `${t('user_levels.max_token_count_label', '最大密钥创建数量')}: ${level.max_token_count}`,
          tone: level.max_token_count === 0 ? 'warn' : 'default',
        });
      }
      if (level.purchasable === 1) {
        metaTags.push({ text: t('user_levels.col_purchasable', '等级购买'), tone: 'active' });
      }
      if (level.marketing_enabled === 1) {
        const percent = Math.round((level.commission_ratio || 0) * 100);
        const basis = level.commission_basis === 'recharge'
          ? t('user_levels.basis_recharge_short', '充值')
          : t('user_levels.basis_consumption_short', '消费');
        metaTags.push({
          text: `${t('user_levels.col_marketing', '等级营销推广')} ${percent}%·${basis}`,
          tone: 'active',
        });
        if (level.invite_target_group_key) {
          const targetName = levelNameByKey.get(level.invite_target_group_key) || level.invite_target_group_key;
          const targetDurText =
            level.invite_target_duration_mode === 'days' && (level.invite_target_duration_days || 0) > 0
              ? t('redemptions.gen_preset_days_fmt', '{{count}}天', { count: level.invite_target_duration_days })
              : level.invite_target_duration_mode === 'hours' && (level.invite_target_duration_hours || 0) > 0
                ? t('orders.duration_hours', '{{count}}小时', { count: level.invite_target_duration_hours })
                : t('user_levels.duration_permanent_short', '永久');
          metaTags.push({
            text: `${t('user_levels.invite_target_level', '受邀等级:')} ${targetName}·${targetDurText}`,
          });
        }
      }
      if (level.allow_view_log_details === 0) {
        metaTags.push({
          text: `${t('user_levels.toggle_log_details', '详细日志')}: ${t('user_levels.status_off', '已关闭')}`,
          tone: 'warn',
        });
      } else {
        metaTags.push({ text: t('user_levels.toggle_log_details', '详细日志'), tone: 'active' });
      }
      if (level.invoice_enabled === 1) {
        metaTags.push({ text: t('user_levels.col_invoice', '发票&收据'), tone: 'active' });
      }
      if (level.team_enabled === 1) {
        metaTags.push({ text: t('users.team_feature_label', '团队功能'), tone: 'active' });
      }

      const descText = (level.description || '').trim();
      const isDefault = level.is_default === 1;
      const isCurrent = !!editingUser?.user_group && editingUser.user_group === level.group_key;
      const closedRatePart = isSiteFloorOnly
        ? t('user_levels.site_floor_rate_tag', '按站点折扣限价')
        : hasLevelDisc
          ? `${rateLabel} ${rateNumText}x${rateTagKind === 'discount' || rateTagKind === 'surcharge' ? ` (${rateTagText})` : ''}`
          : `${rateLabel} ${rateNumText}x${notEnabledTag}`;

      return {
        value: level.group_key,
        label: `${level.name} (ULID: ${ulid} · ${level.group_key}) · ${closedRatePart}${isDefault ? ` · ${defaultRegTag}` : ''}${descText ? ` · ${remarkPrefix} ${descText}` : ''}`,
        searchText: `${level.name} ${level.group_key} ${level.id} ${ulid} ulid:${ulid} ${rateNumText}x ${rateTagText} ${ruleSummary} ${metaTags.map((m) => m.text).join(' ')} ${descText}`.toLowerCase(),
        name: level.name,
        ulid,
        groupKey: level.group_key,
        isDefault,
        isCurrent,
        isMissing: false,
        hasLevelDisc,
        isSiteFloorOnly,
        rateNumText,
        rateTagKind,
        rateTagText,
        isLockedLevelOnly,
        ruleSummary,
        hasLowerRiskOnSurcharge,
        metaTags,
        descText,
      };
    });

    // 若当前用户所属等级已被删除，补充兜底回选项避免展示裸 key
    if (userLevels.length > 0 && editingUser?.user_group && !userLevels.some((l) => l.group_key === editingUser.user_group)) {
      const missingLabel = t('channels.level_deleted_tip', '该用户等级已删除 ({{name}})', { name: editingUser.user_group });
      options.unshift({
        value: editingUser.user_group,
        label: missingLabel,
        searchText: `${missingLabel} ${editingUser.user_group}`.toLowerCase(),
        name: missingLabel,
        ulid: '',
        groupKey: editingUser.user_group,
        isDefault: false,
        isCurrent: true,
        isMissing: true,
        hasLevelDisc: false,
        isSiteFloorOnly: false,
        rateNumText: '',
        rateTagKind: undefined,
        rateTagText: '',
        isLockedLevelOnly: false,
        ruleSummary: '',
        hasLowerRiskOnSurcharge: false,
        metaTags: [],
        descText: '',
      });
    }

    return options;
  }, [userLevels, editingUser?.user_group, t]);

  const fetchUserDetailLogs = (userKey: string, clearFirst = false) => {
    if (clearFirst) {
      setLevelLogs([]);
      setTypeLogs([]);
      setStatusLogs([]);
    }
    setLevelLogsLoading(true);
    (request.get(`/users/${userKey}/level-logs`) as unknown as Promise<{ data: any[] }>)
      .then(res => setLevelLogs(res.data || []))
      .catch(() => {})
      .finally(() => setLevelLogsLoading(false));

    if (!isAdminPage) {
      setTypeLogsLoading(true);
      (request.get(`/users/${userKey}/type-logs`) as unknown as Promise<{ data: any[] }>)
        .then(res => setTypeLogs(res.data || []))
        .catch(() => {})
        .finally(() => setTypeLogsLoading(false));

      setStatusLogsLoading(true);
      (request.get(`/users/${userKey}/status-logs`) as unknown as Promise<{ data: any[] }>)
        .then(res => setStatusLogs(res.data || []))
        .catch(() => {})
        .finally(() => setStatusLogsLoading(false));
    }
  };

  const initEditUser = (record: User, activeTab = '1') => {
    setEditingUser(record);
    setUserEditActiveTab(activeTab);
    setIsModalVisible(true);
    // 加载等级、用户类型与账号状态变更记录
    fetchUserDetailLogs(record.uid || record.id, true);

    // 规范化推荐人初始值，避免自推荐或 UUID 无法匹配
    const isSelfReferral = record.referred_by && (
      record.referred_by === record.id ||
      (record.uid && String(record.referred_by) === String(record.uid)) ||
      (record.username && record.referred_by === record.username)
    );
    const initialReferredBy = isSelfReferral ? undefined : resolveReferrerFormValue(record.referred_by);

    form.setFieldsValue({
      ...record,
      user_type: record.user_type || 'official',
      email: isRealEmail(record.email) ? record.email : '',
      referred_by: initialReferredBy,
      password: '', // Don't show password
      birth_ym: record.birth_ym ? dayjs(record.birth_ym) : null,
    });
    // 初始化模型折扣数据（兼容旧版纯数字与新版分分辨率/到期时间对象）
    const md = parseUserModelDiscounts(record.model_discounts);
    setDiscountMap(md);
    setDiscountMids(Object.keys(md));
    setKycCount(0);
  };

  const handleBackToList = () => {
    setIsModalVisible(false);
    setEditingUser(null);
    navigate(`/${adminPath}/${basePath}`);
  };

  const handleAdd = () => {
    navigate(`/${adminPath}/${basePath}/new`);
  };

  const handleEdit = (record: User, activeTab = '1') => {
    initEditUser(record, activeTab);
    const slug = TAB_KEY_TO_SLUG[activeTab] || activeTab;
    navigate(`/${adminPath}/${basePath}/${record.uid || record.id}/${slug}`);
  };

  const handleTabChange = (key: string) => {
    setUserEditActiveTab(key);
    const slug = TAB_KEY_TO_SLUG[key] || key;
    const currentActionId = editingUser?.uid || actionId || editingUser?.id || (actionId === 'new' ? 'new' : '');
    if (currentActionId) {
      navigate(`/${adminPath}/${basePath}/${currentActionId}/${slug}`, { replace: true });
    }
  };

  const loadUserData = async (id: string, tabKey: string) => {
    if (loadingUserIdRef.current === id) return;
    loadingUserIdRef.current = id;
    setUserLoading(true);
    try {
      let targetUser: User | null = null;
      try {
        const res: any = await request.get(`/users/${id}`);
        if (res && (res.id || res.data?.id)) {
          const single = (res.data || res) as User;
          targetUser = hydrateUsersIpRegions([single])[0] || single;
        }
      } catch (e) {
        // Fallback to list search
      }

      if (!targetUser) {
        const resp = await (request.get('/users', { params: isAdminPage ? { role: 'admin' } : {} }) as unknown as Promise<{ data: User[] }>);
        if (resp?.data) {
          const hydrated = hydrateUsersIpRegions(resp.data);
          setAllUsers(hydrated);
          const filtered = hydrated.filter(u => u.role === targetRole);
          setUsers(filtered);
          setUsersVersion(v => v + 1);
          targetUser = hydrated.find((u: User) => String(u.id) === String(id) || u.uid === String(id)) || null;
        }
      }

      if (targetUser) {
        initEditUser(targetUser, tabKey);
        if (targetUser.uid && id !== targetUser.uid && id !== 'new') {
          const slug = TAB_KEY_TO_SLUG[tabKey] || tabKey;
          navigate(`/${adminPath}/${basePath}/${targetUser.uid}/${slug}`, { replace: true });
        }
      } else {
        message.error(t('users.user_not_found', '未找到指定用户'));
        handleBackToList();
      }
    } catch (err) {
      console.error('Failed to load user', err);
      message.error(t('users.load_user_failed', '加载用户信息失败'));
      handleBackToList();
    } finally {
      setUserLoading(false);
      loadingUserIdRef.current = null;
    }
  };

  useEffect(() => {
    if (!actionId) {
      setIsModalVisible(false);
      setEditingUser(null);
      return;
    }

    const targetTab = resolvedTabKey || '1';

    if (actionId === 'new') {
      if (!canEdit) {
        message.warning(t('admin_perm.no_edit', '无编辑权限'));
        navigate(`/${adminPath}/${basePath}`, { replace: true });
        return;
      }
      const defaultGroupKey = userLevels.find((l: any) => l.is_default === 1)?.group_key || 'default';
      setIsModalVisible(true);
      setEditingUser(null);
      form.resetFields();
      form.setFieldsValue({ role: targetRole, is_active: 1, balance: 0, gift_balance: 0, user_group: defaultGroupKey });
      setDiscountMap({});
      setDiscountMids([]);
      setKycCount(0);
      setUserEditActiveTab(targetTab);
      return;
    }

    // 编辑模式
    setIsModalVisible(true);
    setUserEditActiveTab(targetTab);

    // 若当前已在编辑该用户，仅是 Tab 切换，勿重置表单内容
    if (editingUser && (String(editingUser.id) === String(actionId) || editingUser.uid === String(actionId))) {
      return;
    }

    // 优先尝试从已加载的用户列表中匹配
    const foundInList = allUsers.find(u => String(u.id) === String(actionId) || u.uid === String(actionId));
    if (foundInList) {
      initEditUser(foundInList, targetTab);
      if (foundInList.uid && actionId !== foundInList.uid && actionId !== 'new') {
        const slug = TAB_KEY_TO_SLUG[targetTab] || targetTab;
        navigate(`/${adminPath}/${basePath}/${foundInList.uid}/${slug}`, { replace: true });
      }
      return;
    }

    // 列表未加载或未找到：从后端获取该用户详情
    loadUserData(actionId, targetTab);
  }, [actionId, resolvedTabKey, allUsers.length, userLevels.length]);

  // 当 allUsers 异步加载完成后，若当前正在编辑用户，同步校准推荐人字段值为其对应 id
  useEffect(() => {
    if (editingUser?.referred_by && allUsers.length > 0) {
      const isSelfReferral =
        editingUser.referred_by === editingUser.id ||
        (editingUser.uid && String(editingUser.referred_by) === String(editingUser.uid)) ||
        (editingUser.username && editingUser.referred_by === editingUser.username);
      if (isSelfReferral) {
        form.setFieldsValue({ referred_by: undefined });
        return;
      }
      const targetVal = resolveReferrerFormValue(editingUser.referred_by);
      const currentVal = form.getFieldValue('referred_by');
      if (targetVal && currentVal !== targetVal) {
        form.setFieldsValue({ referred_by: targetVal });
      }
    }
  }, [allUsers, editingUser]);

  const handleDelete = async (target: User | string) => {
    try {
      if (typeof target !== 'string' && isSuperAdminUser(target)) {
        message.error(t('users.super_admin_cannot_delete', '超级管理员不可删除'));
        return;
      }
      const deleteIdentifier = typeof target === 'string' ? target : (target.uid || target.id);
      await request.delete(`/users/${deleteIdentifier}`);
      message.success(t('common.success'));
      fetchUsers();
    } catch (e) {
      console.error(e);
    }
  };

  const runProgressiveBatch = async (opts: {
    label: string;
    targetUsers: User[];
    chunkSize: number;
    delayMs: number;
    failureHint?: string;
    executeChunk: (chunkIds: string[]) => Promise<{ succeeded_ids?: string[]; failed_count?: number }>;
    applySuccessChunk: (succeededSet: Set<string>) => void;
  }) => {
    const { label, targetUsers, chunkSize, delayMs, executeChunk, applySuccessChunk } = opts;
    if (targetUsers.length === 0 || batchLoading) return;

    batchCancelRef.current = false;
    setBatchLoading(true);
    let processed = 0;
    let succeeded = 0;
    let failed = 0;
    setBatchProgress({
      label,
      total: targetUsers.length,
      processed: 0,
      succeeded: 0,
      failed: 0,
    });

    try {
      for (let i = 0; i < targetUsers.length; i += chunkSize) {
        if (batchCancelRef.current) break;
        const chunk = targetUsers.slice(i, i + chunkSize);
        const chunkIds = chunk.map(u => String(u.id));

        try {
          const res: any = await executeChunk(chunkIds);
          const succeededIds: string[] = Array.isArray(res?.succeeded_ids)
            ? res.succeeded_ids.map(String)
            : chunkIds;
          const chunkFailed = typeof res?.failed_count === 'number'
            ? res.failed_count
            : Math.max(0, chunkIds.length - succeededIds.length);

          if (succeededIds.length > 0) {
            const succeededSet = new Set(succeededIds);
            applySuccessChunk(succeededSet);
            setSelectedRowKeys(prev => prev.filter(k => !succeededSet.has(String(k))));
          }
          succeeded += succeededIds.length;
          failed += chunkFailed;
        } catch (err) {
          console.error(`${label}分批执行异常:`, err);
          failed += chunkIds.length;
        }

        processed += chunkIds.length;
        setBatchProgress({
          label,
          total: targetUsers.length,
          processed,
          succeeded,
          failed,
        });

        if (i + chunkSize < targetUsers.length && !batchCancelRef.current) {
          await new Promise(resolve => setTimeout(resolve, delayMs));
        }
      }

      const failureHint = failed > 0 && opts.failureHint ? ` ${opts.failureHint}` : '';
      if (batchCancelRef.current) {
        message.info(
          (failed > 0
            ? t('users.batch_stopped_with_failed', '批量{{action}}已停止：已成功 {{succeeded}} 个，失败 {{failed}} 个，剩余 {{remaining}} 个未处理', {
                action: label,
                succeeded,
                failed,
                remaining: targetUsers.length - processed,
              })
            : t('users.batch_stopped', '批量{{action}}已停止：已成功 {{succeeded}} 个，剩余 {{remaining}} 个未处理', {
                action: label,
                succeeded,
                remaining: targetUsers.length - processed,
              })) + failureHint
        );
      } else if (failed === 0) {
        message.success(t('users.batch_succeeded', '已成功{{action}} {{count}} 个用户', { action: label, count: succeeded }));
      } else if (succeeded > 0) {
        message.warning(t('users.batch_partial', '批量{{action}}完成：成功 {{succeeded}} 个，失败 {{failed}} 个（失败项已保留勾选）', { action: label, succeeded, failed }) + failureHint);
      } else {
        message.error(t('users.batch_failed', '批量{{action}}失败（共 {{count}} 个）', { action: label, count: failed }) + failureHint);
      }
    } finally {
      setBatchLoading(false);
      setBatchProgress(null);
      batchCancelRef.current = false;
    }
  };

  const handleBatchChangeActive = async (active: number) => {
    if (selectedRowKeys.length === 0 || batchLoading) return;
    const selectedKeySet = new Set(selectedRowKeys.map(String));
    const targetUsers = users.filter(u => selectedKeySet.has(String(u.id)));
    if (targetUsers.length === 0) return;

    await runProgressiveBatch({
      label: active === 1 ? t('users.action_enable', '启用') : t('users.action_disable', '禁用'),
      targetUsers,
      chunkSize: 10,
      delayMs: 80,
      executeChunk: (chunkIds) =>
        request.post(
          '/users/batch-status',
          { user_ids: chunkIds, is_active: active },
          { skipErrorHandler: true } as any
        ) as any,
      applySuccessChunk: (succeededSet) => {
        setUsers(prev => prev.map(u => succeededSet.has(String(u.id)) ? { ...u, is_active: (active === 1) as any } : u));
        setAllUsers(prev => prev.map(u => succeededSet.has(String(u.id)) ? { ...u, is_active: (active === 1) as any } : u));
      },
    });
  };

  const handleBatchChangePay = async (payEnabled: number) => {
    if (selectedRowKeys.length === 0 || batchLoading) return;
    const selectedKeySet = new Set(selectedRowKeys.map(String));
    const targetUsers = users.filter(u => selectedKeySet.has(String(u.id)));
    if (targetUsers.length === 0) return;

    await runProgressiveBatch({
      label: payEnabled === 1 ? t('users.action_enable_pay', '开启在线支付') : t('users.action_disable_pay', '关闭在线支付'),
      targetUsers,
      chunkSize: 10,
      delayMs: 80,
      executeChunk: (chunkIds) =>
        request.post(
          '/users/batch-status',
          { user_ids: chunkIds, pay_enabled: payEnabled },
          { skipErrorHandler: true } as any
        ) as any,
      applySuccessChunk: (succeededSet) => {
        setUsers(prev => prev.map(u => succeededSet.has(String(u.id)) ? { ...u, pay_enabled: payEnabled } : u));
        setAllUsers(prev => prev.map(u => succeededSet.has(String(u.id)) ? { ...u, pay_enabled: payEnabled } : u));
      },
    });
  };

  const handleBatchDelete = async () => {
    if (selectedRowKeys.length === 0 || batchLoading) return;
    const selectedKeySet = new Set(selectedRowKeys.map(String));
    const candidates = users.filter(u => selectedKeySet.has(String(u.id)));
    const targetUsers = candidates.filter(u => !isSuperAdminUser(u));
    if (targetUsers.length === 0) {
      message.warning(t('users.batch_only_super_admin', '选中的用户均为超级管理员，无法删除'));
      return;
    }
    if (candidates.length > targetUsers.length) {
      message.info(t('users.batch_skipped_super_admins', '已自动跳过 {{count}} 个超级管理员账号', { count: candidates.length - targetUsers.length }));
    }

    await runProgressiveBatch({
      label: t('common.delete', '删除'),
      failureHint: '失败原因可能包括账户保护、权限或其他错误，请核对后处理。',
      targetUsers,
      chunkSize: 3,
      delayMs: 100,
      executeChunk: (chunkIds) =>
        request.post(
          '/users/batch-delete',
          { user_ids: chunkIds },
          { skipErrorHandler: true } as any
        ) as any,
      applySuccessChunk: (succeededSet) => {
        setUsers(prev => prev.filter(u => !succeededSet.has(String(u.id))));
        setAllUsers(prev => prev.filter(u => !succeededSet.has(String(u.id))));
      },
    });
  };

  const handleSave = async (values: { [key: string]: unknown }) => {
    if (!canEdit || saveLoading) return;
    const intent = editingUser ? saveIntentRef.current : 'exit';
    saveIntentRef.current = 'stay';
    setSaveMode(intent);
    try {
      if (editingUser) {
        const payload = { ...values };
        if (payload.nickname !== undefined) {
          payload.nickname = typeof payload.nickname === 'string' ? payload.nickname.trim() : '';
        }
        payload.birth_ym = birthYmPayload(payload.birth_ym);
        if (!payload.password || (payload.password as string).trim() === '') {
          delete payload.password;
        }
        if (payload.referred_by === undefined || payload.referred_by === null) {
          payload.referred_by = "";
        } else if (payload.referred_by) {
          const refVal = String(payload.referred_by).trim();
          if (
            refVal === String(editingUser.id) ||
            (editingUser.uid && refVal === String(editingUser.uid)) ||
            (editingUser.username && refVal === String(editingUser.username))
          ) {
            message.error(t('users.err_self_referrer', '不能将自己设置为上级推荐人'));
            return;
          }
          if (!isAdminPage && findReferrerUser(refVal)?.role === 'admin') {
            message.error(t('users.err_admin_referrer', '上级推荐人不能是管理员'));
            return;
          }
        }
        // 编辑模式下不发送 balance/gift_balance，避免并发覆盖充值操作
        delete payload.balance;
        delete payload.gift_balance;
        delete payload.gift_used_quota;
        delete payload.used_quota;
        // 角色创建后不可改（admin / user）
        delete payload.role;
        // 实名字段由「保存实名信息」单独提交，勿混入用户更新
        [
          'kyc_type', 'status', 'real_name', 'id_doc_type', 'id_doc_front_url', 'id_doc_back_url',
          'company_name', 'business_license_url', 'tax_registration_url', 'legal_notarization_url',
          'validity_type', 'expire_at', 'reject_reason', 'admin_remark',
        ].forEach((k) => { delete payload[k]; });
        // 保存模型折扣：支持单折扣、Seedance 2 按分辨率折扣与到期时间（新增或修改项的到期时间不得早于站点当前时间）
        const findModelByMid = (mid: string) =>
          availableModels.find((m: any) => m.mid === mid) || unlistedByKey.get(String(mid));
        const packedDiscounts = packUserModelDiscounts(
          discountMids,
          discountMap,
          siteOperationTz,
          parseUserModelDiscounts(editingUser.model_discounts),
          (mid) => {
            const m = findModelByMid(mid);
            return m?.name || m?.model_id || mid;
          },
        );
        if (packedDiscounts.error) {
          message.error(packedDiscounts.error);
          return;
        }
        payload.model_discounts = packedDiscounts.json;
        if (!isAdminPage) {
          const mode = values.team_enabled_mode;
          payload.team_enabled_override = mode === 'on' ? 1 : mode === 'off' ? 0 : null;
          delete payload.team_enabled_mode;
          payload.team_max_owned_override = values.team_max_owned_override ?? null;
          payload.team_max_joined_override = values.team_max_joined_override ?? null;
          payload.team_max_members_override = values.team_max_members_override ?? null;
        } else {
          delete payload.user_type;
        }
        await runWithTotpRetry(async (_totpCode, cred) => {
          const updatedUser = await (request.put(
            `/users/${editingUser.uid || editingUser.id}`,
            payload,
            {
              headers: buildSensitiveGuardHeaders(cred),
              skipErrorHandler: true,
            } as Record<string, unknown>,
          ) as unknown as Promise<User>);
          const mergedUser: User = {
            ...editingUser,
            ...(updatedUser && typeof updatedUser === 'object' && 'id' in updatedUser ? updatedUser : {}),
            ...(!isAdminPage ? {
              team_max_owned_override: payload.team_max_owned_override as number | null | undefined,
              team_max_joined_override: payload.team_max_joined_override as number | null | undefined,
              team_max_members_override: payload.team_max_members_override as number | null | undefined,
            } : {}),
          };
          message.success(t('users.save_success', '数据保存成功'));
          if (intent === 'exit') {
            handleBackToList();
            fetchUsers();
          } else {
            setEditingUser(mergedUser);
            form.setFieldsValue({
              password: '',
              email: isRealEmail(mergedUser.email) ? mergedUser.email : '',
              mobile: mergedUser.mobile || '',
              wechat_id: mergedUser.wechat_id || '',
              user_type: mergedUser.user_type || 'official',
            });
            fetchUserDetailLogs(mergedUser.uid || mergedUser.id);
            fetchUsers();
          }
        });
      } else {
        const payload: any = { ...values, role: targetRole };
        if (payload.nickname !== undefined) {
          payload.nickname = typeof payload.nickname === 'string' ? payload.nickname.trim() : '';
        }
        payload.birth_ym = birthYmPayload(payload.birth_ym);
        if (payload.referred_by && payload.username && String(payload.referred_by).trim() === String(payload.username).trim()) {
          message.error(t('users.err_self_referrer', '不能将自己设置为上级推荐人'));
          return;
        }
        if (!isAdminPage && payload.referred_by && findReferrerUser(String(payload.referred_by))?.role === 'admin') {
          message.error(t('users.err_admin_referrer', '上级推荐人不能是管理员'));
          return;
        }
        // 创建时去掉值为0的余额字段，避免后端不必要的记录
        if (payload.balance === 0 || payload.balance === null) delete payload.balance;
        if (payload.gift_balance === 0 || payload.gift_balance === null) delete payload.gift_balance;
        if (targetRole === 'admin' && !payload.admin_group_id) {
          message.error(t('users.select_admin_group_required', '请选择管理员等级'));
          return;
        }
        await request.post('/users', payload);
        handleBackToList();
        fetchUsers();
      }
    } catch (e) {
      console.error(e);
    } finally {
      setSaveMode(null);
    }
  };

  const handleRechargeClick = (record: User) => {
    if (!canEdit) return;
    setRechargingUser(record);
    rechargeForm.setFieldsValue({
      walletType: 'system',
      actionType: 'increase',
      amount: '',
      remark: '',
    });
    setIsRechargeModalVisible(true);
  };


  const handleRechargeSave = async (values: any, applyCommission: boolean): Promise<boolean> => {
    if (!rechargingUser || rechargeLoading) return false;
    setRechargeLoading(true);
    try {
      let finalAmount = Number(values.amount);
      if (values.actionType === 'decrease') {
        finalAmount = -finalAmount;
      }
      const payload = {
        amount: finalAmount,
        remark: values.remark,
        wallet_type: values.walletType || 'system',
        apply_commission: applyCommission,
      };
      return await runWithTotpRetry(async (_totpCode, cred) => {
        const resp = await (request.post(
          `/users/${rechargingUser.uid || rechargingUser.id}/recharge`,
          payload,
          {
            headers: buildSensitiveGuardHeaders(cred),
            skipErrorHandler: true,
          } as Record<string, unknown>,
        ) as any);
        const applied = Number(resp?.commission_applied || 0);
        const fromWallet = Number(resp?.commission_from_wallet || 0);
        const fromSystem = Number(resp?.commission_from_system || 0);
        if (applied > 0) {
          message.success(t('users.recharge_commission_awarded', '余额已调整，已向上级佣金钱包发放 {{amount}}', { amount: `${currencySymbol}${applied.toFixed(6)}` }));
        } else if (applied < 0 || fromWallet > 0 || fromSystem > 0) {
          const parts: string[] = [];
          if (fromWallet > 0) parts.push(`${t('users.sort_commission', '佣金钱包')} ${currencySymbol}${fromWallet.toFixed(6)}`);
          if (fromSystem > 0) parts.push(`${t('users.system_wallet_short', '系统钱包')} ${currencySymbol}${fromSystem.toFixed(6)}`);
          if (parts.length === 0) parts.push(`${currencySymbol}${Math.abs(applied).toFixed(6)}`);
          message.success(t('users.recharge_commission_clawback', '余额已调整，已从上级扣回：{{parts}}', { parts: parts.join('，') }));
        } else {
          message.success(t('users.recharge_success'));
        }
        setIsRechargeModalVisible(false);
        // 本次可能同时改了该用户和上级的系统钱包流水
        walletCacheRef.current = {};
        if (walletDetailUser && walletDetailUser.id === rechargingUser.id) {
          const refreshedUser: User = resp?.id ? { ...walletDetailUser, ...resp } : walletDetailUser;
          openWalletDetail(refreshedUser, walletDetailTab === 'commission' ? 'commission' : undefined);
        }
        fetchUsers();
      });
    } finally {
      setRechargeLoading(false);
    }
  };

interface ConfirmModalContentProps {
  rechargingUser: User;
  values: any;
  walletLabel: string;
  isDecrease: boolean;
  currentBalance: number;
  afterBalance: number;
  currencySymbol: string;
  isLight: boolean;
  preview: any;
  onClose: () => void;
  onConfirm: (applyCommission: boolean) => Promise<any>;
}

const ConfirmModalContent: React.FC<ConfirmModalContentProps> = ({
  rechargingUser,
  values,
  walletLabel,
  isDecrease,
  currentBalance,
  afterBalance,
  currencySymbol,
  isLight,
  preview,
  onClose,
  onConfirm,
}) => {
  const { t } = useTranslation();
  const [choice, setChoice] = useState<boolean | undefined>(undefined);
  const [submitting, setSubmitting] = useState(false);

  const isAward = preview?.direction === 'award';
  const ratioPercent = Math.round((preview?.ratio || 0) * 100);
  const formattedActual = Number((preview?.actual || 0).toFixed(6));
  const formattedSuggested = Number((preview?.suggested || 0).toFixed(6));
  const isConfirmDisabled = !!(preview?.eligible && choice === undefined);

  const bgCard = isLight ? '#f4f4f5' : '#18181b';
  const borderCard = isLight ? '#e4e4e7' : '#27272a';
  const textPrimary = isLight ? '#09090b' : '#fafafa';
  const textSecondary = isLight ? '#71717a' : '#a1a1aa';
  const textMuted = isLight ? '#a1a1aa' : '#71717a';

  const handleSubmit = async () => {
    if (isConfirmDisabled || submitting) return;
    setSubmitting(true);
    try {
      await onConfirm(!!choice);
      // 成功或已拉起 2FA 弹窗均关闭二次确认框，避免遮挡 2FA 弹窗（外层充值弹窗仍保留至重试完成）
      onClose();
    } catch (e) {
      console.error(e);
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div style={{ marginTop: 12 }}>
      {/* 目标用户 */}
      <div
        style={{
          padding: '8px 12px',
          borderRadius: 6,
          background: bgCard,
          border: `1px solid ${borderCard}`,
          display: 'flex',
          flexDirection: 'column',
          gap: 6,
          marginBottom: 10,
        }}
      >
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 13 }}>
          <span style={{ color: textSecondary }}>{t('users.target_user', '目标用户')}</span>
          <span style={{ fontWeight: 600, color: textPrimary }}>
            {rechargingUser.username}
            <span style={{ color: textMuted, fontSize: 12, fontWeight: 400, marginLeft: 6 }}>
              (UID: {rechargingUser.uid || rechargingUser.id})
            </span>
          </span>
        </div>
        {values.remark && (
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 13, borderTop: `1px solid ${borderCard}`, paddingTop: 6 }}>
            <span style={{ color: textSecondary }}>{t('users.adjust_remark', '调整备注')}</span>
            <span style={{ color: textPrimary, fontSize: 12, maxWidth: 240, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {values.remark}
            </span>
          </div>
        )}
      </div>

      {/* 金额变动概览 */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '12px 14px',
          borderRadius: 6,
          background: bgCard,
          border: `1px solid ${borderCard}`,
          marginBottom: preview?.eligible ? 10 : 0,
        }}
      >
        <div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 4 }}>
            <span
              style={{
                fontSize: 11,
                lineHeight: '16px',
                padding: '1px 6px',
                borderRadius: 4,
                fontWeight: 600,
                background: isLight ? '#e4e4e7' : '#27272a',
                color: textPrimary,
              }}
            >
              {isDecrease ? t('users.adjust_decrease_short', '减少') : t('users.adjust_increase_short', '增加')}
            </span>
            <span style={{ fontSize: 12, color: textSecondary }}>
              {walletLabel}
            </span>
          </div>
          <div
            style={{
              fontSize: 22,
              fontWeight: 700,
              color: textPrimary,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
              letterSpacing: '-0.02em',
              lineHeight: 1.2,
            }}
          >
            {isDecrease ? '-' : '+'}{currencySymbol}{values.amount}
          </div>
        </div>
        <div style={{ textAlign: 'right' }}>
          <div style={{ fontSize: 12, color: textSecondary, marginBottom: 4 }}>{t('users.balance_after_adjust', '调整后余额')}</div>
          <div
            style={{
              fontSize: 16,
              fontWeight: 700,
              color: textPrimary,
              fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
              lineHeight: 1.2,
            }}
          >
            {currencySymbol}{Number(afterBalance.toFixed(6))}
          </div>
          <div style={{ fontSize: 11, color: textMuted, marginTop: 2 }}>
            {t('users.current_balance_prefix', '当前:')} {currencySymbol}{Number(currentBalance.toFixed(6))}
          </div>
        </div>
      </div>

      {/* 上级返佣联动（必选项） */}
      {preview?.eligible && (
        <div
          style={{
            padding: '10px 12px',
            borderRadius: 6,
            background: bgCard,
            border: `1px solid ${borderCard}`,
            display: 'flex',
            flexDirection: 'column',
            gap: 8,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
            <span style={{ fontSize: 12, fontWeight: 600, color: textPrimary }}>
              {t('users.referrer_commission_linkage', '上级返佣联动')}
            </span>
            <span
              style={{
                fontSize: 11,
                lineHeight: '16px',
                padding: '1px 6px',
                borderRadius: 4,
                fontWeight: 500,
                background: choice === undefined ? (isLight ? '#e4e4e7' : '#27272a') : (isLight ? '#09090b' : '#fafafa'),
                color: choice === undefined ? textSecondary : (isLight ? '#fafafa' : '#09090b'),
              }}
            >
              {choice === undefined ? t('users.required_option', '必选选项') : t('users.selected_option', '已选择')}
            </span>
          </div>

          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
            {/* 选项 1：发放 / 扣回 */}
            <div
              onClick={() => setChoice(true)}
              style={{
                padding: '8px 10px',
                borderRadius: 6,
                background: choice === true ? (isLight ? '#ffffff' : '#27272a') : (isLight ? '#ffffff' : '#18181b'),
                border: `1px solid ${choice === true ? (isLight ? '#09090b' : '#a1a1aa') : borderCard}`,
                cursor: 'pointer',
                transition: 'all 0.15s',
                display: 'flex',
                alignItems: 'flex-start',
                gap: 10,
              }}
            >
              <div
                style={{
                  width: 14,
                  height: 14,
                  borderRadius: '50%',
                  border: `1.5px solid ${choice === true ? textPrimary : textMuted}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  flexShrink: 0,
                  marginTop: 3,
                }}
              >
                {choice === true && (
                  <div
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: '50%',
                      background: textPrimary,
                    }}
                  />
                )}
              </div>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 4 }}>
                  <span style={{ fontSize: 13, fontWeight: 600, color: textPrimary }}>
                    {isAward ? t('users.grant_commission', '发放返佣') : t('users.clawback_commission', '同步扣回')}
                  </span>
                  <span style={{ fontSize: 13, fontWeight: 700, color: textPrimary, fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace' }}>
                    {isAward ? `+${currencySymbol}${formattedActual}` : `-${currencySymbol}${formattedSuggested}`}
                  </span>
                </div>
                <div style={{ fontSize: 12, color: textSecondary, marginTop: 2 }}>
                  {isAward
                    ? t('users.grant_commission_desc', '按 {{ratio}}% 向上级 {{username}} 佣金钱包发放', { ratio: ratioPercent, username: preview.inviter_username })
                    : t('users.clawback_commission_desc', '按已入账佣金从上级 {{username}} 扣回', { username: preview.inviter_username })}
                </div>
                {!isAward && choice === true && (
                  <div style={{ marginTop: 6, fontSize: 11, color: textSecondary, lineHeight: 1.5, borderTop: `1px dashed ${borderCard}`, paddingTop: 4 }}>
                    <div>
                      {t('users.deduct_commission_first', '优先扣佣金钱包 {{amount}}', { amount: `${currencySymbol}${Number((preview.from_commission || 0).toFixed(6))}` })}
                      {preview.inviter_commission_balance !== undefined && t('users.current_amount_paren', '（当前 {{amount}}）', { amount: `${currencySymbol}${Number((preview.inviter_commission_balance || 0).toFixed(6))}` })}
                    </div>
                    {(preview.from_system || 0) > 0 && (
                      <div style={{ marginTop: 2 }}>
                        {t('users.deduct_system_supplement', '系统钱包补扣 {{amount}}', { amount: `${currencySymbol}${Number((preview.from_system || 0).toFixed(6))}` })}
                        {preview.inviter_system_balance !== undefined && t('users.current_amount_paren', '（当前 {{amount}}）', { amount: `${currencySymbol}${Number((preview.inviter_system_balance || 0).toFixed(6))}` })}
                      </div>
                    )}
                    {(preview.from_system || 0) > 0 && ((preview.inviter_system_balance || 0) - (preview.from_system || 0)) < -0.0000005 && (
                      <div style={{ marginTop: 2, fontWeight: 500, color: textPrimary }}>
                        {t('users.inviter_system_negative_warning', '上级系统钱包扣后为负数')}
                      </div>
                    )}
                  </div>
                )}
              </div>
            </div>

            {/* 选项 2：不发放 / 不扣回 */}
            <div
              onClick={() => setChoice(false)}
              style={{
                padding: '8px 10px',
                borderRadius: 6,
                background: choice === false ? (isLight ? '#ffffff' : '#27272a') : (isLight ? '#ffffff' : '#18181b'),
                border: `1px solid ${choice === false ? (isLight ? '#09090b' : '#a1a1aa') : borderCard}`,
                cursor: 'pointer',
                transition: 'all 0.15s',
                display: 'flex',
                alignItems: 'center',
                gap: 10,
              }}
            >
              <div
                style={{
                  width: 14,
                  height: 14,
                  borderRadius: '50%',
                  border: `1.5px solid ${choice === false ? textPrimary : textMuted}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  flexShrink: 0,
                }}
              >
                {choice === false && (
                  <div
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: '50%',
                      background: textPrimary,
                    }}
                  />
                )}
              </div>
              <div style={{ fontSize: 13, fontWeight: 600, color: textPrimary }}>
                {isAward ? t('users.skip_grant_commission', '不发放返佣') : t('users.skip_clawback_commission', '不扣回佣金')}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* 底部按钮栏 (shadcn 样式) */}
      <div style={{ display: 'flex', gap: 8, marginTop: 16 }}>
        <Button
          style={{
            flex: 1,
            height: 34,
            borderRadius: 6,
            borderColor: borderCard,
            color: textPrimary,
            background: 'transparent',
            fontWeight: 500,
          }}
          onClick={onClose}
          disabled={submitting}
        >
          {t('common.cancel', '取消')}
        </Button>
        <Button
          type="primary"
          style={{
            flex: 1,
            height: 34,
            borderRadius: 6,
            background: isConfirmDisabled ? undefined : (isLight ? '#09090b' : '#fafafa'),
            borderColor: isConfirmDisabled ? undefined : (isLight ? '#09090b' : '#fafafa'),
            color: isConfirmDisabled ? undefined : (isLight ? '#fafafa' : '#09090b'),
            fontWeight: 500,
            opacity: isConfirmDisabled ? 0.45 : 1,
          }}
          disabled={isConfirmDisabled}
          loading={submitting}
          onClick={handleSubmit}
        >
          {t('users.confirm_adjust_btn', '确认调整')}
        </Button>
      </div>
    </div>
  );
};

  const confirmRechargeSave = async (values: any) => {
    if (!rechargingUser) return;
    const walletLabel = values.walletType === 'gift'
      ? t('users.gift_wallet_short', '赠送钱包')
      : values.walletType === 'credit'
        ? t('users.sort_credit_limit', '信控额度')
        : t('users.system_wallet_short', '系统钱包');
        
    const currentBalance = values.walletType === 'gift'
      ? (rechargingUser.gift_balance || 0)
      : values.walletType === 'credit'
        ? (rechargingUser.credit_limit || 0)
        : (rechargingUser.balance || 0);

    const isDecrease = values.actionType === 'decrease';
    const adjustmentAmount = Number(values.amount);
    const afterBalance = isDecrease ? currentBalance - adjustmentAmount : currentBalance + adjustmentAmount;
    
    let preview: {
      eligible?: boolean;
      direction?: string;
      inviter_username?: string;
      ratio?: number;
      basis?: string;
      suggested?: number;
      actual?: number;
      inviter_commission_balance?: number;
      inviter_system_balance?: number;
      from_commission?: number;
      from_system?: number;
      default_apply?: boolean;
    } | null = null;
    if ((values.walletType || 'system') === 'system' && adjustmentAmount > 0) {
      try {
        preview = await (request.get(`/users/${rechargingUser.uid || rechargingUser.id}/commission-preview`, {
          params: { amount: isDecrease ? -adjustmentAmount : adjustmentAmount },
        }) as any);
      } catch (e) {
        console.error(e);
      }
    }
    let modalRef: any = null;
    modalRef = modal.confirm({
      title: (
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 15, fontWeight: 600, color: _isLight ? '#09090b' : '#fafafa' }}>
          <WalletOutlined style={{ color: _isLight ? '#71717a' : '#a1a1aa' }} />
          <span>{t('users.confirm_balance_adjust_title', '确认余额调整')}</span>
        </div>
      ),
      icon: null,
      centered: true,
      width: 440,
      zIndex: 1020,
      content: (
        <ConfirmModalContent
          rechargingUser={rechargingUser}
          values={values}
          walletLabel={walletLabel}
          isDecrease={isDecrease}
          currentBalance={currentBalance}
          afterBalance={afterBalance}
          currencySymbol={currencySymbol}
          isLight={_isLight}
          preview={preview}
          onClose={() => modalRef?.destroy?.()}
          onConfirm={(choiceVal) => handleRechargeSave(values, choiceVal)}
        />
      ),
      footer: null,
    });
  };

  // ── 钱包明细：获取用户充值记录（30秒 TTL 缓存）并刷新最新余额/累计消费快照 ──
  const openWalletDetail = async (record: User, tab?: 'commission') => {
    const reqId = ++walletDetailReqRef.current;
    setWalletDetailTab(tab === 'commission' ? 'commission' : 'system');
    setWalletDetailUser(record);
    const userKey = record.uid || record.id;

    // 独立异步拉取最新用户快照（不阻塞充值记录展示），消除列表旧缓存与弹窗实时统计倒挂
    (request.get(`/users/${record.id}`, { skipErrorHandler: true } as any) as Promise<User>)
      .then((latest) => {
        if (walletDetailReqRef.current !== reqId || !latest?.id) return;
        const merge = (u: User) => (u.id === latest.id ? { ...u, ...latest } : u);
        setWalletDetailUser((prev) => (prev ? merge(prev) : prev));
        setUsers((prev) => prev.map(merge));
        setAllUsers((prev) => prev.map(merge));
      })
      .catch(() => {});

    // 检查缓存是否有效（30秒内）
    const cached = walletCacheRef.current[userKey];
    if (cached && Date.now() - cached.time < WALLET_CACHE_TTL) {
      setWalletRecharges(cached.data);
      return;
    }
    setWalletDetailLoading(true);
    try {
      const res = await (request.get('/finance/recharges', { params: { user_id: userKey, per_page: 500 } }) as any);
      if (walletDetailReqRef.current !== reqId) return;
      const data = res.data || [];
      setWalletRecharges(data);
      walletCacheRef.current[userKey] = { data, time: Date.now() };
    } catch (e) {
      console.error('获取充值记录失败', e);
      if (walletDetailReqRef.current === reqId) setWalletRecharges([]);
    } finally {
      if (walletDetailReqRef.current === reqId) setWalletDetailLoading(false);
    }
  };

  const handleAvatarUpload = async (file: File) => {
    const target = editingUser;
    if (!target) return Upload.LIST_IGNORE;
    if (!file.type.startsWith('image/')) {
      message.error(t('users.avatar_only_images', '头像只支持图片格式'));
      return Upload.LIST_IGNORE;
    }
    if (file.size > 50 * 1024 * 1024) {
      message.error(t('users.avatar_max_size', '图片不能超过 50MB'));
      return Upload.LIST_IGNORE;
    }
    setAvatarCropFile(file);
    return Upload.LIST_IGNORE;
  };

  const handleAvatarCropped = async (blob: Blob) => {
    const target = editingUser;
    if (!target) return;
    setAvatarUploading(true);
    try {
      const formData = new FormData();
      formData.append('file', blob, 'avatar.jpg');
      const res = await (request.post(`/users/${target.uid || target.id}/avatar`, formData, {
        headers: { 'Content-Type': 'multipart/form-data' },
      }) as unknown as Promise<{ avatar: string }>);
      setEditingUser(prev => (prev && prev.id === target.id ? { ...prev, avatar: res.avatar } : prev));
      setAllUsers(prev => prev.map(u => (u.id === target.id ? { ...u, avatar: res.avatar } : u)));
      setAvatarCropFile(null);
      message.success(t('users.avatar_updated', '头像已更新'));
    } catch (err: any) {
      message.error(err?.response?.data?.error?.message || err?.message || t('users.avatar_upload_failed', '头像上传失败'));
    } finally {
      setAvatarUploading(false);
    }
  };

  const handleImpersonate = async (record: User) => {
    try {
      const resp = await (request.post(`/users/${record.uid || record.id}/impersonate`) as unknown as Promise<{ token: string; user: User }>);
      const { token, user } = resp;
      
      // 管理端与用户端同属一个 Vite SPA；本地 5173=商业版、5174=开源版，直接用当前 origin
      const baseUrl = window.location.origin;
      
      message.success(t('users.impersonating_toast', '正在打开用户端: {{username}}', { username: user.username }));
      
      // 用 localStorage 一次性交接，避免 JWT 出现在 URL；卡池模式代入默认直达令牌管理页
      const handoffKey = `imp_handoff_${generateUUID()}`;
      localStorage.setItem(handoffKey, token);
      const redirectParam = isCardPoolMode(useSettingsStore.getState().settings)
        ? '&redirect=%2Fapikeys'
        : '';
      window.open(
        `${baseUrl}/login?impersonate=1&handoff=${encodeURIComponent(handoffKey)}${redirectParam}`,
        '_blank',
        'noopener,noreferrer',
      );
    } catch (e) {
      console.error(e);
    }
  };

  const handleResetUserTotp = async (record: User) => {
    try {
      await request.post(`/users/${record.uid || record.id}/reset-totp`);
      message.success(
        t('users.reset_totp_success', {
          username: record.username,
          uid: record.uid || record.id,
          defaultValue: `已解绑用户 ${record.username} (UID: ${record.uid || record.id}) 的两步验证`,
        })
      );
      setAllUsers((prev) => prev.map((u) => (u.id === record.id ? { ...u, totp_enabled: 0 } : u)));
      setUsers((prev) => prev.map((u) => (u.id === record.id ? { ...u, totp_enabled: 0 } : u)));
      setEditingUser((prev) => (prev && prev.id === record.id ? { ...prev, totp_enabled: 0 } : prev));
    } catch (e) {
      console.error(e);
    }
  };

  const baseColumns: any[] = [
    {
      title: t('users.uid'),
      dataIndex: 'uid',
      key: 'uid',
      render: (text: string) => (
        <Text
          code
          copyable={{ text: String(text || ''), tooltips: [t('common.copy', '复制'), t('common.copy_success', '已复制')] }}
          style={{ color: '#fff', padding: '2px 6px', whiteSpace: 'nowrap', fontSize: 13 }}
        >
          {text}
        </Text>
      ),
    },
    {
      title: !isAdminPage && kycFilter !== 'all' ? (
        <Space size={4}>
          <span>{t('users.username')}</span>
          <Tag
            color={kycFilterColor(kycFilter)}
            closable
            onClose={(e) => {
              e.preventDefault();
              e.stopPropagation();
              setKycFilter('all');
            }}
            style={{ margin: 0, fontSize: 11, padding: '0 4px', lineHeight: '18px' }}
          >
            {kycFilterLabel(kycFilter)}
          </Tag>
        </Space>
      ) : t('users.username'),
      dataIndex: 'username',
      key: 'username',
      width: 320,
      ...(!isAdminPage ? {
        filterDropdown: ({ setSelectedKeys, confirm }: any) => (
          <div style={{ padding: '8px 12px' }}>
            <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginBottom: 6 }}>
              {t('users.filter_kyc_title', '实名状态')}
            </div>
            <Radio.Group
              value={kycFilter}
              onChange={(e) => {
                setKycFilter(e.target.value);
                setSelectedKeys([e.target.value]);
                confirm();
              }}
              style={{ display: 'flex', flexDirection: 'column', gap: 8 }}
            >
              <Radio value="all">{t('users.filter_all_kyc', '全部状态')}</Radio>
              {KYC_FILTER_KEYS.map((val) => (
                <Radio key={val} value={val}>{kycFilterLabel(val)}</Radio>
              ))}
            </Radio.Group>
          </div>
        ),
        filterIcon: () => (
          <FilterOutlined style={{ color: kycFilter !== 'all' ? '#1677ff' : undefined }} />
        ),
      } : {}),
      render: (_: string, record: User) => (
        <UserNameCell record={record} onOpen={() => handleEdit(record)} onOpenBinding={() => handleEdit(record, '3')}
          showKyc={!isAdminPage} onOpenKyc={() => handleEdit(record, '6')}
          referrer={record.referred_by ? allUsers.find(u => u.id === record.referred_by || u.uid === record.referred_by || u.username === record.referred_by) : undefined}>
          <UserRemark remark={record.admin_remark} onChange={canEdit ? async (val) => {
            if (val === record.admin_remark) return;
            try {
              await request.put(`/users/${record.uid || record.id}`, { admin_remark: val });
              setAllUsers(prev => prev.map(u => u.id === record.id ? { ...u, admin_remark: val } : u));
              setUsers(prev => prev.map(u => u.id === record.id ? { ...u, admin_remark: val } : u));
            } catch (e) {
              console.error('Failed to update remark:', e);
            }
          } : undefined} />
          <ModelDiscountHoverTag modelDiscounts={record.model_discounts} models={availableModels} unlistedModels={unlistedModels} siteTz={siteOperationTz} />
        </UserNameCell>
      ),
    },
    {
      title: t('users.col_registration_info', '注册信息'),
      key: 'registration_info',
      width: 340,
      render: (_: unknown, record: User) => (
        <UserRegistrationCell record={record} renderContact={isAdminPage ? undefined : renderContactLink}
          ipExtras={!isAdminPage && record.register_ip ? (
            <IpbotInlineExtras
              ip={record.register_ip}
              region={resolveUserIpRegion(record.register_ip, record.register_ip_region)}
              loading={ipbotBatchLoading && !resolveUserIpRegion(record.register_ip, record.register_ip_region)}
              onOpenDetail={openIpbotModal}
            />
          ) : undefined}
        />
      ),
    },
    {
      ...userTypeColumnFilter(t('users.group', '用户等级分组'), isAdminPage ? undefined : { value: userTypeFilter, onChange: setUserTypeFilter }),
      dataIndex: 'user_group',
      key: 'user_group',
      render: (group: string, record: User) => {
        if (record.role === 'admin') {
          const adminGroup = adminGroups.find(g => g.id === record.admin_group_id);
          return <Tag color="purple">{adminGroup ? adminGroup.name : t('users.super_admin', '超级管理员')}</Tag>;
        }
        return <UserLevelCell group={group} level={userLevels.find(l => l.group_key === group)} userType={record.user_type} onOpenType={() => handleEdit(record, '2')} />;
      },
    },
    {
      title: t('users.col_wallet_balance', '钱包余额'),
      key: 'balance',
      width: 320,
      render: (_: unknown, record: User) => (
        <WalletBalanceDisplay 
          record={record} 
          onWalletClick={openWalletDetail} 
          width={140} 
          gap={20} 
          showConsumption
          monthConsumption={walletTimeFilter !== 'all' ? (monthConsumptionMap[record.id] || { system_cost: 0, gift_cost: 0 }) : undefined}
          consumptionLabel={walletTimeFilter === 'day' ? t('users.today_consumption_total', '今日消费合计') : undefined}
        />
      ),
    },

    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: unknown, record: User) => (
        <Space>
          {canEdit && (
            <Button 
              icon={<WalletOutlined />} 
              style={{ color: '#52c41a', borderColor: '#52c41a' }}
              onClick={() => handleRechargeClick(record)} 
              title={t('users.btn_recharge', '充值')}
            />
          )}
          {!isAdminPage && isInvoiceEnabled && (
            <Tooltip title={invoiceBtnTitle}>
              <Button 
                icon={<FileTextOutlined />} 
                style={{ color: '#fa8c16', borderColor: '#fa8c16' }}
                onClick={() => navigate(`/${adminPath}/users/${record.uid || record.id}/invoices`)}
              />
            </Tooltip>
          )}
          {canEdit && !isAdminPage && (
            <Button 
              icon={<LoginOutlined />} 
              style={{ color: '#1677ff', borderColor: '#1677ff' }}
              onClick={() => handleImpersonate(record)}
              title={t('users.btn_login_as_user', '登录此用户')}
            />
          )}
          <Tooltip title={canEdit ? t('common.edit', '编辑') : t('common.view', '查看')}>
            <Button icon={canEdit ? <EditOutlined /> : <EyeOutlined />} onClick={() => handleEdit(record)} />
          </Tooltip>
          {canEdit && (
            isSuperAdminUser(record) ? (
              <Tooltip title={t('users.super_admin_cannot_delete', '超级管理员不可删除')}>
                <Button icon={<DeleteOutlined />} danger disabled />
              </Tooltip>
            ) : (
              <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record)}>
                <Button icon={<DeleteOutlined />} danger />
              </Popconfirm>
            )
          )}
        </Space>
      ),
    },
  ];

  const columns = baseColumns.map((col: any) => ({
    ...col,
    width: columnsWidths[col.key as string] || col.width || 150,
    onHeaderCell: (column: any) => ({
      width: column.width,
      onResize: handleResize(column.key as string),
    }),
  }));

  return (
    <Card variant="borderless">
      {!isModalVisible ? (
      <>
      <div style={{ display: 'flex', flexDirection: screens.xs ? 'column' : 'row', justifyContent: 'space-between', marginBottom: 12, gap: 12 }}>
        <Title level={screens.xs ? 4 : 2} style={{ margin: 0, whiteSpace: 'nowrap', flexShrink: 0 }}>
          {isAdminPage ? t('menu.admin_list') : t('menu.user_list')}
        </Title>
        <Space wrap>
          {!isAdminPage && (
            <Select
              value={filterGroup}
              onChange={handleFilterGroupChange}
              popupMatchSelectWidth={false}
              style={{ width: screens.xs ? '100%' : 128, fontSize: 12, height: 32 }}
              styles={{ popup: { root: { fontSize: 12, minWidth: 200 } } }}
              options={[
                { value: 'all', label: t('users.filter_all_user_levels', '全部用户等级') },
                ...userLevels.map(level => {
                  const isSiteFloor = isSiteFloorDiscountMode(level.discount_type);
                  const levelDiscEnabled = isLevelDiscountEnabled(level.discount_type);
                  return {
                    value: level.group_key,
                    label: isSiteFloor
                      ? `${level.name} (${t('user_levels.site_floor_rate_tag', '按站点折扣限价')})`
                      : `${level.name} (${level.discount}x${levelDiscEnabled ? '' : t('users.level_discount_disabled_dot', '·未启用')})`,
                  };
                })
              ]}
            />
          )}
          {isAdminPage && (
            <Select
              value={filterGroup}
              onChange={handleFilterGroupChange}
              style={{ width: screens.xs ? '100%' : 200, fontSize: 12, height: 32 }}
              styles={{ popup: { root: { fontSize: 12 } } }}
              options={[
                { value: 'all', label: t('users.filter_all_admin_groups', '全部管理员等级') },
                ...adminGroups.map(group => ({ value: String(group.id), label: group.name }))
              ]}
            />
          )}
          {!isAdminPage && (
            <Select
              value={listSort}
              open={sortMenuOpen}
              onOpenChange={setSortMenuOpen}
              onChange={setListSort}
              popupMatchSelectWidth={false}
              style={{ width: screens.xs ? '100%' : 108, fontSize: 12, height: 32 }}
              styles={{ popup: { root: { fontSize: 12, padding: 4, minWidth: 220 } } }}
              options={userListSortOptions}
              popupRender={() => (
                <div onMouseDown={(e) => e.preventDefault()}>
                  <div
                    onClick={() => { setListSort('default'); setSortMenuOpen(false); }}
                    style={{
                      padding: '6px 8px',
                      borderRadius: 4,
                      cursor: 'pointer',
                      background: listSort === 'default'
                        ? (_isLight ? 'rgba(22,119,255,0.08)' : 'rgba(22,119,255,0.2)')
                        : 'transparent',
                    }}
                  >
                    {t('users.sort_default', '默认排序')}
                  </div>
                  {USER_LIST_SORT_ROWS.map((row) => {
                    const desc = `${row.key}_desc` as UserListSort;
                    const asc = `${row.key}_asc` as UserListSort;
                    const dirBtn = (value: UserListSort, glyph: string) => {
                      const active = listSort === value;
                      return (
                        <button
                          type="button"
                          onClick={() => { setListSort(value); setSortMenuOpen(false); }}
                          style={{
                            width: 28,
                            height: 24,
                            border: 'none',
                            borderRadius: 4,
                            cursor: 'pointer',
                            fontSize: 13,
                            lineHeight: '24px',
                            padding: 0,
                            background: active ? '#1677ff' : 'transparent',
                            color: active ? '#fff' : (_isLight ? 'rgba(0,0,0,0.65)' : 'rgba(255,255,255,0.75)'),
                          }}
                        >
                          {glyph}
                        </button>
                      );
                    };
                    return (
                      <div
                        key={row.key}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 12,
                          padding: '2px 4px 2px 8px',
                          borderRadius: 4,
                        }}
                      >
                        <span>{row.label}</span>
                        <span style={{ display: 'flex', gap: 2 }}>
                          {dirBtn(desc, '↓')}
                          {dirBtn(asc, '↑')}
                        </span>
                      </div>
                    );
                  })}
                </div>
              )}
            />
          )}
          {!isAdminPage && (
            <Select
              value={walletTimeFilter}
              onChange={(v) => {
                setWalletTimeFilter(v);
                localStorage.setItem('walletTimeFilter', v);
              }}
              options={[
                { label: t('users.wallet_time_month', '当月数据'), value: 'month' },
                { label: t('users.wallet_time_all', '全部数据'), value: 'all' },
                { label: t('users.wallet_time_day', '当天数据'), value: 'day' },
              ]}
              popupMatchSelectWidth={false}
              style={{ width: screens.xs ? '100%' : 108, fontSize: 12, height: 32 }}
              styles={{ popup: { root: { fontSize: 12, minWidth: 120 } } }}
            />
          )}
          <Input 
            prefix={<SearchOutlined style={{ color: 'var(--ant-color-text-quaternary, #bfbfbf)' }} />}
            placeholder={t('users.search_users_placeholder', '搜索用户名/ID/昵称/邮箱/手机号/微信/IP/备注...')} 
            allowClear 
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)} 
            onBlur={() => setSearchText(searchText.trim())}
            onPressEnter={(e) => setSearchText((e.target as HTMLInputElement).value.trim())}
            style={{ width: screens.xs ? '100%' : 280, fontSize: 12, height: 32 }}
          />
          {!isAdminPage && (
            <Input 
              prefix={<SearchOutlined style={{ color: 'var(--ant-color-text-quaternary, #bfbfbf)' }} />}
              placeholder={t('users.search_referrer_placeholder', '搜索推荐人(UID/用户名/昵称)...')} 
              allowClear 
              value={filterReferrer}
              onChange={(e) => setFilterReferrer(e.target.value)} 
              onBlur={() => setFilterReferrer(filterReferrer.trim())}
              onPressEnter={(e) => setFilterReferrer((e.target as HTMLInputElement).value.trim())}
              style={{ width: screens.xs ? '100%' : 220, fontSize: 12, height: 32 }}
            />
          )}
          {!isAdminPage && (
            <Select
              value={featureFilter}
              onChange={setFeatureFilter}
              style={{ width: screens.xs ? '100%' : 108, fontSize: 12, height: 32 }}
              styles={{ popup: { root: { fontSize: 12 } } }}
              options={[
                { value: 'all', label: t('users.feature_all_users', '全部用户') },
                { value: 'model_discount', label: t('users.feature_model_discount', '模型打折') },
                { value: 'credit', label: t('users.feature_credit_users', '信控用户') },
                { value: 'arrears', label: t('users.feature_arrears_users', '欠费用户') },
              ]}
            />
          )}
          {canEdit && !isAdminPage && (
            <Button
              icon={<CheckSquareOutlined />}
              type={isBatchEditMode ? 'primary' : 'default'}
              danger={isBatchEditMode}
              disabled={batchLoading}
              onClick={() => {
                setIsBatchEditMode(!isBatchEditMode);
                if (isBatchEditMode) setSelectedRowKeys([]);
              }}
              style={{ height: 32, borderRadius: 6, fontSize: 12 }}
            >
              {isBatchEditMode ? t('users.exit_batch_select', '退出选择') : t('users.batch_select_edit', '选择编辑')}
            </Button>
          )}
          {canEdit && (
            <Button type="primary" icon={<PlusOutlined />} onClick={handleAdd} style={{ height: 32, borderRadius: 6, fontSize: 12 }}>{isAdminPage ? t('users.add_admin', '添加管理员') : t('users.add_regular_user', '添加普通用户')}</Button>
          )}
        </Space>
      </div>

      {!isAdminPage && contactFilter && (
        <Alert
          type="info"
          showIcon
          closable
          onClose={() => setContactFilter(null)}
          style={{ marginBottom: 12 }}
          message={
            <Space wrap size={10} style={{ alignItems: 'center' }}>
              <span>
                {contactFilter.kind === 'ip' ? (
                  t('users.filter_banner_ip', '当前筛选注册 IP {{value}}：共 {{count}} 个账号', { value: contactFilter.value, count: displayedUsers.length })
                ) : (
                  <>
                    {t('users.filter_banner_contact', '当前筛选{{kind}} {{value}}', {
                      kind: contactFilter.kind === 'email'
                        ? t('users.email', '邮箱')
                        : contactFilter.kind === 'mobile'
                          ? t('users.mobile', '手机号')
                          : t('users.wechat', '微信'),
                      value: contactFilter.value,
                    })}
                    {contactBind
                      ? t('users.filter_banner_bind_info', '：已绑定 {{bound}} 个账号，上限 {{limit}}{{override}}', {
                          bound: contactBind.bound_count,
                          limit: contactBind.limit,
                          override: contactBind.is_override
                            ? t('users.filter_banner_override_default', '（已单独设置，站点默认 {{defaultLimit}}）', { defaultLimit: contactBind.default_limit })
                            : t('users.filter_banner_site_default', '（站点默认）'),
                        })
                      : ''}
                  </>
                )}
              </span>
              {contactFilter.kind === 'ip' && (() => {
                const ipVal = contactFilter.value.trim();
                const isBlacklisted =
                  Boolean(settings?.site?.ip_blacklist_enabled) &&
                  (settings?.site?.ip_blacklist || []).some((item: string) => item.trim() === ipVal);
                if (isBlacklisted) {
                  return (
                    <Space size={6}>
                      <Tag color="error">{t('users.already_blacklisted', '已在黑名单')}</Tag>
                      {canEdit && canEditBasicSettings && (
                        <Popconfirm
                          title={t('users.confirm_remove_blacklist', '确定将 IP {{ip}} 从注册黑名单中移出？', { ip: ipVal })}
                          okText={t('users.btn_remove_from_list', '移出')}
                          cancelText={t('common.cancel', '取消')}
                          onConfirm={() => handleRemoveIpFromBlacklist(ipVal)}
                        >
                          <Button type="link" size="small" danger loading={blacklistLoading} style={{ padding: 0 }}>
                            {t('users.btn_remove_blacklist', '移出黑名单')}
                          </Button>
                        </Popconfirm>
                      )}
                    </Space>
                  );
                }
                if (!canEdit || !canEditBasicSettings) {
                  return null;
                }
                return (
                  <Popconfirm
                    title={t('users.confirm_add_blacklist', '确定将 IP {{ip}} 加入黑名单？', { ip: ipVal })}
                    description={t('users.confirm_add_blacklist_desc', '加入后，该 IP 将无法进行登录、注册、找回密码和绑定账号等操作。')}
                    okText={t('users.btn_confirm_add', '确认加入')}
                    cancelText={t('common.cancel', '取消')}
                    okButtonProps={{ danger: true }}
                    onConfirm={() => handleAddIpToBlacklist(ipVal)}
                  >
                    <Button
                      danger
                      size="small"
                      icon={<StopOutlined />}
                      loading={blacklistLoading}
                    >
                      {t('users.btn_add_ip_blacklist', 'IP加入黑名单')}
                    </Button>
                  </Popconfirm>
                );
              })()}
              {canEdit && contactFilter.kind !== 'ip' && (
                <Button type="link" size="small" icon={<SettingOutlined />} onClick={openLimitModal}>{t('users.btn_edit_bind_limit', '修改上限')}</Button>
              )}
            </Space>
          }
        />
      )}

      {/* 批量操作工具条 */}
      {canEdit && !isAdminPage && (
        <BatchToolbarCollapse open={isBatchEditMode}>
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 8,
            padding: '8px 14px',
            borderRadius: 8,
            backgroundColor: _isLight ? '#e6f4ff' : '#111b26',
            border: _isLight ? '1px solid #91caff' : '1px solid #154173',
          }}>
          <Space wrap size={10} align="center" styles={{ item: { display: 'inline-flex', alignItems: 'center' } }}>
            <Button
              size="small"
              disabled={batchLoading}
              onClick={() => {
                const ids = currentPageUsers.map(u => String(u.id));
                setSelectedRowKeys(prev => Array.from(new Set([...prev.map(String), ...ids])));
              }}
            >
              {t('common.select_all', '全选')}
            </Button>
            <Button
              size="small"
              disabled={selectedRowKeys.length === 0 || batchLoading}
              onClick={() => setSelectedRowKeys([])}
            >
              {t('users.batch_deselect', '取消选择')}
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
                color: _isLight ? '#0958d9' : '#1677ff',
                marginLeft: 4,
              }}
            >
              <span>{t('users.batch_selected_prefix', '已选择')}</span>
              <span style={{ fontSize: 15, fontWeight: 700, lineHeight: 1 }}>{selectedRowKeys.length}</span>
              <span>{t('users.batch_selected_unit', '项')}</span>
            </Text>
            <BatchExitButton
              title={t('users.exit_batch_select', '退出选择')}
              disabled={batchLoading}
              onClick={() => {
                setIsBatchEditMode(false);
                setSelectedRowKeys([]);
              }}
            />
            {batchProgress && (
              <Space size={8} style={{ alignItems: 'center', marginLeft: 8 }}>
                <Progress
                  percent={Math.round((batchProgress.processed / Math.max(batchProgress.total, 1)) * 100)}
                  size="small"
                  status="active"
                  style={{ width: 140, margin: 0 }}
                />
                <Text style={{ fontSize: 12, color: _isLight ? '#0958d9' : '#69b1ff', whiteSpace: 'nowrap' }}>
                  {t('users.batch_progress_text', '正在{{action}} {{processed}}/{{total}}', {
                    action: batchProgress.label,
                    processed: batchProgress.processed,
                    total: batchProgress.total,
                  })}
                  {batchProgress.failed > 0 ? t('users.batch_progress_failed_paren', ' (失败 {{count}})', { count: batchProgress.failed }) : ''}
                </Text>
                <Button
                  size="small"
                  danger
                  onClick={() => {
                    batchCancelRef.current = true;
                  }}
                >
                  {t('users.batch_stop', '停止')}
                </Button>
              </Space>
            )}
          </Space>

          <Space wrap size={8}>
            <Button
              size="small"
              type="primary"
              icon={<CheckCircleOutlined />}
              disabled={selectedRowKeys.length === 0 || batchLoading}
              loading={batchLoading}
              onClick={() => handleBatchChangeActive(1)}
              style={{ backgroundColor: '#52c41a', borderColor: '#52c41a' }}
            >
              {t('users.batch_enable_users', '用户启用')}
            </Button>
            <Button
              size="small"
              icon={<StopOutlined />}
              disabled={selectedRowKeys.length === 0 || batchLoading}
              loading={batchLoading}
              onClick={() => handleBatchChangeActive(0)}
            >
              {t('users.batch_disable_users', '用户禁用')}
            </Button>
            <Button
              size="small"
              icon={<CreditCardOutlined />}
              disabled={selectedRowKeys.length === 0 || batchLoading}
              loading={batchLoading}
              onClick={() => handleBatchChangePay(1)}
            >
              {t('users.batch_enable_pay', '支付开启')}
            </Button>
            <Button
              size="small"
              icon={<StopOutlined />}
              disabled={selectedRowKeys.length === 0 || batchLoading}
              loading={batchLoading}
              onClick={() => handleBatchChangePay(0)}
            >
              {t('users.batch_disable_pay', '支付关闭')}
            </Button>
            <Popconfirm
              title={t('users.batch_delete_confirm_title', '确定要批量删除选中的用户吗？')}
              description={t('users.batch_delete_confirm_desc', '将分批安全删除选中的 {{count}} 个用户，此操作不可撤销。', { count: selectedRowKeys.length })}
              onConfirm={handleBatchDelete}
              okText={t('users.batch_delete_ok', '确认删除')}
              cancelText={t('common.cancel', '取消')}
              okButtonProps={{ danger: true, loading: batchLoading }}
            >
              <Button
                size="small"
                danger
                icon={<DeleteOutlined />}
                disabled={selectedRowKeys.length === 0 || batchLoading}
                loading={batchLoading}
              >
                {t('users.batch_delete_users', '用户删除')}
              </Button>
            </Popconfirm>
          </Space>
          </div>
        </BatchToolbarCollapse>
      )}

      {screens.xs ? (
        <MobileCardList
          dataSource={currentPageUsers}
          loading={loading}
          rowKey="id"
          pagination={listPagination({
            current: currentPage,
            pageSize,
            total: displayedUsers.length,
            onChange: onPageChange,
          })}
          renderCard={(record: any) => {
            const level = userLevels.find((l: any) => l.group_key === record.user_group);
            const levelName = level ? level.name : (record.user_group || 'default').toUpperCase();
            return (
              <MobileCard
                title={
                  <Space>
                    {canEdit && isBatchEditMode && !isAdminPage && (
                      <Checkbox
                        checked={selectedRowKeys.includes(record.id)}
                        onChange={(e) => {
                          if (e.target.checked) {
                            setSelectedRowKeys(prev => [...prev, record.id]);
                          } else {
                            setSelectedRowKeys(prev => prev.filter(k => k !== record.id));
                          }
                        }}
                      />
                    )}
                    <Avatar size={22} src={record.avatar || undefined} icon={<UserOutlined />} />
                    <Text strong>{record.username}</Text>
                    {record.nickname && <Text type="secondary">({record.nickname})</Text>}
                  </Space>
                }
                extra={
                  <Space size={4} wrap>
                    <Tag color={record.is_active ? 'success' : 'error'}>{record.is_active ? t('common.active') : t('common.disabled')}</Tag>
                    {record.totp_enabled === 1 && (
                      <Tag
                        color="cyan"
                        style={{ cursor: 'pointer' }}
                        onClick={() => handleEdit(record, '3')}
                      >
                        2FA
                      </Tag>
                    )}
                    {!isAdminPage && <KycStatusTags record={record} onOpen={() => handleEdit(record, '6')} />}
                  </Space>
                }
              >
                <CardRow label="UID">
                  <Text
                    code
                    copyable={{ text: String(record.uid || ''), tooltips: [t('common.copy', '复制'), t('common.copy_success', '已复制')] }}
                    style={{ color: '#fff', fontSize: 12 }}
                  >
                    {record.uid}
                  </Text>
                </CardRow>
                {isRealEmail(record.email) && (
                  <CardRow label={t('users.email', '邮箱')}>
                    {isAdminPage ? (
                      <Text style={{ fontSize: 12 }}>{record.email}</Text>
                    ) : (
                      renderContactLink('email', record.email!, { compact: true })
                    )}
                  </CardRow>
                )}
                {record.mobile && (
                  <CardRow label={t('users.mobile', '手机号')}>
                    {isAdminPage ? (
                      <Text style={{ fontSize: 12 }}>{record.mobile}</Text>
                    ) : (
                      renderContactLink('mobile', record.mobile, { compact: true })
                    )}
                  </CardRow>
                )}
                {record.wechat_id && (
                  <CardRow label={t('users.wechat', '微信')}>
                    {isAdminPage ? (
                      <Text style={{ fontSize: 12 }}>{record.wechat_name || record.wechat_id}</Text>
                    ) : (
                      renderContactLink('wechat', record.wechat_id, {
                        compact: true,
                        displayText: record.wechat_name ? `${record.wechat_name} (${record.wechat_id.slice(0, 8)}…)` : record.wechat_id,
                      })
                    )}
                  </CardRow>
                )}
                
                {/* 推荐人 */}
                {record.referred_by && (() => {
                  const referrer = allUsers.find(u => u.id === record.referred_by || u.uid === record.referred_by || u.username === record.referred_by);
                  return (
                    <CardRow label={t('users.referrer_label', '推荐人')}>
                      <Text type="secondary" style={{ fontSize: '12px' }}>
                        {referrer ? `${referrer.username}${referrer.nickname ? ` (${referrer.nickname})` : ''} (UID: ${referrer.uid || referrer.id})` : record.referred_by}
                      </Text>
                    </CardRow>
                  );
                })()}

                {/* 备注 (可编辑) */}
                <CardRow label={t('users.remark', '备注')}>
                  <div style={{ maxWidth: 200, display: 'flex', justifyContent: 'flex-end' }}>
                    <Text 
                      type="secondary" 
                      style={{ fontSize: '12px', textAlign: 'right' }}
                      ellipsis={{ tooltip: record.admin_remark || (canEdit ? t('users.add_remark', '添加备注') : undefined) }}
                      editable={canEdit ? {
                        text: record.admin_remark || '',
                        onChange: async (val) => {
                          if (val === record.admin_remark) return;
                          try {
                            await request.put(`/users/${record.uid || record.id}`, { admin_remark: val });
                            setAllUsers(prev => prev.map(u => u.id === record.id ? { ...u, admin_remark: val } : u));
                            setUsers(prev => prev.map(u => u.id === record.id ? { ...u, admin_remark: val } : u));
                          } catch (e) {
                            console.error('Failed to update remark:', e);
                          }
                        },
                        tooltip: t('users.click_edit_remark', '点击编辑用户备注'),
                        triggerType: ['icon']
                      } : false}
                    >
                      {record.admin_remark || (canEdit ? t('users.add_remark', '添加备注') : '-')}
                    </Text>
                  </div>
                </CardRow>

                {/* 模型单独折扣标识 */}
                {record.model_discounts && (
                  <CardRow label={t('users.tab_model_discount', '模型折扣')}>
                    <ModelDiscountHoverTag modelDiscounts={record.model_discounts} models={availableModels} unlistedModels={unlistedModels} siteTz={siteOperationTz} compact />
                  </CardRow>
                )}

                {isAdminPage ? (
                  <CardRow label={t('users.group_short', '分组')}>
                    {(() => {
                      const adminGroup = adminGroups.find((g: any) => g.id === record.admin_group_id);
                      return <Tag color="purple">{adminGroup ? adminGroup.name : t('users.super_admin', '超级管理员')}</Tag>;
                    })()}
                  </CardRow>
                ) : (
                  <CardRow label={t('users.group', '用户等级分组')}>
                    <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-end', gap: '4px' }}>
                      <Space size={4} wrap>
                        <Tag color={record.user_group === 'vip' ? 'gold' : record.user_group === 'partner' ? 'cyan' : 'default'} style={{ margin: 0 }}>
                          {levelName}
                        </Tag>
                        {renderUserTypeTag(record.user_type, () => handleEdit(record, '2'))}
                      </Space>
                      {level && (
                        <Text type="secondary" style={{ fontSize: '12px' }}>
                          {isSiteFloorDiscountMode(level.discount_type)
                            ? t('user_levels.site_floor_rate_tag', '按站点折扣限价')
                            : isLevelDiscountEnabled(level.discount_type)
                              ? t('users.discount_rate_prefix', '折扣倍率: {{rate}}x', { rate: level.discount })
                              : t('users.discount_rate_disabled_prefix', '折扣倍率: {{rate}}x (未启用)', { rate: level.discount })}
                        </Text>
                      )}
                    </div>
                  </CardRow>
                )}

                <div style={{ padding: '8px 0', borderBottom: '1px solid var(--ant-color-border-secondary)', borderTop: '1px solid var(--ant-color-border-secondary)', marginTop: 8 }}>
                  <div style={{ marginBottom: 8 }}>
                    <Text type="secondary" style={{ fontSize: 13 }}>{t('users.wallet_data', '钱包数据')}</Text>
                  </div>
                  <WalletBalanceDisplay 
                    record={record} 
                    onWalletClick={openWalletDetail} 
                    showConsumption
                    monthConsumption={walletTimeFilter !== 'all' ? (monthConsumptionMap[record.id] || { system_cost: 0, gift_cost: 0 }) : undefined}
                    consumptionLabel={walletTimeFilter === 'day' ? t('users.today_consumption_total', '今日消费合计') : undefined}
                    gap={12}
                  />
                </div>
                <CardRow label={t('users.register_ip_compact', '注册IP')}>
                  {!isAdminPage && record.register_ip ? (
                    <span style={{ display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', justifyContent: 'flex-end', gap: 4 }}>
                      {renderContactLink('ip', record.register_ip, { compact: true })}
                      <IpbotInlineExtras
                        ip={record.register_ip}
                        region={resolveUserIpRegion(record.register_ip, record.register_ip_region)}
                        loading={ipbotBatchLoading && !resolveUserIpRegion(record.register_ip, record.register_ip_region)}
                        onOpenDetail={openIpbotModal}
                      />
                    </span>
                  ) : (
                    <Text type="secondary" style={{ fontSize: 12 }}>{record.register_ip || t('users.ipbot_unknown', '未知')}</Text>
                  )}
                </CardRow>
                <CardRow label={t('users.joined', '加入时间')}><Text type="secondary" style={{ fontSize: 12 }}>{formatApiDateTime(record.created_at, 'MM-DD HH:mm')}</Text></CardRow>
                <CardRow label={t('users.last_active_label', '最后活跃')}><Text type="secondary" style={{ fontSize: 12 }}>{record.updated_at ? formatApiDateTime(record.updated_at, 'MM-DD HH:mm') : t('users.ipbot_unknown', '未知')}</Text></CardRow>
                <CardActions>
                  {canEdit && (
                    <Button size="small" icon={<WalletOutlined />} style={{ color: '#52c41a', borderColor: '#52c41a' }} onClick={() => handleRechargeClick(record)} title={t('users.btn_recharge', '充值')} />
                  )}
                  {!isAdminPage && isInvoiceEnabled && (
                    <Tooltip title={invoiceBtnTitle}>
                      <Button size="small" icon={<FileTextOutlined />} style={{ color: '#fa8c16', borderColor: '#fa8c16' }} onClick={() => navigate(`/${adminPath}/users/${record.uid || record.id}/invoices`)} />
                    </Tooltip>
                  )}
                  {canEdit && !isAdminPage && (
                    <Button size="small" icon={<LoginOutlined />} style={{ color: '#1677ff', borderColor: '#1677ff' }} onClick={() => handleImpersonate(record)} title={t('users.btn_login_as_user', '登录此用户')} />
                  )}
                  <Tooltip title={canEdit ? t('common.edit', '编辑') : t('common.view', '查看')}>
                    <Button size="small" icon={canEdit ? <EditOutlined /> : <EyeOutlined />} onClick={() => handleEdit(record)} />
                  </Tooltip>
                  {canEdit && (
                    isSuperAdminUser(record) ? (
                      <Tooltip title={t('users.super_admin_cannot_delete', '超级管理员不可删除')}>
                        <Button size="small" icon={<DeleteOutlined />} danger disabled />
                      </Tooltip>
                    ) : (
                      <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record)}>
                        <Button size="small" icon={<DeleteOutlined />} danger />
                      </Popconfirm>
                    )
                  )}
                </CardActions>
              </MobileCard>
            );
          }}
        />
      ) : (
        <Table
          components={{
            header: {
              cell: ResizableTitle,
            },
          }}
          className="compact-table"
          dataSource={displayedUsers}
          columns={columns}
          rowKey="id"
          loading={loading}
          size="small"
          pagination={listPagination({
            current: currentPage,
            pageSize,
            total: displayedUsers.length,
            onChange: onPageChange,
          })}
          scroll={{ x: 'max-content' }}
          showSorterTooltip={false}
          rowSelection={canEdit && isBatchEditMode && !isAdminPage ? {
            selectedRowKeys,
            preserveSelectedRowKeys: true,
            onChange: (keys: React.Key[]) => setSelectedRowKeys(keys),
          } : undefined}
        />
      )}
      </>
      ) : (
        <div style={{ animation: 'fadeIn 0.3s' }}>
          <div style={{ display: 'flex', alignItems: 'center', marginBottom: 12, gap: screens.xs ? 8 : 16, flexWrap: 'wrap' }}>
            <Button icon={<ArrowLeftOutlined />} onClick={handleBackToList}>{t('common.back', '返回')}</Button>
            <Title level={screens.xs ? 4 : 3} style={{ margin: 0 }}>
              {editingUser
                ? `${canEdit ? t('users.edit_user') : t('users.view_user', '查看用户')}${editingUser.uid ? ` (UID: ${editingUser.uid})` : ''}`
                : (isAdminPage ? t('users.add_admin', '添加管理员') : t('users.add_regular_user', '添加普通用户'))}
            </Title>
            {!canEdit && (
              <Tag icon={<EyeOutlined />} style={{ margin: 0 }}>
                {t('admin_perm.readonly_mode', '只读查看')}
              </Tag>
            )}
          </div>
          {userLoading ? (
            <div style={{ textAlign: 'center', padding: '80px 0' }}>
              <Spin size="large" tip={t('users.loading_user_info', '正在加载用户信息...')} />
            </div>
          ) : (
            <div style={{ width: '100%' }}>
              <Form form={form} layout="vertical" disabled={!canEdit} onFinish={canEdit ? handleSave : undefined} onFinishFailed={({ errorFields }) => {
                saveIntentRef.current = 'stay';
                if (errorFields[0]?.errors?.[0]) message.error(errorFields[0].errors[0]);
              }}>
                <Tabs
                  activeKey={userEditActiveTab}
                  onChange={handleTabChange}
                  items={[
                  {
                    key: '1',
                    label: t('users.tab_basic_info', '用户基本信息'),
                    forceRender: true,
                    children: (
                      <>
          {editingUser?.uid && (
            <Form.Item
              label={t('users.avatar_label', '用户头像')}
              extra={canEdit ? t('users.avatar_extra', '点击头像选择 50MB 以内的图片，在浏览器内裁剪后保存为 256×256') : undefined}
            >
              {canEdit ? (
                <>
                  <Upload accept="image/*" showUploadList={false} beforeUpload={handleAvatarUpload} disabled={avatarUploading}>
                    <Spin spinning={avatarUploading}>
                      <Avatar size={64} src={editingUser.avatar || undefined} icon={<UserOutlined />} style={{ cursor: 'pointer' }} />
                    </Spin>
                  </Upload>
                  {avatarCropFile && (
                    <AvatarCropModal file={avatarCropFile} onCancel={() => setAvatarCropFile(null)} onConfirm={handleAvatarCropped} />
                  )}
                </>
              ) : (
                <Avatar size={64} src={editingUser.avatar || undefined} icon={<UserOutlined />} />
              )}
            </Form.Item>
          )}
          {editingUser?.uid && (
            <Form.Item label={t('users.uid', '用户 UID')}>
              <Input
                value={editingUser.uid}
                disabled
                addonAfter={<Typography.Text copyable={{ text: editingUser.uid }} style={{ cursor: 'pointer' }} />}
              />
            </Form.Item>
          )}
          <Form.Item
            name="username"
            label={t('users.username')}
            rules={[
              { required: true, message: t('users.username_required', '请输入用户名') },
              {
                validator: (_, val) =>
                  (editingUser && val === editingUser.username) || !val || (val.length >= 5 && val.length <= 48)
                    ? Promise.resolve()
                    : Promise.reject(new Error(val.length < 5 ? t('users.username_min_len', '用户名长度不能少于 5 个字符') : t('users.username_max_len', '正确输入用户名限制为 48 字')))
              }
            ]}
          >
            <Input placeholder={t('users.username')} />
          </Form.Item>
          <Form.Item
            name="nickname"
            label={t('users.nickname_label', '用户昵称')}
            rules={[
              {
                validator: (_, val) => {
                  const trimmed = typeof val === 'string' ? val.trim() : '';
                  if (!trimmed) {
                    if (typeof val === 'string' && val.length > 0) {
                      return Promise.reject(new Error(t('users.nickname_no_spaces_only', '昵称不能为纯空格')));
                    }
                    return Promise.resolve();
                  }
                  const len = Array.from(trimmed).length;
                  if (len < 4) {
                    return Promise.reject(new Error(t('users.nickname_min_len', '昵称长度不能少于 4 个字符')));
                  }
                  if (len > 30) {
                    return Promise.reject(new Error(t('users.nickname_max_len', '昵称长度最多不能超过 30 个字符')));
                  }
                  if (!/^[\p{L}\p{M}\p{N}_&-]+$/u.test(trimmed) || /^\p{M}|\p{M}{4,}/u.test(trimmed)) {
                    return Promise.reject(new Error(t('users.nickname_allowed_chars', '昵称仅支持各国语言文字、数字及英文符号 - _ &，不能包含其他标点或特殊字符')));
                  }
                  if (!/[\p{L}\p{N}]/u.test(trimmed)) {
                    return Promise.reject(new Error(t('users.nickname_require_alnum', '昵称不能全为符号，须包含文字或数字')));
                  }
                  return Promise.resolve();
                },
              },
            ]}
          >
            <Input placeholder={t('users.nickname_placeholder', '输入用户昵称（4-30 个字符，仅支持文字、数字及 - _ &）')} maxLength={30} />
          </Form.Item>
          <Form.Item label={t('users.full_name_label', '姓名')} style={{ marginBottom: 0 }}>
            <div style={{ display: 'flex', gap: 16 }}>
              <Form.Item
                name="first_name"
                style={{ flex: 1 }}
                rules={[{ max: 32, message: t('users.first_name_max_len', '名长度最多不能超过 32 个字符') }]}
              >
                <Input addonBefore={t('users.first_name_addon', '名')} placeholder={t('users.first_name_placeholder', '请输入名')} allowClear />
              </Form.Item>
              <Form.Item
                name="last_name"
                style={{ flex: 1 }}
                rules={[{ max: 32, message: t('users.last_name_max_len', '姓氏长度最多不能超过 32 个字符') }]}
              >
                <Input addonBefore={t('users.last_name_addon', '姓氏')} placeholder={t('users.last_name_placeholder', '请输入姓氏')} allowClear />
              </Form.Item>
            </div>
          </Form.Item>
          <Form.Item name="birth_ym" label={t('users.birth_ym_label', '出生年月')}>
            <DatePicker
              picker="month"
              style={{ width: '100%' }}
              placeholder={t('users.birth_ym_placeholder', '选择出生年月')}
              disabledDate={(current) => !!current && (current.isAfter(dayjs(), 'month') || current.year() < 1900)}
            />
          </Form.Item>
          <Form.Item name="admin_remark" label={t('users.admin_remark_label', '用户备注 (管理员可见)')}>
            <Input.TextArea placeholder={t('users.admin_remark_placeholder', '写入简便备注例如: vip客户')} rows={3} autoSize={{ minRows: 2, maxRows: 6 }} />
          </Form.Item>
          <Form.Item
            name="referred_by"
            label={t('users.referred_by_label', '上级推荐人 (UID / 用户名)')}
            rules={[
              {
                validator: (_, value) => {
                  if (!value) return Promise.resolve();
                  if (editingUser) {
                    const valStr = String(value).trim();
                    if (
                      valStr === String(editingUser.id) ||
                      (editingUser.uid && valStr === String(editingUser.uid)) ||
                      (editingUser.username && valStr === String(editingUser.username))
                    ) {
                      return Promise.reject(new Error(t('users.err_select_self_referrer', '不能选择自己作为上级推荐人')));
                    }
                  }
                  if (!isAdminPage && findReferrerUser(String(value))?.role === 'admin') {
                    return Promise.reject(new Error(t('users.err_admin_referrer', '上级推荐人不能是管理员')));
                  }
                  return Promise.resolve();
                }
              }
            ]}
          >
            <Select
              showSearch
              allowClear
              placeholder={t('users.referrer_search_placeholder', '输入用户名、UID 或邮箱快速搜索')}
              filterOption={(input, option) => {
                if (!option) return false;
                const searchKey = (option as any)?.searchKey || String(option?.label || '').toLowerCase();
                return searchKey.includes(input.toLowerCase().trim());
              }}
              options={referrerOptions}
            />
          </Form.Item>
          <Form.Item name="mobile" label={t('users.mobile', '手机号')} extra={t('users.mobile_bind_extra', '同一手机号默认可绑定多个用户（上限见注册设置）；列表里点击手机号可筛选并单独改这条上限；清空保存即可解绑手机号')}>
            <Input placeholder={t('users.mobile_input_placeholder', '输入用户手机号 (可选)')} allowClear />
          </Form.Item>
          <Form.Item name="email" label={t('users.email')} rules={[{ type: 'email' }]} extra={t('users.email_bind_extra', '同一邮箱默认可绑定多个用户（上限见注册设置）；列表里点击邮箱可筛选并单独改这条上限；清空保存即可解绑邮箱')}>
            <Input placeholder={t('users.email_input_placeholder', 'email@example.com (可选)')} allowClear />
          </Form.Item>
          {canEdit && (
            <Form.Item 
              name="password" 
              label={editingUser ? t('users.password_hint') : t('login.password')}
              rules={[{ required: !editingUser }]}
            >
              <Input.Password placeholder={t('login.password')} />
            </Form.Item>
          )}
          {!editingUser && (
             <Form.Item name="role" label={t('users.role')} initialValue={targetRole} hidden>
                <Input />
             </Form.Item>
          )}
          {isAdminPage && !isSuperAdminUser(editingUser) && (
            <Form.Item
              name="admin_group_id"
              label={t('users.admin_group_label', '管理员等级')}
              rules={[{ required: true, message: t('users.select_admin_group_required', '请选择管理员等级') }]}
            >
              <Select placeholder={t('users.admin_group_placeholder', '选择管理员等级')}>
                {adminGroups.map(group => (
                  <Option key={group.id} value={group.id}>{group.name}</Option>
                ))}
              </Select>
            </Form.Item>
          )}
          {!editingUser && (
            <div style={{ display: 'flex', gap: 16 }}>
              <Form.Item name="balance" label={`${t('users.sort_balance', '系统钱包余额')} (${currencySymbol})`} initialValue={0} style={{ flex: 1 }}>
                <InputNumber style={{ width: '100%' }} precision={6} min={0} />
              </Form.Item>
              <Form.Item name="gift_balance" label={`${t('users.sort_gift_balance', '赠送钱包余额')} (${currencySymbol})`} initialValue={0} style={{ flex: 1 }}>
                <InputNumber style={{ width: '100%' }} precision={6} min={0} />
              </Form.Item>
            </div>
          )}
          {!isAdminPage && (
            <Form.Item name="user_group" label={t('users.regular_user_level', '普通用户等级')} initialValue="default">
              <Select
                showSearch
                optionLabelProp="label"
                listHeight={420}
                virtual={false}
                placeholder={t('user_levels.search_placeholder', '搜索等级名称 / 等级 ID')}
                options={userLevelOptions}
                filterOption={(input, option) => {
                  const q = input.trim().toLowerCase();
                  if (!q) return true;
                  return String((option as { searchText?: string })?.searchText || '').includes(q);
                }}
                optionRender={(option) => {
                  const d = option.data as (typeof userLevelOptions)[number];
                  const rateLabel = t('user_levels.rate_prefix', '倍率');
                  return (
                    <div className="py-1 leading-snug whitespace-normal">
                      <div className="flex items-start justify-between gap-2 flex-wrap">
                        <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                          <span className={`font-medium text-[13px] ${d.isMissing ? 'text-amber-600 dark:text-amber-400' : 'text-foreground'}`}>
                            {d.name}
                          </span>
                          {d.ulid && (
                            <span className="inline-flex items-center text-[10px] font-mono font-semibold px-1 py-0 rounded border border-border bg-muted/80 text-foreground leading-4">
                              ULID: {d.ulid}
                            </span>
                          )}
                          {d.groupKey && (
                            <span className="text-xs text-muted-foreground font-mono">({d.groupKey})</span>
                          )}
                          {d.isDefault && (
                            <span className="inline-flex items-center text-[10px] px-1 py-0 rounded font-medium border border-border bg-foreground text-background leading-4">
                              {t('user_levels.default_register_tag', '默认注册')}
                            </span>
                          )}
                          {d.isCurrent && (
                            <span className="inline-flex items-center text-[10px] px-1 py-0 rounded border border-blue-500/30 bg-blue-500/10 text-blue-600 dark:text-blue-400 font-medium leading-4">
                              {t('user_levels.current_level_tag', '当前等级')}
                            </span>
                          )}
                        </div>
                        {!d.isMissing && (
                          <div className="shrink-0 flex items-center gap-1.5">
                            {d.isSiteFloorOnly ? (
                              <span className="inline-flex items-center text-[11px] px-1.5 py-0 rounded border border-primary/30 bg-primary/10 text-primary font-medium leading-4">
                                {t('user_levels.site_floor_rate_tag', '按站点折扣限价')}
                              </span>
                            ) : d.hasLevelDisc ? (
                              <>
                                <span className="inline-flex items-center text-[11px] px-1.5 py-0 rounded border border-border bg-muted/70 text-foreground font-mono font-medium leading-4">
                                  {rateLabel} {d.rateNumText}x
                                </span>
                                {d.rateTagKind === 'discount' && (
                                  <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-emerald-500/30 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400 font-medium leading-4">
                                    {d.rateTagText}
                                  </span>
                                )}
                                {d.rateTagKind === 'surcharge' && (
                                  <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-amber-500/30 bg-amber-500/10 text-amber-600 dark:text-amber-400 font-medium leading-4">
                                    {d.rateTagText}
                                  </span>
                                )}
                                {d.rateTagKind === 'original' && (
                                  <span className="inline-flex items-center text-[10px] px-1.5 py-0 rounded border border-border bg-muted/60 text-muted-foreground font-medium leading-4">
                                    {d.rateTagText}
                                  </span>
                                )}
                              </>
                            ) : (
                              <span className="inline-flex items-center text-[11px] px-1.5 py-0 rounded border border-border bg-muted/50 text-muted-foreground font-mono leading-4">
                                <span className="line-through">{d.rateNumText}x</span>
                                <span className="ml-1 font-sans text-[10px]">{t('user_levels.not_enabled_paren', ' (未启用)')}</span>
                              </span>
                            )}
                          </div>
                        )}
                      </div>
                      {d.ruleSummary && (
                        <div className={`text-[11px] mt-0.5 leading-snug ${d.isLockedLevelOnly || d.isSiteFloorOnly ? 'text-primary font-medium' : 'text-muted-foreground'}`}>
                          {d.ruleSummary}
                          {d.hasLowerRiskOnSurcharge && (
                            <span className="ml-1.5 text-amber-600 dark:text-amber-400">
                              {t('user_levels.surcharge_lower_warn_short', '⚠ 含渠道/全站，加价可能被拉低至 1.00x')}
                            </span>
                          )}
                        </div>
                      )}
                      {d.metaTags.length > 0 && (
                        <div className="flex items-center gap-1 flex-wrap mt-1">
                          {d.metaTags.map((tag, idx) => (
                            <span
                              key={idx}
                              className={`inline-flex items-center text-[10px] px-1.5 py-0 rounded border leading-4 ${
                                tag.tone === 'warn'
                                  ? 'border-amber-500/30 bg-amber-500/10 text-amber-600 dark:text-amber-400'
                                  : tag.tone === 'active'
                                    ? 'border-border bg-muted/80 text-foreground'
                                    : 'border-border/70 bg-muted/40 text-muted-foreground'
                              }`}
                            >
                              {tag.text}
                            </span>
                          ))}
                        </div>
                      )}
                      <div className={`text-[11px] mt-1 leading-snug break-words ${d.descText ? 'text-foreground/80' : 'text-muted-foreground/70'}`}>
                        {t('user_levels.remark_colon_text', '备注：{{text}}', { text: d.descText || t('user_levels.no_remark', '暂无备注') })}
                      </div>
                    </div>
                  );
                }}
              />
            </Form.Item>
          )}
          <Form.Item name="is_active" label={t('common.status')} initialValue={1}>
            <Select>
              <Option value={1}>{t('common.active')}</Option>
              <Option value={0}>{t('common.disabled')}</Option>
            </Select>
          </Form.Item>
                      </>
                    )
                  },
                  ...(editingUser ? [{
                    key: '2',
                    label: t('users.tab_user_detail', '用户详细'),
                    forceRender: true,
                    children: (
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 16, marginTop: 8 }}>
                        <div>
                          <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.uid', '用户 UID')}:</Typography.Text>
                          <Typography.Text code copyable={{ text: editingUser.uid }} style={{ fontSize: 13 }}>{editingUser.uid || t('users.ipbot_unknown', '未知')}</Typography.Text>
                        </div>
                        {!isAdminPage && (
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 6 }}>{t('users.filter_user_type_title', '用户类型')}:</Typography.Text>
                            <Form.Item
                              name="user_type"
                              initialValue="official"
                              style={{ marginBottom: 0 }}
                              extra={t('users.user_type_extra', '通过邀请链接注册自动归为「自拓」，直接注册归为「官网」；「存量」与「指派」由管理员手动操作')}
                            >
                              <Select
                                style={{ width: screens.xs ? '100%' : 240 }}
                                options={USER_TYPE_OPTIONS}
                              />
                            </Form.Item>
                          </div>
                        )}
                        {!isAdminPage && (
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.register_source_label', '注册来源:')}</Typography.Text>
                            {renderRegisterSource(editingUser.register_source)}
                          </div>
                        )}
                        <div style={{ display: 'flex', gap: 32, flexWrap: 'wrap' }}>
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.register_time_label', '注册时间:')}</Typography.Text>
                            <Typography.Text>{editingUser.created_at ? formatApiDateTime(editingUser.created_at) : t('users.ipbot_unknown', '未知')}</Typography.Text>
                          </div>
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.register_ip', '注册 IP')}:</Typography.Text>
                            {editingUser.register_ip ? (
                              <span style={{ display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
                                <Typography.Text>{editingUser.register_ip}</Typography.Text>
                                <IpbotInlineExtras
                                  ip={editingUser.register_ip}
                                  region={resolveUserIpRegion(editingUser.register_ip, editingUser.register_ip_region)}
                                  loading={ipbotBatchLoading && !resolveUserIpRegion(editingUser.register_ip, editingUser.register_ip_region)}
                                  onOpenDetail={openIpbotModal}
                                />
                              </span>
                            ) : (
                              <Typography.Text>{t('users.ipbot_unknown', '未知')}</Typography.Text>
                            )}
                          </div>
                        </div>
                        <div style={{ display: 'flex', gap: 32, flexWrap: 'wrap' }}>
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.last_active_time_label', '最后活跃时间:')}</Typography.Text>
                            <Typography.Text>{editingUser.updated_at ? formatApiDateTime(editingUser.updated_at) : t('users.ipbot_unknown', '未知')}</Typography.Text>
                          </div>
                          <div>
                            <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 4 }}>{t('users.last_active_ip_label', '最后活跃 IP:')}</Typography.Text>
                            {(editingUser.last_active_ip || editingUser.register_ip) ? (() => {
                              const activeIp = (editingUser.last_active_ip || editingUser.register_ip || '').trim();
                              const activeRegion = editingUser.last_active_ip
                                ? editingUser.last_active_ip_region
                                : editingUser.register_ip_region;
                              const resolvedActiveRegion = resolveUserIpRegion(activeIp, activeRegion);
                              return (
                                <span style={{ display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
                                  <Typography.Text>{activeIp}</Typography.Text>
                                  <IpbotInlineExtras
                                    ip={activeIp}
                                    region={resolvedActiveRegion}
                                    loading={ipbotBatchLoading && !resolvedActiveRegion}
                                    onOpenDetail={openIpbotModal}
                                  />
                                </span>
                              );
                            })() : (
                              <Typography.Text>{t('users.ipbot_unknown', '未知')}</Typography.Text>
                            )}
                          </div>
                        </div>
                        <div>
                          <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>{t('users.referral_history_label', '关联记录 (流转记录):')}</Typography.Text>
                          <div style={{ padding: '16px 16px 0', background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))', borderRadius: 8, minHeight: 100, border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
                            {editingUser.referral_history ? (
                              <Timeline 
                                items={editingUser.referral_history.split('\n').filter(line => line.trim()).map(line => {
                                  const match = line.match(/^\[(.*?)\]\s*(.*)$/);
                                  if (match) {
                                    return {
                                      color: 'blue',
                                      children: (
                                        <>
                                          <Typography.Text type="secondary" style={{ fontSize: 12, display: 'block' }}>{match[1]}</Typography.Text>
                                          <Typography.Text style={{ marginTop: 2, display: 'block' }}>{match[2]}</Typography.Text>
                                        </>
                                      )
                                    };
                                  }
                                  return { children: <Typography.Text>{line}</Typography.Text> };
                                }).reverse()}
                              />
                            ) : (
                              <Typography.Text type="secondary">{t('users.no_referral_history', '暂无流转记录')}</Typography.Text>
                            )}
                          </div>
                        </div>
                         {/* 账号激活/禁用变更记录（仅非管理员页面显示） */}
                         {!isAdminPage && (
                           <div>
                             <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>{t('users.status_change_logs_label', '用户状态变更记录:')}</Typography.Text>
                             <div style={{ padding: statusLogs.length === 0 && !statusLogsLoading ? 16 : '16px 16px 0', background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))', borderRadius: 8, minHeight: 60, border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
                               {statusLogsLoading ? (
                                 <div style={{ textAlign: 'center', padding: '12px 0' }}><Spin size="small" /></div>
                               ) : statusLogs.length === 0 ? (
                                 <Typography.Text type="secondary">{t('users.no_status_change_logs', '暂无用户状态变更记录')}</Typography.Text>
                               ) : (
                                 <div style={{ maxHeight: 300, overflowY: 'auto' }}>
                                   <Timeline
                                     items={statusLogs.map((log: any) => {
                                       const sourceMap: Record<string, { label: string; color: string }> = {
                                         admin: { label: t('users.source_admin', '管理员'), color: 'blue' },
                                         marketing: { label: t('users.source_marketing_lead', '推广负责人'), color: 'purple' },
                                         system: { label: t('users.source_system_auto', '系统自动'), color: 'default' },
                                       };
                                       const src = sourceMap[log.source] || { label: log.source, color: 'default' };
                                       const statusTag = (value: number) => {
                                         const active = Number(value) !== 0;
                                         return (
                                           <Tag color={active ? 'success' : 'error'} style={{ fontSize: 12, margin: 0 }}>
                                             {active ? t('common.active', '激活') : t('common.disabled', '已禁用')}
                                           </Tag>
                                         );
                                       };
                                       return {
                                         color: Number(log.new_status) !== 0 ? 'green' : 'red',
                                         children: (
                                           <div style={{ paddingBottom: 4 }}>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {formatApiDateTime(log.created_at)}
                                               </Text>
                                               <Tag color={src.color} style={{ fontSize: 11, margin: 0 }}>
                                                 {src.label}
                                               </Tag>
                                             </div>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                               {statusTag(log.old_status)}
                                               <Text style={{ fontSize: 12 }}>→</Text>
                                               {statusTag(log.new_status)}
                                             </div>
                                             <div style={{ marginTop: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {t('users.operator_prefix', '操作人：')}{log.operator || t('users.ipbot_unknown', '未知')}
                                                 {log.remark ? `  ·  ${log.remark}` : ''}
                                               </Text>
                                             </div>
                                           </div>
                                         ),
                                       };
                                     })}
                                   />
                                 </div>
                               )}
                             </div>
                           </div>
                         )}
                         {/* 用户类型变更记录（仅非管理员页面显示） */}
                         {!isAdminPage && (
                           <div>
                             <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>{t('users.type_change_logs_label', '用户类型变更记录:')}</Typography.Text>
                             <div style={{ padding: typeLogs.length === 0 && !typeLogsLoading ? 16 : '16px 16px 0', background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))', borderRadius: 8, minHeight: 60, border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
                               {typeLogsLoading ? (
                                 <div style={{ textAlign: 'center', padding: '12px 0' }}><Spin size="small" /></div>
                               ) : typeLogs.length === 0 ? (
                                 <Typography.Text type="secondary">{t('users.no_type_change_logs', '暂无用户类型变更记录')}</Typography.Text>
                               ) : (
                                 <div style={{ maxHeight: 300, overflowY: 'auto' }}>
                                   <Timeline
                                     items={typeLogs.map((log: any) => {
                                       const oldMeta = USER_TYPE_META[log.old_type];
                                       const newMeta = USER_TYPE_META[log.new_type];
                                       const isSystem = log.source === 'system';
                                       return {
                                         color: isSystem ? 'gray' : 'blue',
                                         children: (
                                           <div style={{ paddingBottom: 4 }}>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {formatApiDateTime(log.created_at)}
                                               </Text>
                                               <Tag color={isSystem ? 'default' : 'blue'} style={{ fontSize: 11, margin: 0 }}>
                                                 {isSystem ? t('users.source_system_auto', '系统自动') : t('users.source_admin', '管理员')}
                                               </Tag>
                                             </div>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                               <Tag color={oldMeta?.color || 'default'} style={{ fontSize: 12, margin: 0 }}>
                                                 {oldMeta?.label || log.old_type_name || log.old_type || '—'}
                                               </Tag>
                                               <Text style={{ fontSize: 12 }}>→</Text>
                                               <Tag color={newMeta?.color || 'success'} style={{ fontSize: 12, margin: 0 }}>
                                                 {newMeta?.label || log.new_type_name || log.new_type || '—'}
                                               </Tag>
                                             </div>
                                             <div style={{ marginTop: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {t('users.operator_prefix', '操作人：')}{log.operator || t('users.ipbot_unknown', '未知')}
                                                 {log.remark ? `  ·  ${log.remark}` : ''}
                                               </Text>
                                             </div>
                                           </div>
                                         ),
                                       };
                                     })}
                                   />
                                 </div>
                               )}
                             </div>
                           </div>
                         )}
                         {/* 等级变更记录（仅非管理员页面显示） */}
                         {!isAdminPage && (
                           <div>
                             <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 8 }}>{t('users.level_change_logs_label', '等级变更记录:')}</Typography.Text>
                             <div style={{ padding: '16px 16px 0', background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))', borderRadius: 8, minHeight: 60, border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
                               {levelLogsLoading ? (
                                 <div style={{ textAlign: 'center', padding: '12px 0' }}><Spin size="small" /></div>
                               ) : levelLogs.length === 0 ? (
                                 <Typography.Text type="secondary">{t('users.no_level_change_logs', '暂无等级变更记录')}</Typography.Text>
                               ) : (
                                 <div style={{ maxHeight: 300, overflowY: 'auto' }}>
                                   <Timeline
                                     items={levelLogs.map((log: any) => {
                                       const sourceMap: Record<string, { label: string; color: string }> = {
                                         admin: { label: t('users.source_admin', '管理员'), color: 'blue' },
                                         marketing: { label: t('users.source_marketing_lead', '推广负责人'), color: 'purple' },
                                         recharge: { label: t('users.source_recharge_upgrade', '充值直升'), color: 'gold' },
                                         coupon: { label: t('users.source_coupon_member', '卡券会员'), color: 'cyan' },
                                         system: { label: t('users.source_system_auto', '系统自动'), color: 'default' },
                                       };
                                       const src = sourceMap[log.source] || { label: log.source, color: 'default' };
                                       return {
                                         color:
                                           src.color === 'blue'
                                             ? 'blue'
                                             : src.color === 'purple'
                                               ? 'purple'
                                               : src.color === 'gold'
                                                 ? 'orange'
                                                 : src.color === 'cyan'
                                                   ? 'green'
                                                   : 'gray',
                                         children: (
                                           <div style={{ paddingBottom: 4 }}>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {formatApiDateTime(log.created_at)}
                                               </Text>
                                               <Tag color={src.color} style={{ fontSize: 11, margin: 0 }}>
                                                 {src.label}
                                               </Tag>
                                             </div>
                                             <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                               <Tag color="default" style={{ fontSize: 12, margin: 0 }}>
                                                 {log.old_level_name || log.old_level || '—'}
                                               </Tag>
                                               <Text style={{ fontSize: 12 }}>→</Text>
                                               <Tag color="success" style={{ fontSize: 12, margin: 0 }}>
                                                 {log.new_level_name || log.new_level || '—'}
                                               </Tag>
                                             </div>
                                             <div style={{ marginTop: 4 }}>
                                               <Text type="secondary" style={{ fontSize: 12 }}>
                                                 {t('users.operator_prefix', '操作人：')}{log.operator || t('users.ipbot_unknown', '未知')}
                                                 {log.remark ? `  ·  ${log.remark}` : ''}
                                               </Text>
                                             </div>
                                           </div>
                                         ),
                                       };
                                     })}
                                   />
                                 </div>
                               )}
                             </div>
                           </div>
                         )}
                       </div>
                     )
                   },
                  {
                    key: '3',
                    label: t('users.tab_account_binding', '账号绑定'),
                    forceRender: true,
                    children: (() => {
                      const savedEmail = isRealEmail(editingUser.email) ? editingUser.email!.trim() : '';
                      const savedMobile = (editingUser.mobile || '').trim();
                      const savedWechatId = (editingUser.wechat_id || '').trim();
                      const liveEmail = (watchedEmail !== undefined ? String(watchedEmail || '') : savedEmail).trim();
                      const liveMobile = (watchedMobile !== undefined ? String(watchedMobile || '') : savedMobile).trim();
                      const liveWechatId = (watchedWechatId !== undefined ? String(watchedWechatId || '') : savedWechatId).trim();
                      const wechatNick = editingUser.wechat_name && liveWechatId && liveWechatId === savedWechatId && editingUser.wechat_name !== liveWechatId
                        ? editingUser.wechat_name
                        : null;
                      return (
                        <div style={{ display: 'flex', flexDirection: 'column', gap: 10, marginTop: 8 }}>
                          {[{
                            label: t('users.bind_email_badge', '📧 邮箱'),
                            bound: !!savedEmail,
                            dirty: liveEmail !== savedEmail,
                            isEmail: true,
                          }, {
                            label: t('users.bind_mobile_badge', '📱 手机号'),
                            bound: !!savedMobile,
                            dirty: liveMobile !== savedMobile,
                            isMobile: true,
                          }, {
                            label: '🔵 Google',
                            bound: !!editingUser.google_id,
                            dirty: false,
                            value: editingUser.google_name || editingUser.google_id || null,
                          }, {
                            label: t('users.bind_wechat_badge', '💬 微信'),
                            bound: !!savedWechatId,
                            dirty: liveWechatId !== savedWechatId,
                            isWechat: true,
                          }].map(item => (
                            <div key={item.label} style={{ display: 'flex', alignItems: 'flex-start', gap: 12, padding: '10px 14px', borderRadius: 8, background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))', border: '1px solid var(--ant-color-border-secondary, #f0f0f0)' }}>
                              <div style={{ width: 88, height: 32, display: 'flex', alignItems: 'center', flexShrink: 0 }}>
                                <Typography.Text strong>{item.label}</Typography.Text>
                              </div>
                              <div style={{ flex: 1, minWidth: 0 }}>
                                {item.isEmail ? (
                                  <Form.Item name="email" rules={[{ type: 'email' }]} style={{ marginBottom: 0 }}>
                                    <Input placeholder={t('users.email', '邮箱')} allowClear />
                                  </Form.Item>
                                ) : item.isMobile ? (
                                  <Form.Item name="mobile" style={{ marginBottom: 0 }}>
                                    <Input placeholder={t('users.mobile', '手机号')} allowClear />
                                  </Form.Item>
                                ) : item.isWechat ? (
                                  <Form.Item name="wechat_id" style={{ marginBottom: 0 }}>
                                    <Input
                                      placeholder={t('users.wechat_openid_placeholder', '微信 OpenID / UnionID')}
                                      allowClear
                                      suffix={wechatNick ? <Typography.Text type="secondary" style={{ fontSize: 12 }}>{wechatNick}</Typography.Text> : undefined}
                                    />
                                  </Form.Item>
                                ) : (
                                  <div style={{ height: 32, display: 'flex', alignItems: 'center' }}>
                                    {item.bound && item.value ? <Typography.Text type="secondary" style={{ fontSize: 13 }}>{item.value}</Typography.Text> : null}
                                  </div>
                                )}
                              </div>
                              <div style={{ height: 32, display: 'flex', alignItems: 'center', flexShrink: 0 }}>
                                <Tag color={item.dirty ? 'warning' : item.bound ? 'success' : 'default'} style={{ margin: 0 }}>
                                  {item.dirty ? t('users.bind_pending_save', '待保存') : item.bound ? t('users.bind_bound', '已绑定') : t('users.bind_unbound', '未绑定')}
                                </Tag>
                              </div>
                            </div>
                          ))}
                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 12,
                              padding: '10px 14px',
                              borderRadius: 8,
                              background: 'var(--ant-color-fill-quaternary, rgba(0,0,0,0.02))',
                              border: '1px solid var(--ant-color-border-secondary, #f0f0f0)',
                            }}
                          >
                            <div style={{ width: 88, height: 32, display: 'flex', alignItems: 'center', flexShrink: 0 }}>
                              <Typography.Text strong>{t('users.bind_2fa_badge', '🛡️ 2FA 验证')}</Typography.Text>
                            </div>
                            <div style={{ flex: 1, minWidth: 0, display: 'flex', alignItems: 'center' }}>
                              <Typography.Text type="secondary" style={{ fontSize: 13 }}>
                                {editingUser.totp_enabled === 1
                                  ? t('users.totp_enabled_desc', '已开启 TOTP 两步验证（若用户遗失手机或无法获取动态码，管理员可在此强制解绑）')
                                  : editingUser.totp_enabled === 2
                                    ? t('users.totp_paused_desc', '已绑定 TOTP 验证器（当前处于暂停停用状态，管理员可在此强制解绑清空密钥）')
                                    : t('users.totp_unbound_desc', '未绑定两步验证')}
                              </Typography.Text>
                            </div>
                            <div style={{ height: 32, display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                              {canEdit && (editingUser.totp_enabled ?? 0) > 0 && (
                                <Popconfirm
                                  title={t('users.confirm_unbind_2fa_title', '确认解绑 {{username}} (UID: {{uid}}) 的两步验证？', { username: editingUser.username, uid: editingUser.uid })}
                                  description={t('users.confirm_unbind_2fa_desc', '解绑后该用户的 TOTP 密钥与恢复代码将被彻底清空，恢复为未绑定状态，登录不再拦截 2FA。')}
                                  onConfirm={() => handleResetUserTotp(editingUser)}
                                  okText={t('users.confirm_unbind_btn', '确认解绑')}
                                  cancelText={t('common.cancel', '取消')}
                                >
                                  <Button size="small" danger>
                                    {t('users.btn_unbind_2fa', '解绑 2FA')}
                                  </Button>
                                </Popconfirm>
                              )}
                              <Tag
                                color={
                                  editingUser.totp_enabled === 1
                                    ? 'success'
                                    : editingUser.totp_enabled === 2
                                      ? 'warning'
                                      : 'default'
                                }
                                style={{ margin: 0 }}
                              >
                                {editingUser.totp_enabled === 1
                                  ? t('common.enabled', '已启用')
                                  : editingUser.totp_enabled === 2
                                    ? t('users.totp_status_paused', '已停用')
                                    : t('users.bind_unbound', '未绑定')}
                              </Tag>
                            </div>
                          </div>
                        </div>
                      );
                    })()
                  },
                  {
                    key: '9',
                    label: t('users.tab_user_team', '用户团队'),
                    forceRender: true,
                    children: (
                      <UserTeamPanel userId={editingUser?.id} form={form} readOnly={!canEdit} />
                    ),
                  }] : []),
                  // ── 支付设置 Tab（仅非管理员页面显示） ──
                  ...(!isAdminPage ? [{
                    key: '5',
                    label: t('users.tab_payment_settings', '支付设置'),
                    children: (
                      <div style={{ marginTop: 8 }}>
                        <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 16, fontSize: 13 }}>
                          {t('users.payment_settings_desc', '控制该用户是否可使用在线充值功能。关闭后，用户端「我的钱包」将不显示在线充值按钮，且无法发起任何支付请求。')}
                        </Typography.Text>
                        <div style={{ padding: '16px 20px', background: _isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8, border: _isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.1)' }}>
                          <Form.Item
                            name="pay_enabled"
                            label={t('users.online_pay_label', '在线支付')}
                            initialValue={1}
                            style={{ marginBottom: 0 }}
                            extra={t('users.online_pay_extra', '开启后用户可在「我的钱包」使用在线充值功能（支付宝、微信、Stripe、加密货币等）')}
                          >
                            <Radio.Group buttonStyle="solid" optionType="button">
                              <Radio value={1}>{t('users.pay_allow', '✅ 允许支付')}</Radio>
                              <Radio value={0}>{t('users.pay_forbid', '🚫 禁止支付')}</Radio>
                            </Radio.Group>
                          </Form.Item>
                        </div>
                      </div>
                    )
                  }] : []),
                  // ── 模型折扣 Tab（仅编辑模式 + 非管理员页面） ──
                  ...((editingUser && !isAdminPage) ? [{
                    key: '4',
                    label: t('users.tab_model_discount', '模型折扣'),
                    children: (
                      <div style={{ marginTop: 8 }}>
                        <Typography.Text type="secondary" style={{ display: 'block', marginBottom: 16, fontSize: 13 }}>
                          {t('users.model_discount_desc', '为该用户针对特定模型设置单独折扣。系统在用户等级已勾选的折扣项（用户等级折扣、用户模型折扣、模型全站折扣、上游渠道倍率）中匹配最低值，并与模型折扣限价匹配确保不低于限价（低于限价则按模型限价执行）。')}
                        </Typography.Text>
                        <Row gutter={24}>
                          {/* 左侧：已选模型及折扣设置 */}
                          <Col xs={24} md={canEdit ? 10 : 24}>
                            <div style={{ padding: 16, background: _isLight ? '#f9fafb' : 'rgba(255,255,255,0.04)', borderRadius: 8, minHeight: 300 }}>
                              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                                <Text strong>{t('users.selected_model_discounts', '已选模型折扣 ({{count}})', { count: discountMids.length })}</Text>
                              </div>
                              {discountMids.length === 0 ? (
                                <Text type="secondary" style={{ fontSize: 13 }}>
                                  {canEdit
                                    ? t('users.select_model_from_right_hint', '从右侧选择模型后设置折扣')
                                    : t('users.no_model_discounts_readonly', '暂无专属模型折扣')}
                                </Text>
                              ) : (
                                <div style={{ display: 'flex', flexDirection: 'column', gap: 8, maxHeight: 500, overflowY: 'auto' }}>
                                  {discountMids.map(mid => {
                                    const match = availableModels.find((m: any) => m.mid === mid);
                                    const archived = match ? undefined : unlistedByKey.get(String(mid));
                                    const model = match || archived;
                                    const delisted = !match;
                                    const cfg = discountMap[mid] || { discount: undefined, use_resolution: false, resolution_discounts: {}, end_at: '' };
                                    const br = model?.billing_rule_id != null ? billingRuleById.get(Number(model.billing_rule_id)) : null;
                                    const isSeedance2 = br?.billing_rule === 'seedance2.0';
                                    const modelResDiscountActive = isSeedance2 && isModelResolutionDiscountActive(model, siteOperationTz);
                                    const savedResKeys = sortResolutionKeys(Object.keys(cfg.resolution_discounts || {}));
                                    const hasLegacySavedRes = !!cfg.use_resolution && savedResKeys.length > 0;
                                    const canShowResToggle = modelResDiscountActive || hasLegacySavedRes;
                                    const sd2Resolutions = modelResDiscountActive
                                      ? sortResolutionKeys(Array.from(new Set([...getSeedance2Resolutions(br), ...savedResKeys])))
                                      : savedResKeys;
                                    const useResolutionMode = !!cfg.use_resolution && canShowResToggle;
                                    const discount = cfg.discount;
                                    const isChatCacheRead = !isSeedance2 && Boolean(
                                      (!model?.type_name || String(model.type_name).includes('聊天'))
                                      && billingRuleHasCacheRead(br),
                                    );
                                    const hasSavedCacheRead = cfg.cache_read_discount != null && Number(cfg.cache_read_discount) > 0;
                                    const canShowCacheRead = !useResolutionMode && (isChatCacheRead || hasSavedCacheRead);
                                    const cacheReadEnabled = Boolean(cfg.use_cache_read);
                                    const cacheReadDiscount = cfg.cache_read_discount;
                                    const hasEnd = !!cfg.end_at;
                                    const expired = hasEnd && isUserDiscountExpired(cfg.end_at, siteOperationTz);
                                    const siteDiscount = getModelEffectiveSiteFloor(model, undefined, siteOperationTz);
                                    const cacheReadSiteFloor: number | null = model?.site_discount_enabled === 1
                                      ? (model.cache_read_site_discount_enabled === 1
                                        ? (Number(model.cache_read_site_discount) > 0 ? Number(model.cache_read_site_discount) : 1.0)
                                        : siteDiscount)
                                      : null;
                                    const cacheReadFloorMin = cacheReadSiteFloor !== null && cacheReadSiteFloor > 0 ? cacheReadSiteFloor : 0.001;
                                    const belowCacheReadFloor = Boolean(
                                      cacheReadEnabled
                                      && cacheReadSiteFloor !== null
                                      && cacheReadSiteFloor > 0
                                      && cacheReadDiscount != null
                                      && cacheReadDiscount < cacheReadSiteFloor - 1e-6,
                                    );
                                    const resFloorEntries = modelResDiscountActive && model?.site_discount_enabled === 1
                                      ? sd2Resolutions.map((rk) => [rk, getModelEffectiveSiteFloor(model, rk, siteOperationTz)] as const)
                                      : [];
                                    const hasDistinctResFloors = resFloorEntries.length > 1
                                      && new Set(resFloorEntries.map(([, f]) => f)).size > 1;
                                    const singleFloorMin = resFloorEntries.length > 0
                                      ? (() => {
                                        const nums = resFloorEntries.map(([, f]) => f).filter((f): f is number => f !== null);
                                        if (nums.length === 0) return 0.001;
                                        const minF = Math.min(...nums);
                                        return minF > 0 ? minF : 0.001;
                                      })()
                                      : (siteDiscount !== null && siteDiscount > 0 ? siteDiscount : 0.001);
                                    const formatFloorTagText = (floorVal: number) => (
                                      floorVal === 0
                                        ? `${t('models.limited_site_addon', '限价')} ${t('rate_display.free', '免费')}`
                                        : t('users.site_floor_rate_prefix', '限价 {{rate}}x', { rate: floorVal })
                                    );
                                    const shownMid = model?.mid || mid;
                                    const updateCfg = (patch: Partial<UserModelDiscountConfig>) => {
                                      setDiscountMap(prev => ({
                                        ...prev,
                                        [mid]: { ...(prev[mid] || {}), ...patch },
                                      }));
                                    };
                                    const mutedTagStyle: React.CSSProperties = {
                                      borderRadius: 4,
                                      margin: 0,
                                      padding: '0 4px',
                                      fontSize: 10,
                                      lineHeight: '18px',
                                      marginLeft: 6,
                                      background: _isLight ? '#f4f4f5' : '#27272a',
                                      color: _isLight ? '#71717a' : '#a1a1aa',
                                      border: `1px solid ${_isLight ? '#e4e4e7' : '#3f3f46'}`,
                                    };
                                    return (
                                      <div key={mid} style={{ padding: '10px 12px', background: _isLight ? '#fff' : 'rgba(255,255,255,0.06)', borderRadius: 6, border: _isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.1)' }}>
                                        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                                          <div style={{ flex: 1, minWidth: 0 }}>
                                            <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 4, fontWeight: 500, fontSize: 13, color: delisted ? 'var(--text-secondary)' : undefined }}>
                                              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', maxWidth: '100%' }}>
                                                {model ? (model.name || model.model_id || mid) : mid}
                                                {model?.remark && <span style={{ color: 'var(--text-secondary)', fontWeight: 'normal', marginLeft: 4, fontSize: 11 }}>({model.remark})</span>}
                                              </span>
                                              {isSeedance2 && (
                                                <Tag color="purple" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                  Seedance 2
                                                </Tag>
                                              )}
                                              {expired && (
                                                <Tag color="error" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                  {t('users.discount_expired_tag', '已过期')}
                                                </Tag>
                                              )}
                                              {delisted && <Tag style={mutedTagStyle}>{t('users.model_delisted', '已下架')}</Tag>}
                                              {match && match.is_active === 0 && <Tag style={mutedTagStyle}>{t('common.disabled', '已禁用')}</Tag>}
                                            </div>
                                            <div style={{ fontSize: 11, color: 'var(--text-secondary)' }}>{model?.model_id ? `${model.model_id} · ` : ''}MID: {shownMid}</div>
                                          </div>
                                          {canEdit && (
                                            <Button
                                              type="text"
                                              size="small"
                                              icon={<CloseOutlined style={{ fontSize: 10 }} />}
                                              style={{ width: 20, height: 20, minWidth: 20, color: 'var(--text-secondary)' }}
                                              onClick={() => {
                                                setDiscountMids(prev => prev.filter(id => id !== mid));
                                                setDiscountMap(prev => { const n = { ...prev }; delete n[mid]; return n; });
                                              }}
                                            />
                                          )}
                                        </div>

                                        {canShowResToggle && (
                                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 6, marginBottom: 8 }}>
                                            <Radio.Group
                                              size="small"
                                              buttonStyle="solid"
                                              disabled={!canEdit}
                                              value={useResolutionMode ? 'resolution' : 'single'}
                                              onChange={(e) => {
                                                const nextRes = e.target.value === 'resolution';
                                                if (nextRes && !modelResDiscountActive) return;
                                                updateCfg({
                                                  use_resolution: nextRes,
                                                  ...(nextRes && Object.keys(cfg.resolution_discounts || {}).length === 0 && cfg.discount != null
                                                    ? {
                                                      resolution_discounts: Object.fromEntries(
                                                        sd2Resolutions.map((rk) => {
                                                          const rf = getModelEffectiveSiteFloor(model, rk, siteOperationTz);
                                                          const seeded = rf !== null && rf > 0 ? Math.max(cfg.discount as number, rf) : (cfg.discount as number);
                                                          return [rk, seeded];
                                                        }),
                                                      ),
                                                    }
                                                    : {}),
                                                });
                                              }}
                                            >
                                              <Radio.Button value="single">{t('users.discount_mode_single', '统一折扣')}</Radio.Button>
                                              <Radio.Button value="resolution" disabled={!canEdit || !modelResDiscountActive}>
                                                {t('users.discount_mode_resolution', '按分辨率设置')}
                                              </Radio.Button>
                                            </Radio.Group>
                                            {!useResolutionMode && siteDiscount !== null && (
                                              <Tag color="orange" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                {hasDistinctResFloors
                                                  ? `${t('models.limited_site_addon', '限价')} ${resFloorEntries.filter(([, f]) => f !== null).map(([rk, f]) => `${rk}:${f === 0 ? t('rate_display.free', '免费') : `${f}x`}`).join(' / ')}`
                                                  : formatFloorTagText(siteDiscount)}
                                              </Tag>
                                            )}
                                          </div>
                                        )}

                                        {useResolutionMode ? (
                                          <div>
                                            <Row gutter={[8, 6]}>
                                              {sd2Resolutions.map((resKey) => {
                                                const resVal = cfg.resolution_discounts?.[resKey];
                                                const resFloor = getModelEffectiveSiteFloor(model, resKey, siteOperationTz);
                                                const resMinRate = resFloor !== null && resFloor > 0 ? resFloor : 0.001;
                                                const belowResFloor = resFloor !== null && resFloor > 0 && resVal != null && resVal < resFloor - 1e-6;
                                                return (
                                                  <Col xs={24} sm={12} key={resKey}>
                                                    <InputNumber
                                                      size="small"
                                                      min={resMinRate}
                                                      max={2}
                                                      step={0.1}
                                                      precision={3}
                                                      disabled={!canEdit || !modelResDiscountActive}
                                                      status={belowResFloor ? 'warning' : undefined}
                                                      value={resVal ?? undefined}
                                                      onChange={(val) => {
                                                        const nextResMap = { ...(cfg.resolution_discounts || {}) };
                                                        if (val != null && val > 0) {
                                                          nextResMap[resKey] = val;
                                                        } else {
                                                          delete nextResMap[resKey];
                                                        }
                                                        updateCfg({ use_resolution: true, resolution_discounts: nextResMap });
                                                      }}
                                                      style={{ width: '100%' }}
                                                      placeholder={t('users.discount_rate_placeholder', '留空不设')}
                                                      addonBefore={resKey}
                                                      addonAfter="x"
                                                    />
                                                    {resFloor !== null && (
                                                      <div style={{ fontSize: 10.5, marginTop: 2, color: belowResFloor ? '#fa8c16' : 'var(--text-secondary)' }}>
                                                        {belowResFloor
                                                          ? t('users.res_below_floor_hint', {
                                                            rate: resFloor,
                                                            defaultValue: `低于限价 ${resFloor}x（按 ${resFloor}x 保底）`,
                                                          })
                                                          : formatFloorTagText(resFloor)}
                                                      </div>
                                                    )}
                                                  </Col>
                                                );
                                              })}
                                            </Row>
                                            <Text type={modelResDiscountActive ? 'secondary' : 'warning'} style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                                              {modelResDiscountActive
                                                ? t('users.sd2_resolution_discount_hint', '按 Seedance 2 分辨率分别设置专属折扣；留空的分辨率不启用专属折扣。')
                                                : t('users.sd2_resolution_disabled_hint', '该模型当前未开启按分辨率折扣，无法修改按分辨率配置，请切换为「统一折扣」。')}
                                            </Text>
                                          </div>
                                        ) : (
                                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                                            <InputNumber
                                              size="small"
                                              min={singleFloorMin}
                                              max={2}
                                              step={0.1}
                                              precision={3}
                                              disabled={!canEdit}
                                              value={discount ?? undefined}
                                              onChange={(val) => updateCfg({ discount: val && val > 0 ? val : null })}
                                              style={{ width: 105 }}
                                              placeholder={t('users.discount_rate_placeholder', '折扣倍率')}
                                              addonAfter="x"
                                            />
                                            <Text type="secondary" style={{ fontSize: 11 }}>
                                              {discount != null ? `${Number((discount * 100).toFixed(1))}%` : t('common.not_set', '未设置')}
                                            </Text>
                                            {!canShowResToggle && siteDiscount !== null && (
                                              <Tag color="orange" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                {formatFloorTagText(siteDiscount)}
                                              </Tag>
                                            )}
                                          </div>
                                        )}

                                        {/* 聊天模型缓存读取单独折扣配置 */}
                                        {canShowCacheRead && (
                                          <div style={{
                                            marginTop: 8,
                                            paddingTop: 8,
                                            borderTop: _isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.1)',
                                          }}>
                                            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 6, marginBottom: cacheReadEnabled ? 6 : 0 }}>
                                              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                                                <Text type="secondary" style={{ fontSize: 11.5 }}>
                                                  {t('users.cache_read_discount_label', '缓存读取折扣')}
                                                </Text>
                                                <Tag color={cacheReadEnabled ? 'cyan' : 'default'} variant="filled" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                  {cacheReadEnabled
                                                    ? t('models.cache_read_custom_tag', '单独设置')
                                                    : t('users.cache_read_follow_tag', '跟随上方折扣')}
                                                </Tag>
                                              </div>
                                              <Switch
                                                size="small"
                                                checked={cacheReadEnabled}
                                                disabled={!canEdit || (!isChatCacheRead && !cacheReadEnabled)}
                                                checkedChildren={t('redemptions.switch_on', '开启')}
                                                unCheckedChildren={t('redemptions.switch_off', '关闭')}
                                                onChange={(checked) => {
                                                  if (checked) {
                                                    const modelCacheGlobal = model?.global_discount_enabled === 1
                                                      ? (model.cache_read_global_discount_enabled === 1 && Number(model.cache_read_global_discount) > 0
                                                        ? Number(model.cache_read_global_discount)
                                                        : (Number(model.global_discount) > 0 ? Number(model.global_discount) : null))
                                                      : null;
                                                    const baseSeed = discount != null && discount > 0
                                                      ? discount
                                                      : (modelCacheGlobal ?? (cacheReadSiteFloor !== null && cacheReadSiteFloor > 0 ? cacheReadSiteFloor : 1.0));
                                                    const seeded = cacheReadSiteFloor !== null && cacheReadSiteFloor > 0
                                                      ? Math.max(baseSeed, cacheReadSiteFloor)
                                                      : baseSeed;
                                                    updateCfg({ use_cache_read: true, cache_read_discount: seeded });
                                                  } else {
                                                    updateCfg({ use_cache_read: false, cache_read_discount: null });
                                                  }
                                                }}
                                              />
                                            </div>
                                            {cacheReadEnabled ? (
                                              <div>
                                                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                                                  <InputNumber
                                                    size="small"
                                                    min={cacheReadFloorMin}
                                                    max={Math.max(2, cacheReadFloorMin)}
                                                    step={0.1}
                                                    precision={3}
                                                    disabled={!canEdit || !isChatCacheRead}
                                                    status={belowCacheReadFloor ? 'warning' : undefined}
                                                    value={cacheReadDiscount ?? undefined}
                                                    onChange={(val) => updateCfg({ use_cache_read: true, cache_read_discount: val && val > 0 ? val : null })}
                                                    style={{ width: 105 }}
                                                    placeholder={t('users.discount_rate_placeholder', '折扣倍率')}
                                                    addonAfter="x"
                                                  />
                                                  <Text type="secondary" style={{ fontSize: 11 }}>
                                                    {cacheReadDiscount != null ? `${Number((cacheReadDiscount * 100).toFixed(1))}%` : t('common.not_set', '未设置')}
                                                  </Text>
                                                  {cacheReadSiteFloor !== null && (
                                                    <Tag color="orange" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                                                      {t('users.cache_read_floor_tag', {
                                                        rate: cacheReadSiteFloor,
                                                        defaultValue: `读缓限价 ${cacheReadSiteFloor}x`,
                                                      })}
                                                    </Tag>
                                                  )}
                                                </div>
                                                {belowCacheReadFloor && cacheReadSiteFloor !== null && (
                                                  <div style={{ fontSize: 10.5, marginTop: 3, color: '#fa8c16' }}>
                                                    {t('users.cache_read_below_floor_hint', {
                                                      rate: cacheReadSiteFloor,
                                                      defaultValue: `低于读缓限价 ${cacheReadSiteFloor}x（按 ${cacheReadSiteFloor}x 保底）`,
                                                    })}
                                                  </div>
                                                )}
                                                {!isChatCacheRead && (
                                                  <Text type="warning" style={{ fontSize: 11, display: 'block', marginTop: 4 }}>
                                                    {t('users.cache_read_disabled_hint', '该模型当前不含缓存读取计费项，无法修改缓存读取折扣，可关闭开关清除。')}
                                                  </Text>
                                                )}
                                              </div>
                                            ) : (
                                              <Text type="secondary" style={{ fontSize: 10.5, display: 'block', marginTop: 2 }}>
                                                {t('users.cache_read_follow_hint', '默认跟随上方模型折扣，单独开启后可针对缓存读取单独设置倍率')}
                                              </Text>
                                            )}
                                          </div>
                                        )}

                                        {/* 折扣有效期与快捷到期选择 */}
                                        <div style={{
                                          marginTop: 8,
                                          paddingTop: 8,
                                          borderTop: _isLight ? '1px dashed rgba(0,0,0,0.08)' : '1px dashed rgba(255,255,255,0.1)',
                                        }}>
                                            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 6, marginBottom: hasEnd ? 6 : 0 }}>
                                              <Text type="secondary" style={{ fontSize: 11.5 }}>{t('users.discount_validity_label', '折扣有效期')}</Text>
                                              <Radio.Group
                                                size="small"
                                                buttonStyle="solid"
                                                disabled={!canEdit}
                                                value={hasEnd ? 'timed' : 'permanent'}
                                                onChange={(e) => {
                                                  if (e.target.value === 'permanent') {
                                                    updateCfg({ end_at: '' });
                                                  } else {
                                                    updateCfg({ end_at: cfg.end_at || computeQuickExpiryWallTime(siteOperationTz, '7d') });
                                                  }
                                                }}
                                              >
                                                <Radio.Button value="permanent">{t('redemptions.permanent', '长期有效')}</Radio.Button>
                                                <Radio.Button value="timed">{t('users.discount_set_expiry', '设置到期时间')}</Radio.Button>
                                              </Radio.Group>
                                            </div>
                                            {hasEnd && (
                                              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                                                {canEdit && (
                                                  <div style={{ display: 'flex', alignItems: 'center', gap: 4, flexWrap: 'wrap' }}>
                                                    {QUICK_EXPIRY_PRESETS.map((preset) => (
                                                      <Button
                                                        key={preset.key}
                                                        size="small"
                                                        type="default"
                                                        style={{ fontSize: 11, padding: '0 7px', height: 22 }}
                                                        onClick={() => updateCfg({ end_at: computeQuickExpiryWallTime(siteOperationTz, preset.key) })}
                                                      >
                                                        {t(preset.labelKey, preset.defaultLabel)}
                                                      </Button>
                                                    ))}
                                                  </div>
                                                )}
                                                <DatePicker
                                                  size="small"
                                                  disabled={!canEdit}
                                                  {...buildUserDiscountEndPickerProps(siteOperationTz, (next) => updateCfg({ end_at: next }))}
                                                  value={cfg.end_at ? dayjs(cfg.end_at) : null}
                                                  placeholder={t('users.discount_expiry_placeholder', '选择折扣到期时间')}
                                                  style={{ width: '100%' }}
                                                  needConfirm={false}
                                                />
                                                <Text type="secondary" style={{ fontSize: 10.5 }}>
                                                  {t('users.discount_expiry_tz_hint', {
                                                    tz: siteOperationTz,
                                                    defaultValue: `按站点时区 (${siteOperationTz}) 判定，到期后自动失效`,
                                                  })}
                                                </Text>
                                              </div>
                                            )}
                                          </div>
                                        </div>
                                      );
                                    })}
                                  </div>
                                )}
                              </div>
                            </Col>
                            {/* 右侧：ModelSelector 选择模型 */}
                            {canEdit && (
                              <Col xs={24} md={14}>
                                <div style={{ padding: 16, background: _isLight ? '#fff' : 'rgba(255,255,255,0.02)', border: _isLight ? '1px solid #e5e4e7' : '1px solid rgba(255,255,255,0.08)', borderRadius: 8 }}>
                                  <ModelSelector
                                    selectedMids={discountMids}
                                    onSelectionChange={(mids) => {
                                      setDiscountMids(mids);
                                    }}
                                    onModelsLoaded={(models) => setAvailableModels(models)}
                                    allowDuplicateModelId={true}
                                    isLightTheme={_isLight}
                                    title={t('users.select_model_title', '选择模型')}
                                  />
                                </div>
                              </Col>
                            )}
                          </Row>
                        </div>
                      )
                    }] : []),
                    // ── 用户实名 Tab（仅编辑普通用户） ──
                    ...((editingUser && !isAdminPage) ? [{
                      key: '6',
                      label: (
                        <span>
                          {t('users.tab_user_kyc', '用户实名')}
                          {kycCount > 0 ? (
                            <Tag color="blue" style={{ marginLeft: screens.xs ? 4 : 8, fontSize: screens.xs ? 10 : 12, padding: screens.xs ? '0 4px' : undefined }}>
                              {screens.xs ? `${kycCount}` : t('users.kyc_count_tag', '{{count}} 条实名', { count: kycCount })}
                            </Tag>
                          ) : null}
                        </span>
                      ),
                      children: (
                        <UserKycListManager
                          userId={editingUser.uid || editingUser.id}
                          username={editingUser.username}
                          readOnly={!canEdit}
                          onKycCountChange={(cnt) => setKycCount(cnt)}
                        />
                      ),
                    }] : []),
                    ...(editingUser && !isAdminPage ? [{
                      key: '8',
                      label: t('redemptions.ucp_tab_title'),
                      children: (
                        <UserCouponPanel userId={editingUser.uid || editingUser.id} readOnly={!canEdit} />
                      ),
                    }] : [])
                  ]}
                />

                <div style={{ marginTop: 24, display: 'flex', gap: 12, flexWrap: 'wrap' }}>
                  {canEdit ? (
                    <>
                      {editingUser ? (
                        <>
                          <Button
                            type="primary"
                            loading={saveMode === 'stay'}
                            disabled={saveMode === 'exit'}
                            onClick={() => {
                              saveIntentRef.current = 'stay';
                              form.submit();
                            }}
                            style={screens.xs ? { flex: 1 } : undefined}
                          >
                            {t('users.save_update', '保存更新')}
                          </Button>
                          <Button
                            loading={saveMode === 'exit'}
                            disabled={saveMode === 'stay'}
                            onClick={() => {
                              saveIntentRef.current = 'exit';
                              form.submit();
                            }}
                            style={screens.xs ? { flex: 1 } : undefined}
                          >
                            {t('users.save_and_exit', '保存退出')}
                          </Button>
                        </>
                      ) : (
                        <Button
                          type="primary"
                          loading={saveLoading}
                          onClick={() => form.submit()}
                          style={screens.xs ? { flex: 1 } : undefined}
                        >
                          {t('common.save', '保存')}
                        </Button>
                      )}
                      <Button
                        disabled={saveLoading}
                        onClick={handleBackToList}
                        style={screens.xs ? { flex: 1 } : undefined}
                      >
                        {t('common.cancel', '取消')}
                      </Button>
                    </>
                  ) : (
                    <Button
                      onClick={handleBackToList}
                      style={screens.xs ? { flex: 1 } : undefined}
                    >
                      {t('common.back', '返回')}
                    </Button>
                  )}
                </div>
            </Form>
          </div>
          )}
        </div>
      )}

      <Modal
        title={t('users.edit_bind_limit_title', '修改{{kind}}绑定上限', {
          kind: contactFilter?.kind === 'email'
            ? t('users.email', '邮箱')
            : contactFilter?.kind === 'mobile'
              ? t('users.mobile', '手机号')
              : t('users.wechat', '微信'),
        })}
        open={limitModalOpen}
        onCancel={() => setLimitModalOpen(false)}
        onOk={saveContactLimit}
        confirmLoading={limitSaving}
        okText={t('common.save', '保存')}
        cancelText={t('common.cancel', '取消')}
      >
        <Space vertical size="middle" className="w-full">
          <Text type="secondary">
            {contactFilter?.value}
            {contactBind ? t('users.currently_bound_count', '，当前已绑定 {{count}} 个账号', { count: contactBind.bound_count }) : ''}
          </Text>
          <InputNumber
            min={Math.max(1, contactBind?.bound_count ?? 1)}
            max={99}
            precision={0}
            value={limitDraft}
            onChange={(v) => setLimitDraft(Number(v) || 1)}
            style={{ width: 160 }}
          />
          {contactBind?.is_override && (
            <Button onClick={resetContactLimit} loading={limitSaving}>
              {t('users.restore_site_default_limit', '恢复站点默认（{{limit}}）', { limit: contactBind.default_limit })}
            </Button>
          )}
        </Space>
      </Modal>

      <Modal
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <WalletOutlined style={{ color: '#1677ff' }} />
            <span>{t('users.recharge')}</span>
          </div>
        }
        open={isRechargeModalVisible}
        onCancel={() => setIsRechargeModalVisible(false)}
        onOk={() => rechargeForm.submit()}
        confirmLoading={rechargeLoading}
        width={560}
        zIndex={1010}
        destroyOnClose
      >
        <div style={{ marginBottom: 16 }}>
          <div style={{ marginBottom: 12, lineHeight: 1.6, whiteSpace: 'nowrap' }}>
            <Text type="secondary" style={{ fontSize: 15, marginRight: 6 }}>{t('users.username')}:</Text>
            <Text strong style={{ fontSize: 15 }}>{rechargingUser?.username}</Text>
            <Text type="secondary" style={{ fontSize: 15, marginLeft: 8 }}>UID: {rechargingUser?.uid || rechargingUser?.id}</Text>
            {rechargingUser?.referred_by && (() => {
              const referrer = findReferrerUser(rechargingUser.referred_by);
              return (
                <Text type="secondary" style={{ fontSize: 13, marginLeft: 8 }}>
                  {t('users.referrer_uid_paren', '（推荐人: {{name}} UID: {{uid}}）', {
                    name: referrer?.username || rechargingUser.referred_by,
                    uid: referrer?.uid || referrer?.id || rechargingUser.referred_by,
                  })}
                </Text>
              );
            })()}
          </div>
          
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 12 }}>
            <div>
              <Text type="secondary" style={{ fontSize: 12, marginBottom: 2, display: 'block' }}>{t('users.sort_balance', '系统钱包余额')}</Text>
              <Text strong style={{ color: '#1677ff', fontSize: 16, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
                {currencySymbol}{(Math.abs(rechargingUser?.balance || 0) < 0.0000005 ? 0 : (rechargingUser?.balance || 0)).toFixed(6)}
              </Text>
            </div>
            <div>
              <Text type="secondary" style={{ fontSize: 12, marginBottom: 2, display: 'block' }}>{t('users.sort_gift_balance', '赠送钱包余额')}</Text>
              <Text strong style={{ color: '#faad14', fontSize: 16, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
                🎁 {currencySymbol}{Math.max(0, Math.abs(rechargingUser?.gift_balance || 0) < 0.0000005 ? 0 : (rechargingUser?.gift_balance || 0)).toFixed(6)}
              </Text>
            </div>
            <div>
              <Text type="secondary" style={{ fontSize: 12, marginBottom: 2, display: 'block' }}>{t('users.sort_credit_limit', '信控额度')}</Text>
              <Text strong style={{ color: '#1890ff', fontSize: 16, fontFamily: 'monospace', whiteSpace: 'nowrap' }}>
                💳 {currencySymbol}{(rechargingUser?.credit_limit || 0).toFixed(6)}
              </Text>
            </div>
          </div>
        </div>

        <Form form={rechargeForm} layout="vertical" onFinish={confirmRechargeSave} initialValues={{ actionType: 'increase', amount: '', walletType: 'system' }}>
          <Form.Item name="walletType" label={<Text strong style={{ fontSize: 13 }}>{t('users.recharge_target_wallet_label', '充值到哪个钱包')}</Text>} rules={[{ required: true }]} style={{ marginBottom: 10 }}>
            <Radio.Group style={{ width: '100%', display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: 8 }}>
              <Radio.Button value="system" style={{ textAlign: 'center', borderRadius: 6 }}>{t('users.wallet_opt_system', '系统钱包 (正常充值)')}</Radio.Button>
              <Radio.Button value="gift" style={{ textAlign: 'center', borderRadius: 6 }}>{t('users.wallet_opt_gift', '赠送钱包 (活动赠送)')}</Radio.Button>
              <Radio.Button value="credit" style={{ textAlign: 'center', borderRadius: 6 }}>{t('users.wallet_opt_credit', '💳 信控额度')}</Radio.Button>
            </Radio.Group>
          </Form.Item>

          <Alert
            type="warning"
            showIcon
            message={
              <Text strong style={{ fontSize: 13, color: _isLight ? '#d46b08' : '#faad14' }}>
                {t('users.recharge_gift_wallet_tip', '用户赠送和消费补偿请选择赠送钱包。邀请返佣进入上级佣金钱包，不要再手工加到赠送钱包。')}
              </Text>
            }
            style={{ marginBottom: 14, borderRadius: 6, padding: '8px 12px' }}
          />
          
          <Form.Item name="actionType" label={<Text strong style={{ fontSize: 13 }}>{t('users.action_type_label', '操作类型')}</Text>} rules={[{ required: true }]} style={{ marginBottom: 14 }}>
            <Radio.Group style={{ width: '100%', display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 8 }}>
              <Radio.Button value="increase" style={{ textAlign: 'center', borderRadius: 6 }}>
                {t('users.increase_amount_btn', '增加金额 (+)')}
              </Radio.Button>
              <Radio.Button value="decrease" style={{ textAlign: 'center', borderRadius: 6 }}>
                {t('users.decrease_amount_btn', '减少金额 (-)')}
              </Radio.Button>
            </Radio.Group>
          </Form.Item>
          
          <Form.Item 
            name="amount" 
            label={<Text strong style={{ fontSize: 13 }}>{t('users.adjustment_amount')}</Text>} 
            style={{ marginBottom: 14 }}
            rules={[
              { required: true, message: t('users.enter_adjust_amount', '请输入调整金额') },
              {
                validator: async (_, value) => {
                  if (value === undefined || value === null || value === '') {
                    return Promise.resolve();
                  }
                  const num = Number(value);
                  if (isNaN(num) || !isFinite(num)) {
                    return Promise.reject(new Error(t('users.enter_valid_number_amount', '请输入有效的数字金额')));
                  }
                  const reg = /^-?\d+(\.\d{1,6})?$/;
                  if (!reg.test(value.toString())) {
                    return Promise.reject(new Error(t('users.enter_valid_amount_precision', '请输入正确的金额格式（最多保留六位小数，可为负数）')));
                  }
                  return Promise.resolve();
                }
              }
            ]}
          >
            <Input 
              style={{ width: '100%', borderRadius: 6 }} 
              size="large"
              prefix={<span style={{ color: 'var(--ant-color-text-secondary)', marginRight: 4 }}>{currencySymbol}</span>}
              placeholder="0.000000"
            />
          </Form.Item>
          
          <div style={{ marginBottom: 16 }}>
            <Text type="secondary" style={{ fontSize: 12, marginBottom: 8, display: 'block' }}>
              {t('users.quick_input_prefix', '快捷输入：')}<span style={{ color: '#1677ff', fontWeight: 500 }}>{
                rechargeWalletType === 'system' ? t('users.wallet_opt_system', '系统钱包 (正常充值)') : 
                rechargeWalletType === 'gift' ? t('users.wallet_opt_gift', '赠送钱包 (活动赠送)') : t('users.wallet_opt_credit', '💳 信控额度')
              }</span>
            </Text>
            <div style={{ 
              display: 'grid', 
              gridTemplateColumns: 'repeat(4, 1fr)', 
              gap: 8 
            }}>
              {[10, 50, 100, 500, 1000, 10000, 20000, 100000].map(val => (
                <Button 
                  key={val} 
                  style={{ 
                    borderRadius: 6,
                    height: 32,
                    width: '100%',
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    fontWeight: 500,
                    fontSize: 13,
                    color: rechargeActionType === 'decrease' ? '#ff4d4f' : '#52c41a', 
                    borderColor: rechargeActionType === 'decrease' ? 'rgba(255, 77, 79, 0.4)' : 'rgba(82, 196, 26, 0.4)',
                    background: rechargeActionType === 'decrease' ? 'rgba(255, 77, 79, 0.04)' : 'rgba(82, 196, 26, 0.04)'
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.borderColor = rechargeActionType === 'decrease' ? '#ff4d4f' : '#52c41a';
                    e.currentTarget.style.background = rechargeActionType === 'decrease' ? 'rgba(255, 77, 79, 0.1)' : 'rgba(82, 196, 26, 0.1)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.borderColor = rechargeActionType === 'decrease' ? 'rgba(255, 77, 79, 0.4)' : 'rgba(82, 196, 26, 0.4)';
                    e.currentTarget.style.background = rechargeActionType === 'decrease' ? 'rgba(255, 77, 79, 0.04)' : 'rgba(82, 196, 26, 0.04)';
                  }}
                  onClick={() => {
                    const cur = rechargeForm.getFieldValue('amount') || 0;
                    rechargeForm.setFieldsValue({ amount: Math.round((cur + val) * 1_000_000) / 1_000_000 });
                  }}
                >
                  {rechargeActionType === 'decrease' ? '-' : '+'}{val}
                </Button>
              ))}
            </div>
          </div>
          
          <Form.Item name="remark" label={<Text strong style={{ fontSize: 13 }}>{t('users.remark')}</Text>} style={{ marginBottom: 0 }}>
            <Input.TextArea rows={2} placeholder={t('users.recharge_remark_placeholder', '输入调整备注信息 (必填/选填，建议填写以便后续对账)')} style={{ borderRadius: 6 }} />
          </Form.Item>
        </Form>
      </Modal>

      {/* ── 钱包明细弹窗 ── */}
      <Modal
        title={
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12, paddingRight: 32 }}>
            <span>{t('users.wallet_details_modal_title', '{{username}} 的钱包明细', { username: walletDetailUser?.username || '' })}</span>
            {walletDetailUser && (
              <Button
                size="small"
                icon={<WalletOutlined />}
                style={{ color: '#52c41a', borderColor: '#52c41a' }}
                onClick={() => handleRechargeClick(walletDetailUser)}
              >
                {t('users.recharge', '余额调整')}
              </Button>
            )}
          </div>
        }
        open={!!walletDetailUser}
        onCancel={() => { walletDetailReqRef.current += 1; setWalletDetailUser(null); setWalletRecharges([]); }}
        footer={null}
        width={800}
        destroyOnClose
      >
        {walletDetailUser && (
          <WalletDetailsView 
            key={`${walletDetailUser.id}-${walletDetailTab}`}
            user={walletDetailUser} 
            recharges={walletRecharges} 
            loading={walletDetailLoading}
            initialTab={walletDetailTab}
          />
        )}
      </Modal>

      {/* ── IPBot 详细信息弹窗 ── */}
      <IpbotDetailModal
        open={ipbotModalOpen}
        ip={ipbotModalIp}
        info={ipbotModalIp ? ipbotMap[normalizeIpbotKey(ipbotModalIp)] : null}
        loading={ipbotModalLoading}
        onClose={() => setIpbotModalOpen(false)}
        onRefresh={(ip) => fetchSingleIpbot(ip, true)}
      />
      {totpModal}
    </Card>
  );
};

export default Users;

