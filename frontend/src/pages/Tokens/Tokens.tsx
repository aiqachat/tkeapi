/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Table, Button, Space, Tag, Modal, Form, Input, InputNumber, DatePicker, message, Popconfirm, Card, Typography, Tooltip, Row, Col, Grid, theme, Spin, Dropdown, Progress, Checkbox, Select, Segmented, Alert } from 'antd';
import AppSwitch from '../../components/AppSwitch';
import MobileCardList, { MobileCard, CardRow, CardActions } from '../../components/MobileCardList';
import { listPagination } from '../../components/ListPagination';
import { PlusOutlined, EditOutlined, DeleteOutlined, CopyOutlined, SyncOutlined, EyeOutlined, EyeInvisibleOutlined, KeyOutlined, CheckOutlined, ArrowLeftOutlined, DollarOutlined, BarChartOutlined, EllipsisOutlined, PieChartOutlined, InfoCircleOutlined, ClearOutlined, LockOutlined, StopOutlined, PlayCircleOutlined, AppstoreOutlined, CloseOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { Link, useNavigate } from 'react-router-dom';
import request, { adminRequest } from '../../utils/request';
import { fetchActivePlugins } from '../../utils/activePlugins';
import { useThemeStore } from '../../store/theme';
import useSettingsStore from '../../store/settings';
import useAuthStore from '../../store/auth';
import { canEditAdminMenu } from '../../constants/adminMenuPermissions';
import type { ApiToken, TokenMarketingItem } from '../../types';
import dayjs from 'dayjs';
import utc from 'dayjs/plugin/utc';
import timezone from 'dayjs/plugin/timezone';
import { getPeriodicUsed, getQuotaRefreshText, hasPeriodicLimits } from './quotaUtils';
import { quotaRingPercent } from '../../utils/quotaPeriod';
import { formatApiDateTime, parseApiTimeAsUtc, resolveTimedisplay, timedisplayOffsetSuffix } from '../../utils/timedisplay';
import { shouldBlockTokenCreate, tokenBindBlockI18nKey } from '../../utils/bindPolicy';
import { isAdminImpersonatedSession, isCardPoolMode, isSiteMaintenanceMode } from '../../utils/siteMode';
import { copyToClipboard } from '../../utils/clipboard';
import { buildSensitiveGuardHeaders, parseTotpGuardError } from '../../utils/tokenSecret';
import { usePlainTokenAction } from '../../components/usePlainTokenAction';
import TokenMarketingGuideModal from '../../components/TokenMarketingGuideModal';
import SmartSvgIcon from '../../components/SmartSvgIcon';

dayjs.extend(utc);
dayjs.extend(timezone);

type ExpirationMode = 'never' | 'days' | 'date';
const EXPIRE_DAY_PRESETS = [1, 7, 30, 90, 180, 365] as const;

const { Title, Text } = Typography;
const { useBreakpoint } = Grid;

const PLAYGROUND_2026_DEDICATED_TOKEN_NAME = '创作中心2026';

function isPlayground2026DedicatedToken(record: Pick<ApiToken, 'name' | 'only_playground_2026'>): boolean {
  return record.only_playground_2026 === 1 && record.name === PLAYGROUND_2026_DEDICATED_TOKEN_NAME;
}

const MOBILE_APP_TOKEN_NAME = '移动端APP';
const MODEL_SOURCE_TOKEN_NAME = 'TKEAPI模型源';

// 移动端 App 专用令牌：系统创建，不可编辑删除
function isMobileAppToken(record: Pick<ApiToken, 'name' | 'only_playground_2026'>): boolean {
  return record.only_playground_2026 === 1 && record.name === MOBILE_APP_TOKEN_NAME;
}

// TKEAPI 模型源运营插件专用令牌：支持通过开放接口 token_type="model_source" 创建，不可查明文，支持启停、改配置与删除
function isModelSourceToken(record: Pick<ApiToken, 'name' | 'only_playground_2026' | 'token_type'>): boolean {
  return (
    record.token_type === 'model_source' ||
    (record.only_playground_2026 === 1 && record.name === MODEL_SOURCE_TOKEN_NAME)
  );
}

// 系统内置单把锁定令牌（创作中心2026、移动端APP）：不可编辑删除、灰度展示、不提供复制查看密钥按钮；与普通令牌一样可自行启用/禁用
function isSystemDedicatedToken(record: Pick<ApiToken, 'name' | 'only_playground_2026'>): boolean {
  return (
    isPlayground2026DedicatedToken(record) ||
    isMobileAppToken(record)
  );
}

function isTokenActive(record: Pick<ApiToken, 'is_active'>): boolean {
  return record.is_active === 1 || record.is_active === true;
}

// 团队创建者在「查看全部团队令牌」模式下看到的其他成员令牌（后端已脱敏下发，仅可启停、查看用量与删除，不可复制/查明文/改配置/清零用量）
function isForeignTeamToken(record: Pick<ApiToken, 'user_id'>, currentUserId?: string): boolean {
  return Boolean(currentUserId && record.user_id && record.user_id !== currentUserId);
}

const Tokens: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { token: themeToken } = theme.useToken();
  const { themeMode } = useThemeStore();
  const { settings, fetchSettings } = useSettingsStore();
  const user = useAuthStore((s) => s.user);
  const isAdmin = user?.role === 'admin';
  const maintenanceMode = !isAdmin && isSiteMaintenanceMode(settings);
  const isCardPoolImpersonation = isCardPoolMode(settings) && isAdminImpersonatedSession(user);
  const tokenClient = isAdmin ? adminRequest : request;
  const canEditTokens = !isAdmin || canEditAdminMenu(user, 'tokens');
  const canCreateOrModifyTokens = canEditTokens && !maintenanceMode;
  const { runWithPlainKey, runWithTotpRetry, totpModal } = usePlainTokenAction();
  const userTimezone = user?.timezone;
  // 与后端令牌热路径一致：用户 timedisplay（个人时区 > 站点默认）
  const quotaTz = (userTimezone?.trim() || resolveTimedisplay() || settings?.site?.default_timezone || 'Asia/Shanghai');
  const isLight = themeMode === 'light';
  const [tokens, setTokens] = useState<ApiToken[]>([]);
  const [loading, setLoading] = useState(true);
  const [detailRefreshing, setDetailRefreshing] = useState(false);
  const [isModalVisible, setIsModalVisible] = useState(false);
  const [editingToken, setEditingToken] = useState<ApiToken | null>(null);
  const [form] = Form.useForm();
  const screens = useBreakpoint();
  const [saving, setSaving] = useState(false);
  const [enableModelFilter, setEnableModelFilter] = useState(false);
  const [availableModels, setAvailableModels] = useState<Array<{ model_id: string; name?: string }>>([]);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [limitQuotaEnabled, setLimitQuotaEnabled] = useState(false);
  const [periodicQuotaEnabled, setPeriodicQuotaEnabled] = useState(false);
  const [usageLimitEnabled, setUsageLimitEnabled] = useState(false);
  const [ipFilterEnabled, setIpFilterEnabled] = useState(false);
  const [expirationMode, setExpirationMode] = useState<ExpirationMode>('never');
  const watchedExpireDays = Form.useWatch('expire_days', form);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  // 高可用通道确认弹窗状态
  const [isHAConfirmModalOpen, setIsHAConfirmModalOpen] = useState(false);
  const [haConfirmDismiss, setHaConfirmDismiss] = useState(false);
  const [tempValues, setTempValues] = useState<any>(null);

  const sectionContainerStyle: React.CSSProperties = {
    marginBottom: '16px',
    padding: 0,
    background: 'transparent',
    border: 'none',
  };

  const sectionTitleStyle: React.CSSProperties = {
    fontSize: '18px',
    fontWeight: 600,
    color: isLight ? '#09090b' : '#fafafa',
    marginBottom: '16px',
    display: 'block',
  };

  const inputStyle: React.CSSProperties = {
    borderRadius: '6px',
    borderColor: isLight ? '#e4e4e7' : '#27272a',
    background: isLight ? '#ffffff' : '#141414',
    color: isLight ? '#09090b' : '#fafafa',
    fontSize: screens.xs ? '16px' : '14px',
  };

  const apiExpiresToPickerDayjs = (raw?: string | null): dayjs.Dayjs | undefined => {
    const parsed = parseApiTimeAsUtc(raw);
    if (!parsed) return undefined;
    const wall = formatApiDateTime(parsed, 'YYYY-MM-DD HH:mm:ss');
    if (!wall || wall === '-') return undefined;
    const d = dayjs(wall, 'YYYY-MM-DD HH:mm:ss');
    return d.isValid() ? d : undefined;
  };

  const pickerDayjsToIso = (val?: dayjs.Dayjs | null): string | null => {
    if (!val || !val.isValid()) return null;
    const pad2 = (n: number) => String(n).padStart(2, '0');
    const wallStr = `${val.format('YYYY-MM-DD')} ${pad2(val.hour())}:${pad2(val.minute())}:${pad2(val.second())}`;
    const zoned = dayjs.tz(wallStr, resolveTimedisplay());
    return zoned.isValid() ? zoned.toDate().toISOString() : val.toDate().toISOString();
  };

  const isRecordExpired = (raw?: string | null): boolean => {
    const parsed = parseApiTimeAsUtc(raw);
    return !!parsed && parsed.getTime() < Date.now();
  };



  // 密钥明文展示状态：
  // - createdPlainKeys：本次新建响应一次性返回的明文，初次直接展示且免二次验证复制，仅驻留页面内存（手动隐藏/删除/切空间/刷新或离开页即清除）
  // - revealedKeys：后续经二次验证手动展开的旧密钥，60s 自动重新隐藏防屏显残留
  const [createdPlainKeys, setCreatedPlainKeys] = useState<Record<number, string>>({});
  const [revealedKeys, setRevealedKeys] = useState<Record<number, string>>({});
  const [copyingId, setCopyingId] = useState<number | null>(null);

  const getVisiblePlainKey = (tokenId: number): string | undefined =>
    createdPlainKeys[tokenId] ?? revealedKeys[tokenId];

  const clearVisiblePlainKey = (tokenId: number) => {
    const omit = (prev: Record<number, string>) => {
      if (!(tokenId in prev)) return prev;
      const next = { ...prev };
      delete next[tokenId];
      return next;
    };
    setCreatedPlainKeys(omit);
    setRevealedKeys(omit);
  };

  // 令牌额度使用详情弹窗状态
  type QuotaResetTarget = 'all' | 'total' | 'daily' | 'weekly' | 'monthly' | 'usage_count';
  const [isDetailModalOpen, setIsDetailModalOpen] = useState(false);
  const [selectedToken, setSelectedToken] = useState<ApiToken | null>(null);
  const [clearingTarget, setClearingTarget] = useState<QuotaResetTarget | null>(null);

  const refreshTokenInList = async (tokenId: number): Promise<ApiToken | null> => {
    const resp = await (tokenClient.get('/tokens', { params: { include_playground_2026: 1 } }) as unknown as Promise<{ data: ApiToken[] }>);
    setTokens(resp.data);
    return resp.data.find(t => t.id === tokenId) ?? null;
  };

  const handleShowDetails = async (record: ApiToken) => {
    setSelectedToken(record);
    setIsDetailModalOpen(true);
    setDetailRefreshing(true);
    try {
      const fresh = await refreshTokenInList(record.id);
      if (fresh) setSelectedToken(fresh);
    } catch (e) {
      console.error(e);
    } finally {
      setDetailRefreshing(false);
    }
  };

  const handleClearUsage = async (target: QuotaResetTarget = 'all') => {
    if (!canEditTokens || !selectedToken) return;
    if (maintenanceMode) {
      message.warning(t('tokens.maintenance_edit_disabled', '站点维护中，暂不支持修改或重置令牌用量'));
      return;
    }
    if (isSystemDedicatedToken(selectedToken)) {
      message.warning(t('tokens.system_dedicated_locked', `${selectedToken.name || '系统'} 专用密钥不可修改或删除`));
      return;
    }
    if (isForeignTeamToken(selectedToken, user?.id)) {
      return;
    }
    const targetToken = selectedToken;
    setClearingTarget(target);
    try {
      await runWithTotpRetry(async (totpCode, cred) => {
        const headers = buildSensitiveGuardHeaders(cred);
        const updated = await ((tokenClient as any).post(
          `/tokens/${targetToken.id}/reset-usage`,
          { target, ...(totpCode ? { totp_code: totpCode } : {}) },
          { skipErrorHandler: true, ...(headers ? { headers } : {}) },
        ) as Promise<ApiToken>);
        setSelectedToken(prev => (prev && prev.id === updated.id ? updated : prev));
        setTokens(prev => prev.map(item => (item.id === updated.id ? updated : item)));
      });
    } finally {
      setClearingTarget(null);
    }
  };

  const baseUrl = window.location.origin;

  const [isHAPluginEnabled, setIsHAPluginEnabled] = useState(false);
  const [isHostingPluginEnabled, setIsHostingPluginEnabled] = useState(false);
  const [hostingRoutes, setHostingRoutes] = useState<Array<{ id: number; name: string }>>([]);
  const [hostingRouteMode, setHostingRouteMode] = useState<number>(0);
  const [marketingItems, setMarketingItems] = useState<TokenMarketingItem[]>([]);
  const [activeMarketingItem, setActiveMarketingItem] = useState<TokenMarketingItem | null>(null);
  const [activeMarketingMode, setActiveMarketingMode] = useState<'api' | 'mcp'>('api');
  const [pendingMarketingReturn, setPendingMarketingReturn] = useState<{
    item: TokenMarketingItem;
    mode: 'api' | 'mcp';
  } | null>(null);
  const [preferredMarketingTokenId, setPreferredMarketingTokenId] = useState<number | undefined>(
    undefined,
  );

  const resolveMarketingLogoUrl = (logo?: string): string => {
    const raw = (logo || '').trim();
    if (!raw) return '';
    if (raw.startsWith('http://') || raw.startsWith('https://') || raw.startsWith('/') || raw.startsWith('data:')) {
      return raw;
    }
    return `/assets/icons/lobe/${raw}.svg`;
  };

  const hasMarketingApi = (item: TokenMarketingItem): boolean =>
    Boolean(item.call_url?.trim()) || Boolean(item.video_tutorial?.trim());

  const hasMarketingMcp = (item: TokenMarketingItem): boolean =>
    Boolean(item.mcp_call_url?.trim()) || Boolean(item.mcp_video_tutorial?.trim());

  const handleOpenMarketingItem = (item: TokenMarketingItem) => {
    setActiveMarketingItem(item);
    setActiveMarketingMode(!hasMarketingApi(item) && hasMarketingMcp(item) ? 'mcp' : 'api');
  };

  const fetchTokenMarketing = async () => {
    try {
      const res: any = await request.get('/token-marketing/public');
      if (res?.success && res?.enabled !== false && Array.isArray(res.data)) {
        setMarketingItems(res.data);
      } else {
        setMarketingItems([]);
      }
    } catch {
      // ignore
    }
  };

  const renderTokenMarketingBar = () => {
    if (marketingItems.length === 0) return null;
    return (
      <div
        style={{
          marginTop: 14,
          display: 'flex',
          alignItems: 'flex-start',
          gap: '8px 6px',
          flexWrap: 'wrap',
        }}
      >
        {marketingItems.map((item) => {
          const logoSrc = resolveMarketingLogoUrl(item.logo);
          const apiOn = hasMarketingApi(item);
          const mcpOn = hasMarketingMcp(item);
          const modeBadge = apiOn && mcpOn ? 'API · MCP' : mcpOn ? 'MCP' : apiOn ? 'API' : '';
          return (
            <div
              key={item.id}
              onClick={() => handleOpenMarketingItem(item)}
              title={item.title}
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 3,
                padding: '4px 4px',
                minWidth: 54,
                borderRadius: 8,
                cursor: 'pointer',
                background: 'transparent',
                border: 'none',
                transition: 'transform 0.18s ease, opacity 0.18s ease',
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.transform = 'translateY(-2px)';
                e.currentTarget.style.opacity = '0.85';
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.transform = 'translateY(0)';
                e.currentTarget.style.opacity = '1';
              }}
            >
              <div
                style={{
                  width: 36,
                  height: 36,
                  borderRadius: 9,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  overflow: 'hidden',
                }}
              >
                {logoSrc ? (
                  <SmartSvgIcon
                    src={logoSrc}
                    alt={item.title}
                    style={{ width: 32, height: 32, objectFit: 'contain' }}
                  />
                ) : (
                  <AppstoreOutlined style={{ fontSize: 24, color: themeToken.colorTextSecondary }} />
                )}
              </div>
              <Text
                style={{
                  fontSize: 10,
                  fontWeight: 500,
                  lineHeight: 1.2,
                  color: themeToken.colorText,
                  textAlign: 'center',
                  maxWidth: 76,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {item.title}
              </Text>
              {modeBadge && (
                <Text
                  type="secondary"
                  style={{
                    fontSize: 9,
                    lineHeight: 1.1,
                    letterSpacing: '0.02em',
                    opacity: 0.6,
                  }}
                >
                  {modeBadge}
                </Text>
              )}
            </div>
          );
        })}
      </div>
    );
  };

  const fetchTokens = async () => {
    setLoading(true);
    try {
      const resp = await (tokenClient.get('/tokens', { params: { include_playground_2026: 1 } }) as unknown as Promise<{ data: ApiToken[] }>);
      setTokens(resp.data);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  const fetchPluginsState = async () => {
    try {
      const pluginRes = await fetchActivePlugins();
      const isActiveHA = pluginRes?.active_plugins?.some((p: any) => p.name === 'high_availability_channel');
      setIsHAPluginEnabled(!!isActiveHA);
      const isActiveHosting = pluginRes?.active_plugins?.some((p: any) => p.name === 'api_hosting');
      setIsHostingPluginEnabled(!!isActiveHosting);
      if (isActiveHosting) {
        request
          .get('/plugins/api_hosting/routes', { skipErrorHandler: true } as any)
          .then((res: any) => {
            const list = Array.isArray(res?.data) ? res.data : [];
            setHostingRoutes(list.map((r: any) => ({ id: r.id, name: r.name })));
          })
          .catch(() => setHostingRoutes([]));
      }
    } catch { /* ignore */ }
  };

  const fetchAvailableModels = async () => {
    setModelsLoading(true);
    try {
      // 与模型广场一致：仅加载广场中已展示的模型（隐藏/未启用的不出现）
      const res = await (request.get('/marketplace/public') as Promise<{
        models?: Array<{ model_id: string; name?: string }>;
      }>);
      const models = res?.models || [];
      const seen = new Set<string>();
      setAvailableModels(models.filter((m) => {
        if (!m.model_id || seen.has(m.model_id)) return false;
        seen.add(m.model_id);
        return true;
      }));
    } catch (e) {
      console.error(e);
      setAvailableModels([]);
    } finally {
      setModelsLoading(false);
    }
  };

  useEffect(() => {
    setCreatedPlainKeys({});
    setRevealedKeys({});
    setPendingMarketingReturn(null);
    setPreferredMarketingTokenId(undefined);
    fetchTokens();
    fetchPluginsState();
    fetchSettings();
    fetchAvailableModels();
    fetchTokenMarketing();
  }, [user?.current_team_id]);

  // 已展开的明文密钥 60 秒后自动重新隐藏，防无人值守屏幕长时残留
  useEffect(() => {
    const ids = Object.keys(revealedKeys);
    if (ids.length === 0) return undefined;
    const timer = window.setTimeout(() => {
      setRevealedKeys({});
    }, 60_000);
    return () => window.clearTimeout(timer);
  }, [revealedKeys]);

  const copyPlainKeyToClipboard = async (tokenId: number, keyToCopy: string) => {
    const ok = await copyToClipboard(keyToCopy);
    if (ok) {
      setCopiedId(tokenId);
      setTimeout(() => setCopiedId(prev => prev === tokenId ? null : prev), 2000);
    } else {
      message.error(t('tokens.copy_failed', '复制失败，请手动选择复制'));
    }
  };

  const handleCopy = async (tokenId: number) => {
    const existingPlain = getVisiblePlainKey(tokenId);
    if (existingPlain) {
      await copyPlainKeyToClipboard(tokenId, existingPlain);
      return;
    }
    if (copyingId === tokenId) return;
    setCopyingId(tokenId);
    try {
      await runWithPlainKey(tokenId, (key) => copyPlainKeyToClipboard(tokenId, key), isAdmin);
    } finally {
      setCopyingId((prev) => (prev === tokenId ? null : prev));
    }
  };

  const openCreateTokenForm = (
    returnTarget: { item: TokenMarketingItem; mode: 'api' | 'mcp' } | null = null,
  ) => {
    if (!canEditTokens) return;
    if (maintenanceMode) {
      message.warning(t('tokens.maintenance_create_disabled', '站点维护中，暂不支持创建新的令牌'));
      return;
    }
    if (!isCardPoolImpersonation && shouldBlockTokenCreate(settings?.registration, user)) {
      Modal.confirm({
        title: t('tokens.bind_required_title'),
        content: t(tokenBindBlockI18nKey(settings?.registration)),
        okText: t('tokens.go_bind'),
        cancelText: t('common.cancel'),
        zIndex: 1300,
        onOk: () => {
          setActiveMarketingItem(null);
          navigate('/profile');
        },
      });
      return;
    }
    setPendingMarketingReturn(returnTarget);
    if (returnTarget) {
      setActiveMarketingItem(null);
    }
    setEditingToken(null);
    setSaving(false);
    setExpirationMode('never');
    form.resetFields();
    form.setFieldsValue({
      is_active: true,
      high_availability: true,
      hosting_route_mode: 0,
      hosting_route_id: undefined,
      daily_quota_limit: -1,
      weekly_quota_limit: -1,
      monthly_quota_limit: -1,
      quota_billing_mode: 0,
      usage_limit: -1,
      expire_days: 30,
      expires_at_picker: undefined,
    });
    setEnableModelFilter(false);
    setLimitQuotaEnabled(false);
    setPeriodicQuotaEnabled(false);
    setUsageLimitEnabled(false);
    setIpFilterEnabled(false);
    setHostingRouteMode(0);
    setIsModalVisible(true);
  };

  const handleAdd = () => {
    openCreateTokenForm(null);
  };

  const handleCreateFromMarketingGuide = () => {
    if (!activeMarketingItem) return;
    openCreateTokenForm({ item: activeMarketingItem, mode: activeMarketingMode });
  };

  const handleCancelTokenForm = () => {
    setIsModalVisible(false);
    if (pendingMarketingReturn) {
      setActiveMarketingMode(pendingMarketingReturn.mode);
      setActiveMarketingItem(pendingMarketingReturn.item);
      setPendingMarketingReturn(null);
    }
  };

  const handleEdit = (record: ApiToken) => {
    if (!canEditTokens) return;
    if (maintenanceMode) {
      message.warning(t('tokens.maintenance_edit_disabled', '站点维护中，仅支持启停或删除已有令牌，暂不支持编辑令牌配置'));
      return;
    }
    if (isSystemDedicatedToken(record)) {
      message.warning(t('tokens.system_dedicated_locked', `${record.name || '系统'} 专用密钥不可修改或删除`));
      return;
    }
    if (isForeignTeamToken(record, user?.id)) {
      return;
    }
    setEditingToken(record);
    setSaving(false);
    const models = record.allowed_models ? (typeof record.allowed_models === 'string' ? JSON.parse(record.allowed_models) : record.allowed_models) : [];
    const hasModels = Array.isArray(models) && models.length > 0;
    setEnableModelFilter(hasModels);
    setLimitQuotaEnabled(record.quota_limit >= 0);
    setPeriodicQuotaEnabled(hasPeriodicLimits(record));
    setUsageLimitEnabled((record.usage_limit ?? -1) >= 0);
    const rawIps = (record.allowed_ips || '').trim();
    const parsedIps = rawIps && rawIps !== '[]' ? rawIps.split(/[,，;；\s]+/).filter(Boolean) : [];
    setIpFilterEnabled(parsedIps.length > 0);
    const pickerVal = apiExpiresToPickerDayjs(record.expires_at);
    setExpirationMode(pickerVal ? 'date' : 'never');
    form.setFieldsValue({
      ...record,
      is_active: isTokenActive(record),
      quota_limit: record.quota_limit === -1 ? undefined : record.quota_limit,
      daily_quota_limit: record.daily_quota_limit === -1 ? undefined : record.daily_quota_limit,
      weekly_quota_limit: record.weekly_quota_limit === -1 ? undefined : record.weekly_quota_limit,
      monthly_quota_limit: record.monthly_quota_limit === -1 ? undefined : record.monthly_quota_limit,
      quota_billing_mode: record.quota_billing_mode === 1 ? 1 : 0,
      usage_limit: (record.usage_limit === undefined || record.usage_limit === -1) ? undefined : record.usage_limit,
      rps_limit: record.rps_limit === 0 ? undefined : record.rps_limit,
      rpm_limit: record.rpm_limit === 0 ? undefined : record.rpm_limit,
      high_availability: record.high_availability === 1,
      hosting_route_mode: Number((record as any).hosting_route_mode ?? 0),
      hosting_route_id: (record as any).hosting_route_id ?? undefined,
      allowed_models: Array.isArray(models) ? models : [],
      allowed_ips: parsedIps,
      expire_days: 30,
      expires_at_picker: pickerVal,
    });
    setHostingRouteMode(Number((record as any).hosting_route_mode ?? 0));
    setIsModalVisible(true);
  };

  const handleExpirationModeChange = (nextMode: ExpirationMode) => {
    setExpirationMode(nextMode);
    if (nextMode === 'days') {
      const curDays = form.getFieldValue('expire_days');
      if (!curDays || Number(curDays) < 1) {
        form.setFieldsValue({ expire_days: 30 });
      }
    } else if (nextMode === 'date') {
      const curPicker = form.getFieldValue('expires_at_picker') as dayjs.Dayjs | undefined;
      if (!curPicker || !curPicker.isValid()) {
        const existingPicker = apiExpiresToPickerDayjs(editingToken?.expires_at);
        if (existingPicker && !isRecordExpired(editingToken?.expires_at)) {
          form.setFieldsValue({ expires_at_picker: existingPicker });
        } else {
          const fallbackDays = Math.max(1, Math.floor(Number(form.getFieldValue('expire_days')) || 30));
          const fallbackIso = new Date(Date.now() + fallbackDays * 86400000).toISOString();
          form.setFieldsValue({ expires_at_picker: apiExpiresToPickerDayjs(fallbackIso) });
        }
      }
    }
  };

  const handleDelete = async (id: number) => {
    if (!canEditTokens) return;
    const target = tokens.find((item) => item.id === id);
    if (target && isSystemDedicatedToken(target)) {
      message.warning(t('tokens.system_dedicated_locked', `${target.name || '系统'} 专用密钥不可修改或删除`));
      return;
    }
    await runWithTotpRetry(async (totpCode, cred) => {
      const headers: Record<string, string> = { ...(buildSensitiveGuardHeaders(cred) || {}) };
      if (totpCode) headers['x-totp-code'] = totpCode;
      await (tokenClient as any).delete(`/tokens/${id}`, {
        skipErrorHandler: true,
        ...(Object.keys(headers).length ? { headers } : {}),
        ...(totpCode ? { params: { totp_code: totpCode } } : {}),
      });
      message.success(t('common.success'));
      clearVisiblePlainKey(id);
      fetchTokens();
    });
  };

  const [togglingId, setTogglingId] = useState<number | null>(null);
  const [justToggledId, setJustToggledId] = useState<number | null>(null);

  // 令牌开关：只改归属人意图（is_active）。启用属于敏感变更，走 2FA；禁用只停调用，不要求验证。
  const handleToggleActive = async (record: ApiToken, active: boolean) => {
    if (!canEditTokens) return;
    setTogglingId(record.id);
    const applyToggle = async (totpCode?: string, cred?: Parameters<typeof buildSensitiveGuardHeaders>[0]) => {
      const headers = buildSensitiveGuardHeaders(cred);
      const updated = await (tokenClient as any).put(
        `/tokens/${record.id}`,
        { is_active: active ? 1 : 0, ...(totpCode ? { totp_code: totpCode } : {}) },
        { skipErrorHandler: true, ...(headers ? { headers } : {}) },
      ) as unknown as ApiToken;
      setTokens(prev => prev.map(item => (item.id === updated.id ? updated : item)));
      setJustToggledId(record.id);
      setTimeout(() => {
        setJustToggledId(prev => (prev === record.id ? null : prev));
      }, 420);
    };
    try {
      if (active) {
        await runWithTotpRetry(applyToggle);
      } else {
        try {
          await applyToggle();
        } catch (err) {
          message.error(parseTotpGuardError(err).message || t('common.failed', '操作失败'));
        }
      }
    } finally {
      setTogglingId(null);
    }
  };

  // 关闭需二次确认（防误触），开启直接生效
  const renderActiveSwitch = (record: ApiToken) => {
    const active = isTokenActive(record);
    const loading = togglingId === record.id;
    const isJustToggled = justToggledId === record.id;
    const btnClass = `token-toggle-active-btn ${active ? 'is-active' : 'is-disabled'}${isJustToggled ? (active ? ' is-just-toggled-on' : ' is-just-toggled-off') : ''}`;
    if (!active) {
      return (
        <Button
          size="small"
          className={btnClass}
          icon={<StopOutlined key="icon-stop" className="token-toggle-state-icon" />}
          loading={loading}
          onClick={() => handleToggleActive(record, true)}
        />
      );
    }
    return (
      <Popconfirm
        title={t('tokens.disable_confirm', '确认禁用该令牌？')}
        onConfirm={() => handleToggleActive(record, false)}
      >
        <Button
          size="small"
          className={btnClass}
          icon={<PlayCircleOutlined key="icon-play" className="token-toggle-state-icon" />}
          loading={loading}
        />
      </Popconfirm>
    );
  };

  const unavailableReasonLabel = (reason: ApiToken['unavailable_reason']): string | null => {
    switch (reason) {
      case 'arrears': return t('tokens.reason_arrears', '账户欠费');
      case 'no_funds': return t('tokens.reason_no_funds', '无可用额度');
      case 'expired': return t('tokens.reason_expired', '已过期');
      case 'quota_total': return t('tokens.reason_quota_total', '总额度用尽');
      case 'quota_daily': return t('tokens.reason_quota_daily', '今日额度用尽');
      case 'quota_weekly': return t('tokens.reason_quota_weekly', '本周额度用尽');
      case 'quota_monthly': return t('tokens.reason_quota_monthly', '本月额度用尽');
      case 'quota_count': return t('tokens.reason_quota_count', '使用次数用尽');
      default: return null;
    }
  };

  const unavailableReasonTip = (reason: ApiToken['unavailable_reason']): string => {
    switch (reason) {
      case 'arrears':
        return t('tokens.reason_arrears_tip', '账户当前处于欠费状态，调用将被拒绝；充值结清后自动恢复，无需重新开启');
      case 'no_funds':
        return t('tokens.reason_no_funds_tip', '账户当前无可用余额、赠送金、授信或有效卡券，调用将被拒绝；充值或获赠/兑券后自动恢复');
      case 'expired':
        return t('tokens.reason_expired_tip', '该令牌已超过设定的失效时间，调用将被拒绝；可在编辑令牌中延长有效期或改为长期使用');
      default:
        return t('tokens.unavailable_tooltip', '令牌已启用，但当前调用会被拒绝');
    }
  };

  // 状态标签：启用/已禁用（归属人开关）+ 开关开启但调用会被拒绝时的原因标签 / 超 30 天闲置自动关闭标签
  const renderStatusTags = (record: ApiToken, isSystem: boolean) => {
    const isActive = isTokenActive(record);
    const isIdleDisabled = record.is_active === 3;
    const reasonLabel = isActive ? unavailableReasonLabel(record.unavailable_reason) : null;
    const tagStyle: React.CSSProperties = { margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' };
    const mutedTagStyle: React.CSSProperties = {
      ...tagStyle,
      color: isLight ? '#71717a' : '#a1a1aa',
      background: isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.04)',
      borderColor: isLight ? '#e4e4e7' : '#27272a',
    };
    return (
      <>
        <Tag color="default" style={isSystem || isActive ? tagStyle : mutedTagStyle}>
          {isActive ? t('common.active', '启用') : t('common.disabled', '禁用')}
        </Tag>
        {isIdleDisabled && (
          <Tooltip title={t('tokens.reason_inactive_30d_tip', '超过 30 天未调用已自动关闭，使用前请手动重新开启')}>
            <Tag color="default" style={mutedTagStyle}>{t('tokens.reason_inactive_30d', '闲置关闭')}</Tag>
          </Tooltip>
        )}
        {reasonLabel && (
          <Tooltip title={unavailableReasonTip(record.unavailable_reason)}>
            <Tag color="default" style={mutedTagStyle}>{reasonLabel}</Tag>
          </Tooltip>
        )}
      </>
    );
  };

  const executeSave = async (formValues: any, shouldDismissHA: boolean) => {
    let resolvedExpiresAt: string | null = null;
    if (expirationMode === 'days') {
      const daysNum = Math.max(1, Math.floor(Number(formValues.expire_days) || 1));
      resolvedExpiresAt = new Date(Date.now() + daysNum * 86400000).toISOString();
    } else if (expirationMode === 'date') {
      resolvedExpiresAt = pickerDayjsToIso(formValues.expires_at_picker);
    }

    const { expire_days: _unusedDays, expires_at_picker: _unusedPicker, ...restValues } = formValues;
    const baseData: any = {
      ...restValues,
      expires_at: resolvedExpiresAt,
      is_active: formValues.is_active === undefined ? (editingToken ? (isTokenActive(editingToken) ? 1 : 0) : 1) : (formValues.is_active ? 1 : 0),
      quota_limit: (!limitQuotaEnabled || formValues.quota_limit === undefined || formValues.quota_limit === null) ? -1 : formValues.quota_limit,
      daily_quota_limit: (!periodicQuotaEnabled || formValues.daily_quota_limit === undefined || formValues.daily_quota_limit === null) ? -1 : formValues.daily_quota_limit,
      weekly_quota_limit: (!periodicQuotaEnabled || formValues.weekly_quota_limit === undefined || formValues.weekly_quota_limit === null) ? -1 : formValues.weekly_quota_limit,
      monthly_quota_limit: (!periodicQuotaEnabled || formValues.monthly_quota_limit === undefined || formValues.monthly_quota_limit === null) ? -1 : formValues.monthly_quota_limit,
      quota_billing_mode: Number(formValues.quota_billing_mode) === 1 ? 1 : 0,
      usage_limit: (!usageLimitEnabled || formValues.usage_limit === undefined || formValues.usage_limit === null) ? -1 : Math.max(0, Math.floor(Number(formValues.usage_limit))),
      rps_limit: (formValues.rps_limit === undefined || formValues.rps_limit === null) ? 0 : formValues.rps_limit,
      rpm_limit: (formValues.rpm_limit === undefined || formValues.rpm_limit === null) ? 0 : formValues.rpm_limit,
      allowed_ips: ipFilterEnabled && Array.isArray(formValues.allowed_ips)
        ? formValues.allowed_ips.map((ip: string) => String(ip).trim()).filter(Boolean).join(',')
        : '',
      // 创作中心标识仅由创作中心创建令牌时自动写入；令牌管理页创建恒为 0，编辑时保留原值
      only_playground: editingToken ? editingToken.only_playground : 0,
      only_playground_2026: editingToken ? editingToken.only_playground_2026 : 0,
      high_availability: formValues.high_availability ? 1 : 0,
      hosting_route_mode: isHostingPluginEnabled ? Number(formValues.hosting_route_mode ?? 0) : undefined,
      hosting_route_id:
        isHostingPluginEnabled && Number(formValues.hosting_route_mode ?? 0) > 0
          ? (formValues.hosting_route_id ?? null)
          : null,
      allowed_models: enableModelFilter
        ? (Array.isArray(formValues.allowed_models)
            ? formValues.allowed_models.map((m: string) => String(m).trim()).filter(Boolean)
            : [])
        : [],
    };

    try {
      await runWithTotpRetry(async (totpCode, cred) => {
        const headers = buildSensitiveGuardHeaders(cred);
        const data = totpCode ? { ...baseData, totp_code: totpCode } : baseData;
        const reqCfg = { skipErrorHandler: true, ...(headers ? { headers } : {}) };
        const res = editingToken
          ? await (tokenClient as any).put(`/tokens/${editingToken.id}`, data, reqCfg)
          : await (tokenClient as any).post('/tokens', data, reqCfg);
        if (shouldDismissHA) {
          const tokenId = editingToken?.id ?? res?.id;
          if (tokenId) localStorage.setItem(`ha_confirm_dismiss_${tokenId}`, 'true');
        }
        // 新建响应后端已一次性返回完整明文，初次创建直接展开明文并支持免验证一键复制
        if (!editingToken && typeof res?.id === 'number') {
          const plainKey = typeof res?.token_key === 'string' ? res.token_key.trim() : '';
          if (plainKey && !plainKey.includes('*')) {
            setCreatedPlainKeys((prev) => ({ ...prev, [res.id]: plainKey }));
          }
        }
        message.success(t('common.success'));
        setIsModalVisible(false);
        await fetchTokens();
        if (!editingToken && pendingMarketingReturn) {
          setPreferredMarketingTokenId(typeof res?.id === 'number' ? res.id : undefined);
          setActiveMarketingMode(pendingMarketingReturn.mode);
          setActiveMarketingItem(pendingMarketingReturn.item);
          setPendingMarketingReturn(null);
        }
      });
    } finally {
      setSaving(false);
    }
  };

  const handleSave = async (values: { allowed_models?: string[]; allowed_ips?: string[]; [key: string]: unknown }) => {
    const isDismissed = editingToken && localStorage.getItem(`ha_confirm_dismiss_${editingToken.id}`) === 'true';
    const isAlreadyHAEnabled = editingToken?.high_availability === 1 || (editingToken?.high_availability as unknown) === true;

    if (values.high_availability && !isAlreadyHAEnabled && !isDismissed) {
      setTempValues(values);
      setHaConfirmDismiss(false);
      setIsHAConfirmModalOpen(true);
    } else {
      executeSave(values, false);
    }
  };

  // 展示与复制共用二次验证：已绑定 2FA、手机号或邮箱之一，通过后在免验窗口内不再重复验证；
  // 初次新建的令牌明文默认展开，手动点击隐藏后即清除内存明文，后续再看需走二次验证。
  const handleRevealClick = (tokenId: number) => {
    if (getVisiblePlainKey(tokenId)) {
      clearVisiblePlainKey(tokenId);
      return;
    }
    void runWithPlainKey(
      tokenId,
      (plainKey) => {
        setRevealedKeys(prev => ({ ...prev, [tokenId]: plainKey }));
        message.success(t('tokens.key_revealed', '密钥已展示'));
      },
      isAdmin,
    );
  };

  // 渲染密钥列内容（桌面端）
  const renderTokenKey = (key: string, record: ApiToken) => {
    const isSystem = isSystemDedicatedToken(record);
    const isModelSource = isModelSourceToken(record);
    const isForeign = isForeignTeamToken(record, user?.id);
    const canAccessPlainKey = !isSystem && !isModelSource && !isForeign;
    const visiblePlainKey = canAccessPlainKey ? getVisiblePlainKey(record.id) : undefined;
    const isRevealed = !!visiblePlainKey;
    return (
      <div style={{
        display: 'flex',
        alignItems: 'center',
        width: 'max-content',
      }}>
        {isRevealed ? (
          <Text
            style={{ fontFamily: 'monospace', fontSize: 13, color: themeToken.colorText, letterSpacing: '0.5px', userSelect: 'all' }}
          >
            {visiblePlainKey}
          </Text>
        ) : (
          <Text style={{ fontFamily: 'monospace', fontSize: 13, color: isSystem ? (isLight ? '#71717a' : '#a1a1aa') : themeToken.colorText, letterSpacing: '0.5px' }}>
            {key.length > 16 ? (
              <>
                {key.substring(0, 10)}<span style={{ color: isSystem ? (isLight ? '#a1a1aa' : '#52525b') : '#666', margin: '0 4px' }}>••••••••</span>{key.substring(key.length - 6)}
              </>
            ) : (
              key
            )}
          </Text>
        )}
        {canAccessPlainKey && (
          <>
            <Tooltip title={copiedId === record.id ? t('tokens.copied', '已复制!') : t('tokens.copy_hint')}>
              <Button 
                type="text" 
                icon={copiedId === record.id ? <CheckOutlined style={{ color: themeToken.colorText }} /> : <CopyOutlined />} 
                size="small" 
                onClick={() => void handleCopy(record.id)} 
                style={{ color: copiedId === record.id ? themeToken.colorText : '#888', marginLeft: 8 }} 
              />
            </Tooltip>
            <Tooltip title={isRevealed ? t('tokens.hide_key', '隐藏密钥') : t('tokens.view_key', '查看完整密钥')}>
              <Button 
                type="text" 
                icon={isRevealed ? <EyeInvisibleOutlined /> : <EyeOutlined />} 
                size="small" 
                onClick={() => handleRevealClick(record.id)} 
                style={{ color: isRevealed ? themeToken.colorText : '#888' }} 
              />
            </Tooltip>
          </>
        )}
      </div>
    );
  };

  const renderTokenQuotaRings = (record: ApiToken) => {
    const isSystem = isSystemDedicatedToken(record);
    const { dailyUsed, weeklyUsed, monthlyUsed } = getPeriodicUsed(record, quotaTz);
    const fmt = (n: number, isCount?: boolean) => (isCount ? String(Math.floor(n)) : (Number.isInteger(n) ? String(n) : n.toFixed(6)));
    const items: {
      key: 'total' | 'month' | 'week' | 'day' | 'count';
      label: string;
      tipLabel: string;
      used: number;
      limit: number;
      isCount?: boolean;
    }[] = [
      { key: 'total', label: t('tokens.quota_ring_total', '总'), tipLabel: t('tokens.limit'), used: record.quota_used || 0, limit: record.quota_limit ?? -1 },
      { key: 'month', label: t('tokens.quota_ring_month', '月'), tipLabel: t('tokens.monthly_cap'), used: monthlyUsed, limit: record.monthly_quota_limit ?? -1 },
      { key: 'week', label: t('tokens.quota_ring_week', '周'), tipLabel: t('tokens.weekly_cap'), used: weeklyUsed, limit: record.weekly_quota_limit ?? -1 },
      { key: 'day', label: t('tokens.quota_ring_day', '日'), tipLabel: t('tokens.daily_cap'), used: dailyUsed, limit: record.daily_quota_limit ?? -1 },
      { key: 'count', label: t('tokens.quota_ring_count', '次'), tipLabel: t('tokens.usage_count_limit', '按次使用限制'), used: record.usage_used || 0, limit: record.usage_limit ?? -1, isCount: true },
    ];
    const hasAnyConfigured = items.some((item) => item.limit >= 0);

    const slotWidth = 28;
    const ringSize = 24;
    const ringStroke = 5;
    const slotStyle: React.CSSProperties = {
      width: slotWidth,
      display: 'flex',
      flexDirection: 'column',
      alignItems: 'center',
      gap: 1,
      lineHeight: 1,
    };
    const labelStyle: React.CSSProperties = {
      fontSize: 9,
      color: isLight ? 'rgba(0,0,0,0.4)' : 'rgba(255,255,255,0.45)',
      lineHeight: 1,
      transform: 'scale(0.92)',
      maxWidth: slotWidth,
      overflow: 'hidden',
      textOverflow: 'ellipsis',
      whiteSpace: 'nowrap',
    };

    return (
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: `repeat(5, ${slotWidth}px)`,
          gap: 3,
          alignItems: 'center',
          justifyContent: 'start',
          width: 152,
        }}
      >
        {items.map((item, index) => {
          const configured = item.limit >= 0;
          const showUnlimited = !hasAnyConfigured && index === 0;
          const showRing = configured || showUnlimited;

          if (!showRing) {
            return (
              <div key={item.key} style={{ ...slotStyle, visibility: 'hidden' }} aria-hidden>
                <div style={{ width: ringSize, height: ringSize }} />
                <span style={labelStyle}>{item.label}</span>
              </div>
            );
          }

          const pct = configured ? quotaRingPercent(item.used, item.limit) : 0;
          const modeSuffix = !item.isCount && record.quota_billing_mode === 1
            ? ` · ${t('tokens.quota_mode_original_tag', '按模型原价统计')}`
            : '';
          const tip = (showUnlimited
            ? `${t('tokens.limit')}: ${fmt(item.used)} / ∞ (${t('tokens.unlimited')})`
            : `${item.tipLabel}: ${fmt(item.used, item.isCount)} / ${fmt(item.limit, item.isCount)} (${pct}%)`) + modeSuffix;
          const stroke = isSystem
            ? (isLight ? '#a1a1aa' : 'rgba(255,255,255,0.3)')
            : (showUnlimited
              ? (isLight ? '#a1a1aa' : 'rgba(255,255,255,0.28)')
              : (pct >= 100
                ? (isLight ? '#09090b' : '#fafafa')
                : (isLight ? '#3f3f46' : '#d4d4d8')));

          return (
            <Tooltip key={item.key} title={tip}>
              <div style={slotStyle}>
                <Progress
                  type="circle"
                  percent={showUnlimited ? 100 : pct}
                  size={ringSize}
                  strokeWidth={ringStroke}
                  strokeColor={stroke}
                  trailColor={isLight ? '#e4e4e7' : 'rgba(255,255,255,0.12)'}
                  format={() => (
                    <span
                      style={{
                        fontSize: showUnlimited ? 9 : 8,
                        fontWeight: 600,
                        color: isLight ? 'rgba(0,0,0,0.72)' : 'rgba(255,255,255,0.88)',
                        lineHeight: 1,
                      }}
                    >
                      {showUnlimited ? '∞' : `${pct}%`}
                    </span>
                  )}
                />
                <span style={labelStyle}>{showUnlimited ? t('tokens.quota_ring_unlimited', '无限') : item.label}</span>
              </div>
            </Tooltip>
          );
        })}
      </div>
    );
  };

  const columns = [
    {
      title: t('tokens.kid'),
      dataIndex: 'kid',
      key: 'kid',
      width: 110,
      render: (kid: string) => kid ? <Tag color="default" style={{ fontFamily: 'monospace', fontSize: 12, margin: 0, padding: '0 5px', lineHeight: '18px' }}>{kid}</Tag> : <Text type="secondary">-</Text>,
    },
    {
      title: t('tokens.name'),
      dataIndex: 'name',
      key: 'name',
      sorter: (a: ApiToken, b: ApiToken) => a.name.localeCompare(b.name),
      render: (text: string, record: ApiToken) => {
        const isSystem = isSystemDedicatedToken(record);
        const isModelSource = isModelSourceToken(record);
        const isPlayground = record.only_playground === 1;
        const isPlayground2026 = record.only_playground_2026 === 1;
        const isHA = record.high_availability === 1 || (record.high_availability as any) === true;
        const scopeLabel = isModelSource
          ? t('tokens.model_source_only', '仅模型源插件')
          : isPlayground && isPlayground2026
            ? t('tokens.playground_both')
            : isPlayground2026
              ? t('tokens.playground_2026_only')
              : isPlayground
                ? t('tokens.playground_only')
                : t('tokens.general');
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 3 }}>
            <Text strong style={{ color: isSystem ? (isLight ? '#71717a' : '#a1a1aa') : undefined, lineHeight: '18px' }}>{text}</Text>
            <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: 4, lineHeight: 1 }}>
              <Tag color="default" style={{ margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' }}>
                {scopeLabel}
              </Tag>
              {isPlayground2026DedicatedToken(record) && (
                <Tag color="default" style={{ margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' }}>
                  {t('tokens.playground_2026_dedicated', '系统专用')}
                </Tag>
              )}
              {isMobileAppToken(record) && (
                <Tag color="default" style={{ margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' }}>
                  {t('tokens.mobile_app_dedicated', '移动端专用')}
                </Tag>
              )}
              {isModelSource && (
                <Tag color="default" style={{ margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' }}>
                  {t('tokens.model_source_dedicated', '插件专用')}
                </Tag>
              )}
              {isHA && (
                <Tag color="default" style={{ margin: 0, fontSize: '11px', padding: '0 4px', lineHeight: '16px' }}>
                  HA
                </Tag>
              )}
              {renderStatusTags(record, isSystem)}
            </div>
          </div>
        );
      },
    },
    {
      title: t('tokens.key'),
      dataIndex: 'token_key',
      key: 'token_key',
      render: (key: string, record: ApiToken) => renderTokenKey(key, record),
    },
    {
      title: t('tokens.usage_quota'),
      key: 'usage',
      width: 150,
      sorter: (a: ApiToken, b: ApiToken) => a.quota_used - b.quota_used,
      render: (record: ApiToken) => renderTokenQuotaRings(record),
    },
    {
      title: t('tokens.limits'),
      key: 'limits',
      render: (record: ApiToken) => (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
          <Text type="secondary" style={{ fontSize: 12, lineHeight: '16px', whiteSpace: 'nowrap' }}>RPS: {record.rps_limit || '∞'}</Text>
          <Text type="secondary" style={{ fontSize: 12, lineHeight: '16px', whiteSpace: 'nowrap' }}>RPM: {record.rpm_limit || '∞'}</Text>
        </div>
      ),
    },
    {
      title: t('tokens.time_info', '时间信息'),
      key: 'times',
      sorter: (a: ApiToken, b: ApiToken) => dayjs(a.created_at).unix() - dayjs(b.created_at).unix(),
      render: (record: ApiToken) => {
        const expUtc = parseApiTimeAsUtc(record.expires_at);
        const expired = !!expUtc && expUtc.getTime() < Date.now();
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Text type="secondary" style={{ fontSize: 12, lineHeight: '16px', whiteSpace: 'nowrap' }}>
              {t('tokens.created_at', '创建: ')}{dayjs(record.created_at).format('YYYY-MM-DD HH:mm')}
            </Text>
            <Text
              type="secondary"
              style={{
                fontSize: 12,
                lineHeight: '16px',
                whiteSpace: 'nowrap',
                color: expired ? '#ef4444' : undefined,
              }}
            >
              {t('tokens.expires_at_prefix', '到期: ')}
              {expUtc ? dayjs(expUtc).format('YYYY-MM-DD HH:mm') : t('tokens.never_expire', '长期使用')}
            </Text>
            <Text type="secondary" style={{ fontSize: 12, lineHeight: '16px', whiteSpace: 'nowrap' }}>
              {t('tokens.last_used_at', '最后使用: ')}{record.last_used_at ? record.last_used_at : t('tokens.never_used', '从未')}
            </Text>
          </div>
        );
      },
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: unknown, record: ApiToken) => {
        const isSystem = isSystemDedicatedToken(record);
        const isForeign = isForeignTeamToken(record, user?.id);
        return (
          <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
            {canEditTokens && renderActiveSwitch(record)}
            <Button size="small" icon={<PieChartOutlined />} onClick={() => handleShowDetails(record)} />
            {canEditTokens && (
              isSystem ? (
                <Tooltip title={t('tokens.system_dedicated_locked', `${record.name || '系统'} 专用密钥不可修改或删除`)}>
                  <Button size="small" icon={<LockOutlined />} disabled />
                </Tooltip>
              ) : (
                <>
                  {!isForeign && (
                    <Tooltip title={maintenanceMode ? t('tokens.maintenance_edit_disabled', '站点维护中，仅支持启停或删除已有令牌，暂不支持编辑令牌配置') : undefined}>
                      <Button size="small" icon={<EditOutlined />} disabled={maintenanceMode} onClick={() => handleEdit(record)} />
                    </Tooltip>
                  )}
                  <Popconfirm title={t('common.confirm_delete')} onConfirm={() => handleDelete(record.id)}>
                    <Button size="small" icon={<DeleteOutlined />} />
                  </Popconfirm>
                </>
              )
            )}
          </div>
        );
      },
    },
  ];

  return (
    <Card 
      variant="borderless" 
      style={{ 
        minHeight: '60vh', 
        display: 'flex', 
        flexDirection: 'column',
        background: 'transparent', 
        boxShadow: 'none'
      }} 
      styles={{ body: { flex: 1, display: 'flex', flexDirection: 'column', padding: screens.xs ? 0 : (isModalVisible ? '16px 0 24px' : '16px 24px 24px') } }}
    >
      <style>{`
        .system-dedicated-token-row {
          opacity: 0.72;
        }
        .system-dedicated-token-row td {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.025)'} !important;
          filter: grayscale(100%);
        }
        .system-dedicated-token-row:hover td {
          background-color: ${isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.045)'} !important;
        }

        /* 紧凑表格内边距与行间距优化（严格排除测量行以防止产生黑色空行间隙） */
        .tokens-compact-table.ant-table-wrapper .ant-table-thead > tr > th {
          padding: 6px 10px !important;
          line-height: 1.4 !important;
        }
        .tokens-compact-table.ant-table-wrapper .ant-table-tbody > tr:not(.ant-table-measure-row) > td {
          padding: 5px 10px !important;
          line-height: 1.35 !important;
          vertical-align: middle !important;
        }
        .tokens-compact-table.ant-table-wrapper .ant-table-measure-row,
        .tokens-compact-table.ant-table-wrapper .ant-table-measure-row td,
        .tokens-compact-table.ant-table-wrapper tr.ant-table-measure-row,
        .tokens-compact-table.ant-table-wrapper tr.ant-table-measure-row td,
        .tokens-compact-table.ant-table-wrapper tr.ant-table-measure-row .ant-table-cell {
          padding: 0 !important;
          height: 0 !important;
          min-height: 0 !important;
          font-size: 0 !important;
          line-height: 0 !important;
          border: none !important;
          visibility: hidden !important;
        }

        /* 令牌列表底部最后一行左右圆角与表头圆角对齐 */
        .tokens-compact-table.ant-table-wrapper .ant-table,
        .tokens-compact-table.ant-table-wrapper .ant-table-container {
          border-radius: ${themeToken.borderRadius}px !important;
          overflow: hidden !important;
        }
        .tokens-compact-table.ant-table-wrapper .ant-table-tbody > tr.ant-table-row:last-child > td:first-child,
        .tokens-compact-table.ant-table-wrapper .ant-table-tbody > tr:not(.ant-table-measure-row):last-child > td:first-child {
          border-bottom-left-radius: ${themeToken.borderRadius}px !important;
          border-end-start-radius: ${themeToken.borderRadius}px !important;
        }
        .tokens-compact-table.ant-table-wrapper .ant-table-tbody > tr.ant-table-row:last-child > td:last-child,
        .tokens-compact-table.ant-table-wrapper .ant-table-tbody > tr:not(.ant-table-measure-row):last-child > td:last-child {
          border-bottom-right-radius: ${themeToken.borderRadius}px !important;
          border-end-end-radius: ${themeToken.borderRadius}px !important;
        }

        /* 醒目创建令牌按钮动效 */
        .create-token-action-btn {
          position: relative !important;
          overflow: hidden !important;
          transition: all 0.25s cubic-bezier(0.4, 0, 0.2, 1) !important;
          animation: tokenBtnPulse 2.8s ease-in-out infinite;
        }
        .create-token-action-btn::after {
          content: '';
          position: absolute;
          top: -50%;
          left: -75%;
          width: 50%;
          height: 200%;
          background: linear-gradient(
            90deg,
            transparent,
            rgba(255, 255, 255, ${isLight ? '0.35' : '0.5'}),
            transparent
          );
          transform: rotate(25deg);
          animation: tokenBtnShimmer 3s cubic-bezier(0.4, 0, 0.2, 1) infinite;
          pointer-events: none;
        }
        .create-token-action-btn:hover {
          transform: translateY(-1.5px) !important;
          box-shadow: 0 6px 18px ${isLight ? 'rgba(0, 0, 0, 0.28)' : 'rgba(255, 255, 255, 0.22)'} !important;
        }
        .create-token-action-btn:active {
          transform: translateY(0) !important;
        }
        .create-token-action-btn .anticon-key {
          display: inline-block;
          animation: tokenKeyWiggle 3.2s ease-in-out infinite;
        }
        @keyframes tokenBtnPulse {
          0%, 100% {
            box-shadow: 0 0 0 0 ${isLight ? 'rgba(9, 9, 11, 0.2)' : 'rgba(255, 255, 255, 0.25)'}, 0 2px 6px rgba(0, 0, 0, 0.08);
          }
          50% {
            box-shadow: 0 0 0 5px ${isLight ? 'rgba(9, 9, 11, 0.08)' : 'rgba(255, 255, 255, 0.12)'}, 0 4px 16px ${isLight ? 'rgba(0, 0, 0, 0.22)' : 'rgba(255, 255, 255, 0.24)'};
          }
        }
        @keyframes tokenBtnShimmer {
          0% {
            left: -75%;
            opacity: 0;
          }
          15% {
            opacity: 1;
          }
          45% {
            left: 140%;
            opacity: 0.85;
          }
          46%, 100% {
            left: 140%;
            opacity: 0;
          }
        }
        @keyframes tokenKeyWiggle {
          0%, 80%, 100% {
            transform: rotate(0deg);
          }
          85% {
            transform: rotate(-12deg);
          }
          90% {
            transform: rotate(10deg);
          }
          95% {
            transform: rotate(-6deg);
          }
        }

        /* 操作列启用/禁用令牌切换按钮动效 */
        .token-toggle-active-btn {
          transition:
            transform 0.18s ease-out,
            border-color 0.2s ease,
            background-color 0.2s ease,
            color 0.2s ease,
            box-shadow 0.2s ease !important;
        }
        .token-toggle-active-btn.is-disabled {
          color: ${isLight ? '#a1a1aa' : '#71717a'} !important;
          border-color: ${isLight ? '#e4e4e7' : '#27272a'} !important;
          background: transparent !important;
        }
        .token-toggle-active-btn.is-disabled:not(:disabled):hover {
          color: ${isLight ? '#09090b' : '#fafafa'} !important;
          border-color: ${isLight ? '#d4d4d8' : '#3f3f46'} !important;
          background: ${isLight ? '#f4f4f5' : '#18181b'} !important;
        }
        .token-toggle-active-btn:not(:disabled):hover {
          transform: scale(1.03);
        }
        .token-toggle-active-btn:not(:disabled):active {
          transform: scale(0.96);
        }
        .token-toggle-active-btn .token-toggle-state-icon {
          display: inline-flex;
          transition: transform 0.18s ease-out;
        }
        .token-toggle-active-btn:not(:disabled):hover .token-toggle-state-icon {
          transform: scale(1.04);
        }
        .token-toggle-active-btn.is-just-toggled-on {
          animation: tokenTogglePulseOn 0.36s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .token-toggle-active-btn.is-just-toggled-off {
          animation: tokenTogglePulseOff 0.36s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .token-toggle-active-btn.is-just-toggled-on .token-toggle-state-icon {
          animation: tokenToggleIconFlipOn 0.32s cubic-bezier(0.22, 1, 0.36, 1);
        }
        .token-toggle-active-btn.is-just-toggled-off .token-toggle-state-icon {
          animation: tokenToggleIconFlipOff 0.32s cubic-bezier(0.22, 1, 0.36, 1);
        }
        @keyframes tokenTogglePulseOn {
          0% {
            transform: scale(0.95);
            box-shadow: 0 0 0 0 ${isLight ? 'rgba(24, 24, 27, 0.22)' : 'rgba(250, 250, 250, 0.24)'};
          }
          50% {
            transform: scale(1.03);
            box-shadow: 0 0 0 3px ${isLight ? 'rgba(24, 24, 27, 0)' : 'rgba(250, 250, 250, 0)'};
          }
          100% {
            transform: scale(1);
            box-shadow: 0 0 0 0 rgba(0, 0, 0, 0);
          }
        }
        @keyframes tokenTogglePulseOff {
          0% {
            transform: scale(0.95);
            box-shadow: 0 0 0 0 rgba(161, 161, 170, 0.24);
          }
          50% {
            transform: scale(1.03);
            box-shadow: 0 0 0 3px rgba(161, 161, 170, 0);
          }
          100% {
            transform: scale(1);
            box-shadow: 0 0 0 0 rgba(161, 161, 170, 0);
          }
        }
        @keyframes tokenToggleIconFlipOn {
          0% {
            opacity: 0.45;
            transform: scale(0.78) rotate(-24deg);
          }
          70% {
            opacity: 1;
            transform: scale(1.04) rotate(0deg);
          }
          100% {
            opacity: 1;
            transform: scale(1) rotate(0deg);
          }
        }
        @keyframes tokenToggleIconFlipOff {
          0% {
            opacity: 0.45;
            transform: scale(0.78) rotate(24deg);
          }
          70% {
            opacity: 1;
            transform: scale(1.04) rotate(0deg);
          }
          100% {
            opacity: 1;
            transform: scale(1) rotate(0deg);
          }
        }

        /* shadcn 风格中央弹窗与按钮 */
        .center-popup-modal .ant-modal-container,
        .center-popup-modal .ant-modal-content {
          background: ${isLight ? '#ffffff' : '#09090b'} !important;
          border: 1px solid ${isLight ? '#e4e4e7' : '#27272a'} !important;
          border-radius: 12px !important;
          padding: 20px 24px !important;
          box-shadow: ${isLight ? '0 12px 32px rgba(0, 0, 0, 0.08)' : '0 16px 40px rgba(0, 0, 0, 0.65)'} !important;
          animation: centerZoomIn 0.22s cubic-bezier(0.16, 1, 0.3, 1) forwards !important;
        }
        @keyframes centerZoomIn {
          0% {
            opacity: 0;
            transform: scale(0.96);
          }
          100% {
            opacity: 1;
            transform: scale(1);
          }
        }
        .center-popup-modal .ant-modal-header {
          background: transparent !important;
          border-bottom: none !important;
          padding: 0 !important;
          margin-bottom: 14px !important;
        }
        .center-popup-modal .ant-modal-body {
          background: transparent !important;
          border: none !important;
          padding: 0 !important;
        }
        .center-popup-modal .ant-modal-close {
          top: 18px !important;
          inset-inline-end: 18px !important;
          width: 28px !important;
          height: 28px !important;
          border-radius: 6px !important;
          color: ${isLight ? '#71717a' : '#a1a1aa'} !important;
          border: none !important;
          outline: none !important;
          box-shadow: none !important;
        }
        .center-popup-modal .ant-modal-close:hover {
          background: ${isLight ? '#f4f4f5' : '#18181b'} !important;
          color: ${isLight ? '#09090b' : '#fafafa'} !important;
        }
        .center-popup-modal .ant-modal-close:focus-visible,
        .center-popup-modal .ant-modal-close:focus {
          outline: none !important;
          box-shadow: none !important;
          border: none !important;
        }
        .shadcn-clear-btn.ant-btn {
          background: ${isLight ? '#ffffff' : '#18181b'} !important;
          border: 1px solid ${isLight ? '#e4e4e7' : '#27272a'} !important;
          color: ${isLight ? '#3f3f46' : '#a1a1aa'} !important;
          border-radius: 6px !important;
          box-shadow: none !important;
          font-weight: 500 !important;
          transition: all 0.15s ease !important;
        }
        .shadcn-clear-btn.ant-btn:hover:not(:disabled) {
          background: ${isLight ? '#f4f4f5' : '#27272a'} !important;
          border-color: ${isLight ? '#d4d4d8' : '#3f3f46'} !important;
          color: ${isLight ? '#09090b' : '#fafafa'} !important;
        }
        .shadcn-clear-btn.ant-btn:active:not(:disabled) {
          background: ${isLight ? '#e4e4e7' : '#3f3f46'} !important;
        }
      `}</style>
      {!isModalVisible ? (
        <>
          {loading && tokens.length === 0 ? (
        <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          <Spin size="large" />
        </div>
      ) : tokens.length === 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', flex: 1 }}>
          <div style={{ marginBottom: 48 }}>
             <Title level={screens.xs ? 4 : 2} style={{ margin: 0, marginBottom: 8, display: 'flex', alignItems: 'baseline' }}>
               {t('tokens.title')}
               <Text type="secondary" style={{ fontSize: 14, marginLeft: 12, fontWeight: 'normal' }}>{t('tokens.subtitle')}</Text>
             </Title>
             <div style={{ marginTop: 16, display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', gap: 12, background: isLight ? '#f5f5f5' : 'rgba(255,255,255,0.04)', padding: '8px 16px', borderRadius: 8, border: `1px solid ${isLight ? '#e5e5e5' : '#333'}` }}>
                <Text type="secondary" style={{ fontSize: 13, fontWeight: 500, whiteSpace: 'nowrap' }}>{t('tokens.api_base_url', 'API Base URL:')}</Text>
                <Text 
                  style={{ fontFamily: 'monospace', fontSize: 14, fontWeight: 'bold', color: themeToken.colorText, wordBreak: 'break-all' }}
                  copyable={{ 
                    text: baseUrl,
                    icon: [
                      <CopyOutlined key="copy-icon" style={{ color: themeToken.colorTextSecondary }} />,
                      <CheckOutlined key="copied-icon" style={{ color: themeToken.colorText }} />
                    ]
                  }}
                >
                  {baseUrl}
                </Text>
             </div>
             {renderTokenMarketingBar()}
          </div>
          
          <div style={{ flex: 1, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', paddingBottom: '10vh' }}>
             <div style={{
                width: 48, 
                height: 48, 
                background: 'rgba(255, 255, 255, 0.08)',
                borderRadius: 12,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                marginBottom: 24,
                boxShadow: '0 2px 8px rgba(0,0,0,0.1)'
             }}>
               <KeyOutlined style={{ fontSize: 24, color: themeToken.colorText }} />
             </div>
             <Title level={4} style={{ margin: 0, marginBottom: 12 }}>{t('tokens.empty_title')}</Title>
             <Text type="secondary" style={{ marginBottom: 24 }}>{t('tokens.empty_desc')}</Text>
             {canEditTokens && (
               <Tooltip title={maintenanceMode ? t('tokens.maintenance_create_disabled', '站点维护中，暂不支持创建新的令牌') : undefined}>
                 <Button type="primary" size="large" className="create-token-action-btn" disabled={maintenanceMode} onClick={handleAdd} style={{ padding: '0 32px' }}>
                    {t('tokens.create')}
                 </Button>
               </Tooltip>
             )}
          </div>
        </div>
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', flex: 1 }}>
          <div style={{ marginBottom: 20 }}>
            <Title level={screens.xs ? 4 : 2} style={{ margin: 0, display: 'flex', alignItems: 'baseline' }}>
              {t('tokens.title')}
              <Text type="secondary" style={{ fontSize: 13, marginLeft: 12, fontWeight: 'normal' }}>{t('tokens.subtitle')}</Text>
            </Title>
            <div style={{ marginTop: 12, display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 12 }}>
              <div style={{ display: 'inline-flex', alignItems: 'center', flexWrap: 'wrap', gap: 12, background: isLight ? '#f5f5f5' : 'rgba(255,255,255,0.04)', padding: '8px 16px', borderRadius: 8, border: `1px solid ${isLight ? '#e5e5e5' : '#333'}` }}>
                <Text type="secondary" style={{ fontSize: 13, fontWeight: 500, whiteSpace: 'nowrap' }}>{t('tokens.api_base_url', 'API Base URL:')}</Text>
                <Text 
                  style={{ fontFamily: 'monospace', fontSize: 14, fontWeight: 'bold', color: themeToken.colorText, wordBreak: 'break-all' }}
                  copyable={{ 
                    text: baseUrl,
                    icon: [
                      <CopyOutlined key="copy-icon" style={{ color: themeToken.colorTextSecondary }} />,
                      <CheckOutlined key="copied-icon" style={{ color: themeToken.colorText }} />
                    ]
                  }}
                >
                  {baseUrl}
                </Text>
              </div>
              {canEditTokens && (
                <Tooltip title={maintenanceMode ? t('tokens.maintenance_create_disabled', '站点维护中，暂不支持创建新的令牌') : undefined}>
                  <Button
                    type="primary"
                    className="create-token-action-btn"
                    icon={<KeyOutlined style={{ fontSize: '15px' }} />}
                    disabled={maintenanceMode}
                    onClick={handleAdd}
                    style={{
                      borderRadius: '6px',
                      background: isLight ? '#09090b' : '#fafafa',
                      color: isLight ? '#ffffff' : '#09090b',
                      border: 'none',
                      fontSize: '14px',
                      fontWeight: 500,
                      height: '38px',
                      padding: '0 16px',
                      display: 'inline-flex',
                      alignItems: 'center',
                      opacity: maintenanceMode ? 0.5 : 1,
                    }}
                  >
                    {t('tokens.create_api_token')}
                  </Button>
                </Tooltip>
              )}
            </div>
            {maintenanceMode && (
              <Alert
                type="warning"
                showIcon
                style={{ marginTop: 12 }}
                title={t(
                  'tokens.maintenance_banner',
                  '站点当前处于关站维护模式：您可正常查看、复制、启停与删除已有令牌，已分发密钥的 API 调用不受影响；暂不支持新建或编辑令牌。',
                )}
              />
            )}
            {renderTokenMarketingBar()}
          </div>

          {screens.xs ? (
            <MobileCardList
              dataSource={tokens}
              loading={loading}
              rowKey="id"
              compact={true}
              gap={7}
              pagination={tokens.length < 20 ? false : listPagination()}
              renderCard={(record: any) => {
                const isSystem = isSystemDedicatedToken(record);
                const isModelSource = isModelSourceToken(record);
                const isForeign = isForeignTeamToken(record, user?.id);
                const canAccessPlainKey = !isSystem && !isModelSource && !isForeign;
                const visiblePlainKey = canAccessPlainKey ? getVisiblePlainKey(record.id) : undefined;
                const isRevealed = !!visiblePlainKey;
                const displayedKey = visiblePlainKey
                  ?? (record.token_key.length > 8 ? `...${record.token_key.slice(-6)}` : record.token_key);

                const cardTitle = (
                  <div style={{ display: 'flex', flexDirection: 'column' }}>
                    <Text
                      ellipsis={isRevealed ? false : { tooltip: false }}
                      style={{
                        fontSize: isRevealed ? 13 : 16,
                        fontWeight: '600',
                        color: isSystem ? (isLight ? '#71717a' : '#a1a1aa') : themeToken.colorText,
                        fontFamily: 'monospace',
                        cursor: canAccessPlainKey ? 'pointer' : 'default',
                        wordBreak: 'break-all',
                        whiteSpace: isRevealed ? 'normal' : 'nowrap',
                        lineHeight: 1.3,
                        display: 'block'
                      }}
                      onClick={canAccessPlainKey ? () => void handleCopy(record.id) : undefined}
                    >
                      {displayedKey}
                    </Text>
                    <Text type="secondary" style={{ fontSize: 12, marginTop: 3, lineHeight: 1.3, fontWeight: 'normal', color: isSystem ? (isLight ? '#71717a' : '#a1a1aa') : undefined }}>
                      {record.name}
                    </Text>
                  </div>
                );

                const cardExtra = (
                  <Space size={2} align="center">
                    {canAccessPlainKey && (
                      <>
                        <Tooltip title={copiedId === record.id ? t('tokens.copied', '已复制!') : t('tokens.copy_hint')}>
                          <Button 
                            type="text" 
                            size="small" 
                            icon={copiedId === record.id ? <CheckOutlined style={{ color: themeToken.colorText }} /> : <CopyOutlined style={{ fontSize: 15 }} />} 
                            onClick={() => void handleCopy(record.id)}
                            style={{ color: copiedId === record.id ? themeToken.colorText : undefined }}
                          />
                        </Tooltip>
                        <Tooltip title={isRevealed ? t('tokens.hide_key', '隐藏密钥') : t('tokens.view_key', '查看完整密钥')}>
                          <Button 
                            type="text" 
                            size="small" 
                            icon={isRevealed ? <EyeInvisibleOutlined style={{ fontSize: 15 }} /> : <EyeOutlined style={{ fontSize: 15 }} />} 
                            onClick={() => handleRevealClick(record.id)}
                            style={{ color: isRevealed ? themeToken.colorText : undefined }}
                          />
                        </Tooltip>
                      </>
                    )}
                    <Link to="/logs">
                      <Tooltip title={t('tokens.view_usage_logs')}>
                        <Button 
                          type="text" 
                          size="small" 
                          icon={<BarChartOutlined style={{ fontSize: 15 }} />} 
                        />
                      </Tooltip>
                    </Link>
                    <Dropdown
                      menu={{
                        items: [
                          {
                            key: 'details',
                            label: t('tokens.quota_details'),
                            icon: <PieChartOutlined />,
                            onClick: () => handleShowDetails(record)
                          },
                          ...(canEditTokens
                            ? [
                                {
                                  key: 'toggle',
                                  label: isTokenActive(record) ? t('tokens.disable_token', '禁用令牌') : t('tokens.enable_token', '启用令牌'),
                                  icon: isTokenActive(record) ? <StopOutlined /> : <PlayCircleOutlined />,
                                  disabled: togglingId === record.id,
                                  onClick: () => {
                                    if (!isTokenActive(record)) {
                                      handleToggleActive(record, true);
                                      return;
                                    }
                                    Modal.confirm({
                                      title: t('tokens.disable_confirm', '确认禁用该令牌？'),
                                      okText: t('common.confirm'),
                                      cancelText: t('common.cancel'),
                                      onOk: () => handleToggleActive(record, false)
                                    });
                                  }
                                },
                                ...(isSystem
                                  ? []
                                  : [
                                      ...(isForeign
                                        ? []
                                        : [
                                            {
                                              key: 'edit',
                                              label: t('tokens.edit_token'),
                                              icon: <EditOutlined />,
                                              disabled: maintenanceMode,
                                              onClick: () => handleEdit(record)
                                            }
                                          ]),
                                      {
                                        key: 'delete',
                                        label: <Text>{t('tokens.delete_token')}</Text>,
                                        icon: <DeleteOutlined />,
                                        onClick: () => {
                                          Modal.confirm({
                                            title: t('common.confirm_delete'),
                                            okText: t('common.confirm'),
                                            okType: 'danger',
                                            cancelText: t('common.cancel'),
                                            onOk: () => handleDelete(record.id)
                                          });
                                        }
                                      }
                                    ]),
                              ]
                            : [])
                        ]
                      }}
                      trigger={['click']}
                    >
                      <Button type="text" size="small" icon={<EllipsisOutlined style={{ fontSize: 15 }} />} />
                    </Dropdown>
                  </Space>
                );

                return (
                  <MobileCard
                    compact={true}
                    style={{
                      background: isLight ? (isSystem ? '#f9fafb' : '#fff') : (isSystem ? '#18181b' : '#141414'),
                      border: isSystem ? (isLight ? '1px dashed #e4e4e7' : '1px dashed #27272a') : 'none',
                      borderRadius: 12,
                      padding: '8px 11px',
                      filter: isSystem ? 'grayscale(100%)' : undefined,
                      opacity: isSystem ? 0.72 : undefined,
                    }}
                    title={cardTitle}
                    extra={cardExtra}
                  >
                    <div style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 3 }}>
                      <CardRow label={t('tokens.kid')} compact={true}>
                        {record.kid ? <Tag color="default" style={{ fontFamily: 'monospace', fontSize: 11, margin: 0 }}>{record.kid}</Tag> : <Text type="secondary">-</Text>}
                      </CardRow>
                      <CardRow label={t('tokens.key_status')} compact={true}>
                        <Space size={4} wrap>{renderStatusTags(record, isSystem)}</Space>
                      </CardRow>
                      <CardRow label={t('tokens.available_quota')} compact={true}>
                        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                          {renderTokenQuotaRings(record)}
                        </div>
                      </CardRow>
                      <CardRow label={t('tokens.usage_scope')} compact={true}>
                        <Space size={4} wrap>
                          <Tag color="default" style={{ fontSize: 11, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                            {isModelSourceToken(record)
                              ? t('tokens.model_source_only', '仅模型源插件')
                              : record.only_playground === 1 && record.only_playground_2026 === 1
                                ? t('tokens.playground_both')
                                : record.only_playground_2026 === 1
                                  ? t('tokens.playground_2026_only')
                                  : record.only_playground === 1
                                    ? t('tokens.playground_only')
                                    : t('tokens.general')}
                          </Tag>
                          {isPlayground2026DedicatedToken(record) && (
                            <Tag color="default" style={{ fontSize: 11, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                              {t('tokens.playground_2026_dedicated', '系统专用')}
                            </Tag>
                          )}
                          {isMobileAppToken(record) && (
                            <Tag color="default" style={{ fontSize: 11, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                              {t('tokens.mobile_app_dedicated', '移动端专用')}
                            </Tag>
                          )}
                          {isModelSourceToken(record) && (
                            <Tag color="default" style={{ fontSize: 11, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                              {t('tokens.model_source_dedicated', '插件专用')}
                            </Tag>
                          )}
                          {(record.high_availability === 1 || (record.high_availability as any) === true) && (
                            <Tag color="default" style={{ fontSize: 11, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                              HA
                            </Tag>
                          )}
                        </Space>
                      </CardRow>
                      <CardRow label={t('tokens.rate_limits')} compact={true}>
                        <Text type="secondary" style={{ fontSize: 12 }}>RPS: {record.rps_limit || '∞'} · RPM: {record.rpm_limit || '∞'}</Text>
                      </CardRow>
                      <CardRow label={t('tokens.expires_label', '有效期')} compact={true}>
                        <Text
                          type="secondary"
                          style={{
                            fontSize: 12,
                            color: isRecordExpired(record.expires_at) ? '#ef4444' : undefined,
                          }}
                        >
                          {record.expires_at && parseApiTimeAsUtc(record.expires_at)
                            ? dayjs(parseApiTimeAsUtc(record.expires_at)).format('YYYY-MM-DD HH:mm')
                            : t('tokens.never_expire', '长期使用')}
                        </Text>
                      </CardRow>
                      <CardRow label={t('tokens.created_date')} compact={true}>
                        <Text type="secondary" style={{ fontSize: 12 }}>{dayjs(record.created_at).format('YYYY-MM-DD')}</Text>
                      </CardRow>
                    </div>
                  </MobileCard>
                );
              }}
            />
          ) : (
            <Table
              className="tokens-compact-table compact-table"
              size="small"
              dataSource={tokens}
              columns={columns}
              rowKey="id"
              loading={loading}
              pagination={tokens.length < 20 ? false : listPagination()}
              scroll={{ x: 'max-content' }}
              rowClassName={(record) => isSystemDedicatedToken(record) ? 'system-dedicated-token-row' : ''}
            />
          )}
        </div>
      )}
        </>
      ) : (
        <div style={{ 
          width: '100%',
          maxWidth: 1200,
          margin: '0 auto',
          padding: screens.xs ? '4px 2px 16px' : '4px 0 24px 0',
          animation: 'fadeIn 0.25s ease'
        }}>
          {/* 注入符合 shadcn 风格的 input 样式与 focus ring */}
          <style>{`
            /* 覆盖 Ant Design 输入框默认聚焦轮廓线 */
            .ant-input.shadcn-input:focus,
            .ant-input-focused.shadcn-input,
            .ant-input-number.shadcn-input:focus,
            .ant-input-number-focused.shadcn-input,
            .ant-picker.shadcn-input.ant-picker-focused,
            .ant-picker.shadcn-input:focus-within,
            .ant-input-affix-wrapper-focused.shadcn-input,
            .ant-input-affix-wrapper.shadcn-input:focus,
            .ant-input-textarea.shadcn-input:focus,
            .ant-input-textarea-focused.shadcn-input {
              border-color: ${isLight ? '#09090b' : '#fafafa'} !important;
              box-shadow: 0 0 0 2px ${isLight ? 'rgba(9, 9, 11, 0.1)' : 'rgba(250, 250, 250, 0.15)'} !important;
              outline: 0 !important;
            }
            
            /* 输入框 Placeholder 样式 */
            .shadcn-input::placeholder,
            .shadcn-input .ant-input::placeholder,
            .shadcn-input .ant-input-number-input::placeholder,
            .shadcn-input .ant-picker-input > input::placeholder {
              color: ${isLight ? '#a1a1aa' : '#52525b'} !important;
              opacity: 1;
            }
            
            /* Antd input 悬浮状态 */
            .ant-input.shadcn-input:hover,
            .ant-input-number.shadcn-input:hover,
            .ant-picker.shadcn-input:hover,
            .ant-input-affix-wrapper.shadcn-input:hover {
              border-color: ${isLight ? '#d4d4d8' : '#3f3f46'} !important;
            }
            
            /* 覆写 antd input addonBefore 背景及边框 */
            .ant-input-group-wrapper.shadcn-input .ant-input-group-addon {
              background-color: ${isLight ? '#fafafa' : '#18181b'} !important;
              border-color: ${isLight ? '#e4e4e7' : '#27272a'} !important;
              border-radius: 6px 0 0 6px !important;
            }
            
            /* 覆写 antd textarea */
            .ant-input-textarea.shadcn-input textarea {
              background: transparent !important;
              color: ${isLight ? '#09090b' : '#fafafa'} !important;
            }
            .ant-input-textarea.shadcn-input textarea:focus {
              border-color: ${isLight ? '#09090b' : '#fafafa'} !important;
              box-shadow: 0 0 0 2px ${isLight ? 'rgba(9, 9, 11, 0.1)' : 'rgba(250, 250, 250, 0.15)'} !important;
            }

            /* 移动端防止 iOS 输入框点击自动缩放 */
            @media (max-width: 575.98px) {
              .shadcn-input input,
              .shadcn-input .ant-input-number-input,
              .shadcn-input .ant-picker-input > input,
              .shadcn-input .ant-select-selection-search-input {
                font-size: 16px !important;
              }
            }
          `}</style>

          {/* 返回按钮与辅助信息 */}
          <div style={{ 
            display: 'flex', 
            alignItems: 'center', 
            justifyContent: 'space-between',
            marginBottom: screens.xs ? '4px' : '8px' 
          }}>
            <Button 
              type="text" 
              icon={<ArrowLeftOutlined style={{ fontSize: screens.xs ? '14px' : '15px' }} />} 
              onClick={handleCancelTokenForm}
              style={{ 
                display: 'inline-flex', 
                alignItems: 'center', 
                color: isLight ? '#71717a' : '#a1a1aa',
                padding: '4px 10px 4px 0',
                height: 'auto',
                fontSize: screens.xs ? '14px' : '15px',
                fontWeight: 500
              }}
            >
              {t('tokens.back_to_list')}
            </Button>
          </div>

          {/* 表单主区域平铺 */}
          <div
            style={{
              padding: screens.xs ? '6px 0 16px 0' : '12px 0 24px 0'
            }}
          >
            {/* 头部说明 */}
            <div style={{ marginBottom: screens.xs ? '20px' : '28px' }}>
              <Title
                level={3}
                style={{
                  margin: '0 0 6px 0',
                  fontSize: screens.xs ? '20px' : '24px',
                  fontWeight: 600,
                  color: isLight ? '#09090b' : '#fafafa',
                  letterSpacing: '-0.3px',
                  lineHeight: 1.3,
                }}
              >
                {editingToken ? t('tokens.edit') : t('tokens.create')}
              </Title>
              <Text style={{ fontSize: screens.xs ? '13px' : '14px', lineHeight: '1.5', display: 'block', color: isLight ? '#71717a' : '#a1a1aa' }}>
                {editingToken 
                  ? t('tokens.edit_desc') 
                  : t('tokens.create_desc')}
              </Text>
            </div>

            <Form form={form} layout="vertical" onFinish={handleSave} onFinishFailed={() => setSaving(false)}>
              
              {/* 区块一：基础配置 */}
              <div style={sectionContainerStyle}>

                <Row gutter={screens.xs ? [12, 14] : 16}>
                  <Col xs={24} sm={12}>
                    <Form.Item 
                      name="name" 
                      label={
                        <span style={{ display: 'inline-flex', alignItems: 'center', whiteSpace: 'nowrap' }}>
                          <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.name')}</Text>
                        </span>
                      } 
                      rules={[
                        { required: true, message: t('tokens.name_required') },
                        { max: 24, message: t('tokens.name_max_length') },
                        {
                          pattern: /^[\p{L}\p{N}\s_-]+$/u,
                          message: t('tokens.name_invalid_chars'),
                        }
                      ]} 
                      initialValue="default"
                      style={{ marginBottom: screens.xs ? 0 : '20px' }}
                    >
                      <Input placeholder="e.g. Project A" size="large" style={inputStyle} className="shadcn-input" maxLength={24} />
                    </Form.Item>
                  </Col>

                  <Col xs={12} sm={6}>
                    <Form.Item 
                      name="rps_limit" 
                      label={
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, whiteSpace: 'nowrap' }}>
                          <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.rps_limit')}</Text>
                          <Tooltip title={t('tokens.rps_limit_tooltip')}>
                            <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px', lineHeight: 1 }}>ⓘ</span>
                          </Tooltip>
                        </span>
                      } 
                      style={{ marginBottom: screens.xs ? '16px' : '20px' }}
                    >
                      <InputNumber min={1} size="large" style={{ ...inputStyle, width: '100%' }} className="shadcn-input" placeholder={t('tokens.unlimited')} />
                    </Form.Item>
                  </Col>

                  <Col xs={12} sm={6}>
                    <Form.Item 
                      name="rpm_limit" 
                      label={
                        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, whiteSpace: 'nowrap' }}>
                          <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.rpm_limit')}</Text>
                          <Tooltip title={t('tokens.rpm_limit_tooltip')}>
                            <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px', lineHeight: 1 }}>ⓘ</span>
                          </Tooltip>
                        </span>
                      } 
                      style={{ marginBottom: screens.xs ? '16px' : '20px' }}
                    >
                      <InputNumber min={1} size="large" style={{ ...inputStyle, width: '100%' }} className="shadcn-input" placeholder={t('tokens.unlimited')} />
                    </Form.Item>
                  </Col>
                </Row>

                {/* 启用/禁用令牌开关（编辑模式） */}
                {editingToken && (
                  <div style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    boxSizing: 'border-box',
                    padding: '8px 0',
                    marginBottom: '12px'
                  }}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '6px', flexWrap: 'wrap' }}>
                        <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>
                          {t('tokens.enable_token', '启用令牌')}
                        </Text>
                        {editingToken.is_active === 3 && (
                          <Tooltip title={t('tokens.reason_inactive_30d_tip', '超过 30 天未调用已自动关闭，使用前请手动重新开启')}>
                            <Tag
                              color="default"
                              style={{
                                margin: 0,
                                fontSize: '11px',
                                padding: '0 4px',
                                lineHeight: '16px',
                                color: isLight ? '#71717a' : '#a1a1aa',
                                background: isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.04)',
                                borderColor: isLight ? '#e4e4e7' : '#27272a',
                              }}
                            >
                              {t('tokens.reason_inactive_30d', '闲置关闭')}
                            </Tag>
                          </Tooltip>
                        )}
                      </div>
                      <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                        {t('tokens.active_status_desc', '开启后该令牌可正常调用接口；关闭后使用该令牌的请求将被拒绝')}
                      </Text>
                    </div>
                    <div style={{ flexShrink: 0 }}>
                      <Form.Item name="is_active" valuePropName="checked" noStyle>
                        <AppSwitch />
                      </Form.Item>
                    </div>
                  </div>
                )}

                {/* 高可用通道开关 */}
                {isHAPluginEnabled && (
                  <div style={{
                    display: 'flex',
                    justifyContent: 'space-between',
                    alignItems: 'center',
                    boxSizing: 'border-box',
                    padding: '8px 0',
                    marginBottom: '12px'
                  }}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                        <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.high_availability_label')}</Text>
                        <Tooltip title={t('tokens.high_availability_tooltip')}>
                          <span style={{ cursor: 'pointer', color: isLight ? '#09090b' : '#fafafa', fontSize: '13px' }}>ⓘ</span>
                        </Tooltip>
                      </div>
                      <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                        {t('tokens.high_availability_desc')}
                      </Text>
                    </div>
                    <div style={{ flexShrink: 0 }}>
                      <Form.Item name="high_availability" valuePropName="checked" noStyle>
                        <AppSwitch />
                      </Form.Item>
                    </div>
                  </div>
                )}

                {isHostingPluginEnabled && (
                  <div style={{ padding: '8px 0', marginBottom: '12px' }}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                      <div>
                        <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>
                          接口托管智能路由模式
                        </Text>
                        <Text style={{ display: 'block', fontSize: '13px', color: isLight ? '#71717a' : '#a1a1aa' }}>
                          选择此令牌调用时是否优先走您自己的托管上游账号路由
                        </Text>
                      </div>
                      <Form.Item name="hosting_route_mode" noStyle>
                        <Select
                          style={{ width: '100%' }}
                          onChange={(v) => setHostingRouteMode(Number(v ?? 0))}
                          options={[
                            { label: '站点公共渠道（默认，正常扣站内余额）', value: 0 },
                            { label: '仅走我的托管路由（BYOK 自用，不回退站点）', value: 1 },
                            { label: '我的托管优先，无可用账号时自动回退站点渠道', value: 2 },
                          ]}
                        />
                      </Form.Item>
                      {hostingRouteMode > 0 && (
                        <Form.Item name="hosting_route_id" noStyle>
                          <Select
                            allowClear
                            style={{ width: '100%' }}
                            placeholder="留空自动使用默认路由组或全部启用托管账号"
                            options={hostingRoutes.map((r) => ({ label: r.name, value: r.id }))}
                          />
                        </Form.Item>
                      )}
                    </div>
                  </div>
                )}

                {/* 令牌有效期设置 */}
                <div style={{
                  padding: '8px 0',
                  marginBottom: '8px',
                }}>
                  <div style={{
                    display: 'flex',
                    flexDirection: screens.xs ? 'column' : 'row',
                    justifyContent: 'space-between',
                    alignItems: screens.xs ? 'stretch' : 'center',
                    gap: screens.xs ? '10px' : '16px',
                  }}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', flex: 1, minWidth: 0 }}>
                      <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>
                        {t('tokens.expiration_label', '令牌有效期')}
                      </Text>
                      <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                        {expirationMode === 'never'
                          ? t('tokens.expiration_never_desc', '当前令牌长期有效，不设到期时间')
                          : expirationMode === 'days'
                            ? t('tokens.expiration_days_desc', '自保存起按输入天数计算失效时间，到期后自动拒绝调用')
                            : t('tokens.expiration_date_desc', '到达指定日期时间后该令牌自动失效')}
                      </Text>
                    </div>

                    <div
                      role="radiogroup"
                      aria-label={t('tokens.expiration_label', '令牌有效期')}
                      style={{
                        display: 'grid',
                        gridTemplateColumns: 'repeat(3, minmax(0, 1fr))',
                        gap: '3px',
                        padding: '3px',
                        borderRadius: '8px',
                        background: isLight ? '#f4f4f5' : '#18181b',
                        border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
                        flexShrink: 0,
                        width: screens.xs ? '100%' : 'auto',
                        minWidth: screens.xs ? undefined : 292,
                      }}
                    >
                      {([
                        { key: 'never' as const, label: t('tokens.expiration_mode_never', '长期使用') },
                        { key: 'days' as const, label: t('tokens.expiration_mode_days', '按天数失效') },
                        { key: 'date' as const, label: t('tokens.expiration_mode_date', '选择失效时间') },
                      ]).map((opt) => {
                        const active = expirationMode === opt.key;
                        return (
                          <button
                            key={opt.key}
                            type="button"
                            role="radio"
                            aria-checked={active}
                            onClick={() => handleExpirationModeChange(opt.key)}
                            style={{
                              border: 'none',
                              outline: 'none',
                              cursor: 'pointer',
                              borderRadius: '6px',
                              height: screens.xs ? 34 : 30,
                              padding: screens.xs ? '0 6px' : '0 10px',
                              fontSize: '12.5px',
                              fontWeight: active ? 600 : 500,
                              whiteSpace: 'nowrap',
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              background: active ? (isLight ? '#ffffff' : '#27272a') : 'transparent',
                              color: active
                                ? (isLight ? '#09090b' : '#fafafa')
                                : (isLight ? '#71717a' : '#a1a1aa'),
                              boxShadow: active
                                ? (isLight ? '0 1px 2px rgba(0,0,0,0.06)' : '0 1px 2px rgba(0,0,0,0.35)')
                                : 'none',
                              transition: 'all 0.16s ease',
                            }}
                          >
                            {opt.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  {expirationMode === 'days' && (
                    <div style={{ animation: 'fadeIn 0.22s ease', marginTop: '12px' }}>
                      <Form.Item
                        name="expire_days"
                        initialValue={30}
                        rules={[
                          { required: true, message: t('tokens.expire_days_required', '请输入有效天数') },
                          { type: 'number', min: 1, max: 36500, message: t('tokens.expire_days_range', '有效天数需在 1 ~ 36500 天之间') },
                        ]}
                        style={{ marginBottom: '8px' }}
                      >
                        <InputNumber
                          min={1}
                          max={36500}
                          precision={0}
                          size="large"
                          suffix={
                            <span style={{ fontSize: 13, color: isLight ? '#71717a' : '#a1a1aa' }}>
                              {t('tokens.days_unit', '天')}
                            </span>
                          }
                          style={{ ...inputStyle, width: '100%' }}
                          className="shadcn-input"
                          placeholder={t('tokens.expire_days_placeholder', '请输入有效天数，例如 30')}
                        />
                      </Form.Item>

                      <div style={{
                        display: 'flex',
                        flexWrap: 'wrap',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: '8px',
                      }}>
                        <div style={{ display: 'flex', flexWrap: 'wrap', gap: '6px' }}>
                          {EXPIRE_DAY_PRESETS.map((preset) => {
                            const selected = Number(watchedExpireDays) === preset;
                            return (
                              <button
                                key={preset}
                                type="button"
                                onClick={() => form.setFieldsValue({ expire_days: preset })}
                                style={{
                                  height: 26,
                                  padding: '0 10px',
                                  fontSize: 12,
                                  fontWeight: selected ? 600 : 500,
                                  borderRadius: 6,
                                  cursor: 'pointer',
                                  border: `1px solid ${selected ? (isLight ? '#09090b' : '#fafafa') : (isLight ? '#e4e4e7' : '#27272a')}`,
                                  background: selected
                                    ? (isLight ? '#09090b' : '#fafafa')
                                    : (isLight ? '#ffffff' : '#141414'),
                                  color: selected
                                    ? (isLight ? '#ffffff' : '#09090b')
                                    : (isLight ? '#52525b' : '#a1a1aa'),
                                  transition: 'all 0.15s ease',
                                }}
                              >
                                {t('tokens.preset_days', '{{count}}天', { count: preset })}
                              </button>
                            );
                          })}
                        </div>

                        {Number(watchedExpireDays) >= 1 && Number(watchedExpireDays) <= 36500 && (
                          <Text style={{ fontSize: 12, color: isLight ? '#71717a' : '#a1a1aa' }}>
                            {t('tokens.expire_preview', '预计失效时间：{{time}}', {
                              time: `${formatApiDateTime(new Date(Date.now() + Math.floor(Number(watchedExpireDays)) * 86400000), 'YYYY-MM-DD HH:mm')}${timedisplayOffsetSuffix()}`,
                            })}
                          </Text>
                        )}
                      </div>
                    </div>
                  )}

                  {expirationMode === 'date' && (
                    <div style={{ animation: 'fadeIn 0.22s ease', marginTop: '12px' }}>
                      <Form.Item
                        name="expires_at_picker"
                        rules={[
                          {
                            validator: async (_, val: dayjs.Dayjs | undefined) => {
                              if (!val || !val.isValid()) {
                                throw new Error(t('tokens.expire_time_required', '请选择失效时间'));
                              }
                              const nextIso = pickerDayjsToIso(val);
                              const origDate = parseApiTimeAsUtc(editingToken?.expires_at);
                              const sameMinuteAsOriginal =
                                !!nextIso &&
                                !!origDate &&
                                Math.floor(new Date(nextIso).getTime() / 60000) === Math.floor(origDate.getTime() / 60000);
                              if (!sameMinuteAsOriginal && nextIso && new Date(nextIso).getTime() <= Date.now()) {
                                throw new Error(t('tokens.expire_time_must_be_future', '失效时间需晚于当前时间'));
                              }
                            },
                          },
                        ]}
                        style={{ marginBottom: 0 }}
                      >
                        <DatePicker
                          showTime={{ format: 'HH:mm' }}
                          size="large"
                          allowClear={false}
                          inputReadOnly={!!screens.xs}
                          style={{ ...inputStyle, width: '100%' }}
                          className="shadcn-input"
                          placeholder={t('tokens.select_expire_time_placeholder', '请选择失效日期与时间')}
                          disabledDate={(current) => {
                            if (!current) return false;
                            const todayWall = formatApiDateTime(new Date(), 'YYYY-MM-DD');
                            return current.format('YYYY-MM-DD') < todayWall;
                          }}
                          format={(val) =>
                            `${val.format('YYYY-MM-DD')} ${String(val.hour()).padStart(2, '0')}:${String(val.minute()).padStart(2, '0')}`
                          }
                        />
                      </Form.Item>
                      {editingToken && isRecordExpired(editingToken.expires_at) && (
                        <Text style={{ display: 'block', marginTop: 6, fontSize: 12, color: '#ef4444' }}>
                          {t('tokens.expire_already_expired_hint', '当前令牌已过期，可重新选择未来时间、输入有效天数或切换为长期使用以恢复可用')}
                        </Text>
                      )}
                    </div>
                  )}
                </div>

                {/* 限制总额度开关 */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  boxSizing: 'border-box',
                  padding: '8px 0',
                  marginTop: '8px',
                  marginBottom: limitQuotaEnabled ? '12px' : '0px'
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                    <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.limit_total_quota')}</Text>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {limitQuotaEnabled ? t('tokens.limited_quota_desc') : t('tokens.unlimited_quota_desc')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <AppSwitch
                      checked={limitQuotaEnabled}
                      onChange={(checked) => {
                        setLimitQuotaEnabled(checked);
                        if (!checked) {
                          form.setFieldsValue({ quota_limit: -1 });
                        } else {
                          const currentVal = form.getFieldValue('quota_limit');
                          if (currentVal === -1) {
                            form.setFieldsValue({ quota_limit: undefined });
                          }
                        }
                      }}
                    />
                  </div>
                </div>

                {limitQuotaEnabled && (
                  <Form.Item 
                    name="quota_limit" 
                    style={{ marginBottom: 0 }}
                  >
                    <InputNumber 
                      min={0}
                      size="large"
                      style={{ ...inputStyle, width: '100%' }} 
                      className="shadcn-input"
                      placeholder={t('tokens.unlimited')}
                    />
                  </Form.Item>
                )}

                {!limitQuotaEnabled && (
                  <Form.Item name="quota_limit" initialValue={-1} hidden>
                    <InputNumber />
                  </Form.Item>
                )}

                {/* 周期额度限制开关 */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  boxSizing: 'border-box',
                  padding: '8px 0',
                  marginTop: '16px',
                  marginBottom: periodicQuotaEnabled ? '12px' : '0px'
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                      <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.periodic_quota_limits')}</Text>
                      <Tooltip title={t('tokens.periodic_quota_tooltip')}>
                        <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px' }}>ⓘ</span>
                      </Tooltip>
                    </div>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {t('tokens.periodic_quota_desc')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <AppSwitch
                      checked={periodicQuotaEnabled}
                      onChange={(checked) => {
                        setPeriodicQuotaEnabled(checked);
                        if (!checked) {
                          form.setFieldsValue({
                            daily_quota_limit: -1,
                            weekly_quota_limit: -1,
                            monthly_quota_limit: -1,
                          });
                        } else {
                          const dailyVal = form.getFieldValue('daily_quota_limit');
                          const weeklyVal = form.getFieldValue('weekly_quota_limit');
                          const monthlyVal = form.getFieldValue('monthly_quota_limit');
                          
                          form.setFieldsValue({
                            daily_quota_limit: (dailyVal === undefined || dailyVal === -1) ? undefined : dailyVal,
                            weekly_quota_limit: (weeklyVal === undefined || weeklyVal === -1) ? undefined : weeklyVal,
                            monthly_quota_limit: (monthlyVal === undefined || monthlyVal === -1) ? undefined : monthlyVal,
                          });
                        }
                      }}
                    />
                  </div>
                </div>

                {periodicQuotaEnabled && (
                  <div style={{ animation: 'fadeIn 0.25s ease', marginBottom: '16px' }}>
                    <Row gutter={16}>
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="daily_quota_limit" 
                          label={<Text style={{ fontSize: '13px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.daily_limit')}</Text>} 
                          style={{ marginBottom: screens.xs ? '12px' : 0 }}
                        >
                          <InputNumber 
                            min={0}
                            size="large"
                            style={{ ...inputStyle, width: '100%' }} 
                            className="shadcn-input"
                            placeholder={t('tokens.unlimited')}
                          />
                        </Form.Item>
                      </Col>
                      
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="weekly_quota_limit" 
                          label={<Text style={{ fontSize: '13px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.weekly_limit')}</Text>} 
                          style={{ marginBottom: screens.xs ? '12px' : 0 }}
                        >
                          <InputNumber 
                            min={0}
                            size="large"
                            style={{ ...inputStyle, width: '100%' }} 
                            className="shadcn-input"
                            placeholder={t('tokens.unlimited')}
                          />
                        </Form.Item>
                      </Col>
                      
                      <Col xs={24} sm={8}>
                        <Form.Item 
                          name="monthly_quota_limit" 
                          label={<Text style={{ fontSize: '13px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.monthly_limit')}</Text>} 
                          style={{ marginBottom: 0 }}
                        >
                          <InputNumber 
                            min={0}
                            size="large"
                            style={{ ...inputStyle, width: '100%' }} 
                            className="shadcn-input"
                            placeholder={t('tokens.unlimited')}
                          />
                        </Form.Item>
                      </Col>
                    </Row>
                  </div>
                )}

                {!periodicQuotaEnabled && (
                  <>
                    <Form.Item name="daily_quota_limit" initialValue={-1} hidden>
                      <InputNumber />
                    </Form.Item>
                    <Form.Item name="weekly_quota_limit" initialValue={-1} hidden>
                      <InputNumber />
                    </Form.Item>
                    <Form.Item name="monthly_quota_limit" initialValue={-1} hidden>
                      <InputNumber />
                    </Form.Item>
                  </>
                )}

                {/* 额度统计方式（作用于总额度与日/周/月周期额度） */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: '8px 12px',
                  boxSizing: 'border-box',
                  padding: '8px 0',
                  marginTop: '12px',
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', flex: '1 1 220px', minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                      <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>
                        {t('tokens.quota_billing_mode', '额度统计方式')}
                      </Text>
                      <Tooltip
                        title={t(
                          'tokens.quota_billing_mode_tooltip',
                          '控制该令牌的总额度与日/周/月周期额度按站点实际折后扣费统计（默认），还是按模型计费规则不打折原价统计；不影响钱包实际扣费。',
                        )}
                      >
                        <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px' }}>ⓘ</span>
                      </Tooltip>
                    </div>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {t('tokens.quota_billing_mode_desc', '作用于总额度与周期额度统计，默认跟随站点折扣计价')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <Form.Item name="quota_billing_mode" initialValue={0} noStyle>
                      <Segmented
                        size="small"
                        options={[
                          {
                            label: t('tokens.quota_mode_discounted', '折后实付（默认）'),
                            value: 0,
                          },
                          {
                            label: t('tokens.quota_mode_original', '模型原价'),
                            value: 1,
                          },
                        ]}
                      />
                    </Form.Item>
                  </div>
                </div>

                {/* 按次使用限制开关 */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  boxSizing: 'border-box',
                  padding: '8px 0',
                  marginTop: '16px',
                  marginBottom: usageLimitEnabled ? '12px' : '0px'
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                      <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.usage_count_limit', '按次使用限制')}</Text>
                      <Tooltip title={t('tokens.usage_count_limit_tooltip', '设定该令牌允许成功调用的最大总次数，达到上限后自动拦截。')}>
                        <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px' }}>ⓘ</span>
                      </Tooltip>
                    </div>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {usageLimitEnabled ? t('tokens.limited_usage_count_desc', '开启后，调用次数达到上限该令牌将失效') : t('tokens.unlimited_usage_count_desc', '当前令牌不限制调用次数')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <AppSwitch
                      checked={usageLimitEnabled}
                      onChange={(checked) => {
                        setUsageLimitEnabled(checked);
                        if (!checked) {
                          form.setFieldsValue({ usage_limit: -1 });
                        } else {
                          const currentVal = form.getFieldValue('usage_limit');
                          if (currentVal === -1) {
                            form.setFieldsValue({ usage_limit: undefined });
                          }
                        }
                      }}
                    />
                  </div>
                </div>

                {usageLimitEnabled && (
                  <Form.Item
                    name="usage_limit"
                    style={{ marginBottom: 0 }}
                  >
                    <InputNumber
                      min={0}
                      precision={0}
                      size="large"
                      style={{ ...inputStyle, width: '100%' }}
                      className="shadcn-input"
                      placeholder={t('tokens.unlimited')}
                    />
                  </Form.Item>
                )}

                {!usageLimitEnabled && (
                  <Form.Item name="usage_limit" initialValue={-1} hidden>
                    <InputNumber />
                  </Form.Item>
                )}

              </div>

              {/* 区块二：模型与路由 */}
              <div style={sectionContainerStyle}>

                {/* 指定模型开关行 */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  padding: '8px 0',
                  marginBottom: enableModelFilter ? '16px' : '0px',
                  transition: 'all 0.2s',
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                    <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.limit_models_switch')}</Text>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {enableModelFilter ? t('tokens.models_enabled_desc') : t('tokens.models_disabled_desc')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <AppSwitch
                      checked={enableModelFilter}
                      onChange={(checked) => {
                        setEnableModelFilter(checked);
                        if (!checked) {
                          form.setFieldsValue({ allowed_models: [] });
                        } else if (availableModels.length === 0) {
                          fetchAvailableModels();
                        }
                      }}
                    />
                  </div>
                </div>

                {enableModelFilter && (
                  <div style={{ 
                    animation: 'fadeIn 0.25s ease',
                    marginBottom: '0px',
                    marginTop: '16px'
                  }}>

                    <Form.Item
                      name="allowed_models"
                      style={{ marginBottom: 0 }}
                      extra={
                        <div style={{ fontSize: 12, color: isLight ? '#71717a' : '#a1a1aa', lineHeight: 1.6, marginTop: 6 }}>
                          {t('tokens.models_hint_1', '可从下方列表选择站点可用模型，也可直接输入模型 ID 后按回车添加。')}
                        </div>
                      }
                    >
                      <Select
                        mode="tags"
                        allowClear
                        showSearch
                        loading={modelsLoading}
                        optionFilterProp="label"
                        tokenSeparators={[',', '\n']}
                        style={{ width: '100%', ...inputStyle }}
                        className="shadcn-input"
                        placeholder={t('tokens.models_placeholder', '选择或输入允许使用的模型 ID')}
                        options={availableModels.map((m) => ({
                          value: m.model_id,
                          label: m.name && m.name !== m.model_id
                            ? `${m.name} (${m.model_id})`
                            : m.model_id,
                        }))}
                      />
                    </Form.Item>
                  </div>
                )}

                {/* IP 白名单开关 */}
                <div style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  boxSizing: 'border-box',
                  padding: '8px 0',
                  marginTop: '16px',
                  marginBottom: ipFilterEnabled ? '12px' : '0px'
                }}>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '2px', paddingRight: '12px', flex: 1, minWidth: 0 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                      <Text style={{ fontSize: '14px', fontWeight: 500, color: isLight ? '#09090b' : '#fafafa' }}>{t('tokens.ip_whitelist')}</Text>
                      <Tooltip title={t('tokens.ip_whitelist_tooltip')}>
                        <span style={{ cursor: 'pointer', color: isLight ? '#71717a' : '#a1a1aa', fontSize: '13px' }}>ⓘ</span>
                      </Tooltip>
                    </div>
                    <Text style={{ fontSize: '13px', lineHeight: '1.4', color: isLight ? '#71717a' : '#a1a1aa' }}>
                      {t('tokens.ip_whitelist_desc')}
                    </Text>
                  </div>
                  <div style={{ flexShrink: 0 }}>
                    <AppSwitch
                      checked={ipFilterEnabled}
                      onChange={(checked) => {
                        setIpFilterEnabled(checked);
                        if (!checked) {
                          form.setFieldsValue({ allowed_ips: [] });
                        }
                      }}
                    />
                  </div>
                </div>

                {ipFilterEnabled && (
                  <div style={{ animation: 'fadeIn 0.25s ease', marginTop: '12px' }}>
                    <Form.Item
                      name="allowed_ips"
                      style={{ marginBottom: 0 }}
                      extra={
                        <div style={{ fontSize: 12, color: isLight ? '#71717a' : '#a1a1aa', lineHeight: 1.6, marginTop: 6 }}>
                          {t('tokens.ip_whitelist_hint', '输入 IP 或 CIDR 网段（如 192.168.1.1、10.0.0.0/8）后按回车添加，支持逗号、空格或换行批量粘贴。')}
                        </div>
                      }
                    >
                      <Select
                        mode="tags"
                        open={false}
                        suffixIcon={null}
                        allowClear
                        maxCount={100}
                        tokenSeparators={[',', '，', ';', '；', '\n', '\r', ' ', '\t']}
                        size="large"
                        style={{ width: '100%', ...inputStyle }}
                        className="shadcn-input"
                        placeholder={t('tokens.ip_whitelist_placeholder', '输入 IP 或 CIDR 网段后回车添加，如 192.168.1.1、10.0.0.0/8')}
                      />
                    </Form.Item>
                  </div>
                )}
              </div>

              {/* 底部操作按钮区域 */}
              <div style={{ 
                marginTop: screens.xs ? '24px' : '28px', 
                display: 'flex', 
                justifyContent: 'flex-end',
                gap: '12px',
                paddingTop: '0px',
                paddingBottom: screens.xs ? 'calc(8px + env(safe-area-inset-bottom, 0px))' : 0,
              }}>
                <Button 
                  onClick={handleCancelTokenForm} 
                  size="large"
                  style={{ 
                    borderRadius: '6px', 
                    flex: screens.xs ? 1 : undefined,
                    minWidth: screens.xs ? 0 : '100px',
                    height: screens.xs ? '42px' : undefined,
                    borderColor: isLight ? '#e4e4e7' : '#27272a',
                    background: isLight ? '#ffffff' : '#09090b',
                    color: isLight ? '#09090b' : '#fafafa',
                    fontSize: '14px',
                  }}
                >
                  {t('common.cancel', '取消')}
                </Button>
                <Button
                  loading={saving}
                  size="large"
                  onClick={() => {
                    if (saving) return;
                    setSaving(true);
                    form.submit();
                  }}
                  style={{ 
                    borderRadius: '6px', 
                    flex: screens.xs ? 1 : undefined,
                    minWidth: screens.xs ? 0 : '120px',
                    height: screens.xs ? '42px' : undefined,
                    background: isLight ? '#09090b' : '#fafafa',
                    color: isLight ? '#ffffff' : '#09090b',
                    border: 'none',
                    fontSize: '14px',
                    fontWeight: 500,
                  }}
                >
                  {t('common.confirm', '确认')}
                </Button>
              </div>
            </Form>
          </div>
        </div>
      )}

      {/* 额度使用详情弹窗 */}
      <Modal
        title={
          <div style={{ 
            display: 'flex', 
            alignItems: 'center', 
            gap: '8px', 
            fontSize: '15px', 
            fontWeight: 600,
            color: isLight ? '#09090b' : '#fafafa',
          }}>
            <span style={{ 
              fontFamily: 'monospace', 
              background: isLight ? '#f4f4f5' : '#18181b', 
              padding: '2px 8px', 
              borderRadius: '6px', 
              fontSize: '12px', 
              fontWeight: 500,
              border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
              color: isLight ? '#27272a' : '#e4e4e7' 
            }}>
              {selectedToken?.name}
            </span>
            <span>{t('tokens.quota_details')}</span>
            {selectedToken?.quota_billing_mode === 1 && (
              <Tag color="blue" style={{ margin: 0, fontSize: 11, lineHeight: '18px', padding: '0 6px' }}>
                {t('tokens.quota_mode_original_tag', '按模型原价统计')}
              </Tag>
            )}
            <Tooltip title={t('tokens.quota_details_tooltip')}>
              <InfoCircleOutlined style={{ fontSize: '13px', color: isLight ? '#71717a' : '#a1a1aa', cursor: 'pointer', marginLeft: '2px' }} />
            </Tooltip>
            {detailRefreshing && <SyncOutlined spin style={{ fontSize: 13, color: isLight ? '#71717a' : '#a1a1aa' }} />}
          </div>
        }
        open={isDetailModalOpen}
        onCancel={() => setIsDetailModalOpen(false)}
        footer={null}
        destroyOnClose
        centered
        width={480}
        transitionName=""
        className="center-popup-modal"
      >
        <div style={{ 
          display: 'flex', 
          flexDirection: 'column',
          background: isLight ? '#fafafa' : '#121215',
          border: `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
          borderRadius: '8px',
          padding: '0 16px',
          boxSizing: 'border-box'
        }}>
          {(() => {
            if (!selectedToken) return null;

            const { dailyUsed, weeklyUsed, monthlyUsed } = getPeriodicUsed(selectedToken, quotaTz);
            const canClear = canCreateOrModifyTokens && !isSystemDedicatedToken(selectedToken) && !isForeignTeamToken(selectedToken, user?.id);

            const items = [];
            const hasDailyLimit = selectedToken.daily_quota_limit >= 0;
            const hasWeeklyLimit = selectedToken.weekly_quota_limit >= 0;
            const hasMonthlyLimit = selectedToken.monthly_quota_limit >= 0;
            const hasUsageLimit = (selectedToken.usage_limit ?? -1) >= 0;

            const totalItems = 3 + 
              (hasWeeklyLimit ? 1 : 0) + 
              (hasMonthlyLimit ? 1 : 0);
            
            let count = 0;

            // 1. 总额度
            count++;
            const totalLabel = t('tokens.total_quota_limit');
            items.push(
              <QuotaProgressItem
                key="total"
                label={totalLabel}
                used={selectedToken.quota_used}
                limit={selectedToken.quota_limit}
                isLight={isLight}
                isLast={count === totalItems}
                canClear={canClear}
                clearing={clearingTarget === 'total'}
                disabled={clearingTarget !== null}
                onClear={() => handleClearUsage('total')}
              />
            );

            // 2. 日额度 (始终展示每日额度使用情况)
            count++;
            const dailyLabel = hasDailyLimit ? t('tokens.daily_quota_limit_label') : t('tokens.daily_quota_label', '日额度');
            items.push(
              <QuotaProgressItem
                key="daily"
                label={dailyLabel}
                used={dailyUsed}
                limit={selectedToken.daily_quota_limit}
                refreshText={getQuotaRefreshText('day', quotaTz, t)}
                isLight={isLight}
                isLast={count === totalItems}
                canClear={canClear}
                clearing={clearingTarget === 'daily'}
                disabled={clearingTarget !== null}
                onClear={() => handleClearUsage('daily')}
              />
            );

            // 3. 周额度
            if (selectedToken.weekly_quota_limit >= 0) {
              count++;
              const weeklyLabel = t('tokens.weekly_quota_limit_label');
              items.push(
                <QuotaProgressItem
                  key="weekly"
                  label={weeklyLabel}
                  used={weeklyUsed}
                  limit={selectedToken.weekly_quota_limit}
                  refreshText={getQuotaRefreshText('week', quotaTz, t)}
                  isLight={isLight}
                  isLast={count === totalItems}
                  canClear={canClear}
                  clearing={clearingTarget === 'weekly'}
                  disabled={clearingTarget !== null}
                  onClear={() => handleClearUsage('weekly')}
                />
              );
            }

            // 4. 月额度
            if (selectedToken.monthly_quota_limit >= 0) {
              count++;
              const monthlyLabel = t('tokens.monthly_quota_limit_label');
              items.push(
                <QuotaProgressItem
                  key="monthly"
                  label={monthlyLabel}
                  used={monthlyUsed}
                  limit={selectedToken.monthly_quota_limit}
                  refreshText={getQuotaRefreshText('month', quotaTz, t)}
                  isLight={isLight}
                  isLast={count === totalItems}
                  canClear={canClear}
                  clearing={clearingTarget === 'monthly'}
                  disabled={clearingTarget !== null}
                  onClear={() => handleClearUsage('monthly')}
                />
              );
            }

            // 5. 按次使用限制 (始终展示已用次数与上限)
            count++;
            const usageCountLabel = hasUsageLimit ? t('tokens.usage_count_limit_label', '使用次数限制') : t('tokens.usage_count_label', '调用次数');
            items.push(
              <QuotaProgressItem
                key="usage_count"
                label={usageCountLabel}
                used={selectedToken.usage_used || 0}
                limit={selectedToken.usage_limit ?? -1}
                isCount={true}
                isLight={isLight}
                isLast={count === totalItems}
                canClear={canClear}
                clearing={clearingTarget === 'usage_count'}
                disabled={clearingTarget !== null}
                onClear={() => handleClearUsage('usage_count')}
              />
            );

            return items;
          })()}
        </div>

        {selectedToken && canEditTokens && !isSystemDedicatedToken(selectedToken) && !isForeignTeamToken(selectedToken, user?.id) ? (
        <div style={{ marginTop: 14, display: 'flex', justifyContent: 'flex-end' }}>
          <Popconfirm
            title={t('tokens.clear_usage_confirm', '是否确认重置？')}
            onConfirm={() => handleClearUsage('all')}
            okText={t('common.confirm', '确认')}
            cancelText={t('common.cancel', '取消')}
            okButtonProps={{ loading: clearingTarget === 'all' }}
          >
            <Button
              className="shadcn-clear-btn"
              icon={<ClearOutlined />}
              loading={clearingTarget === 'all'}
              disabled={!selectedToken || clearingTarget !== null}
            >
              {t('tokens.clear_all_usage', '重置全部额度')}
            </Button>
          </Popconfirm>
        </div>
        ) : null}
      </Modal>

      {/* 开启高可用通道确认弹窗（与右上角铃铛/头像及引导弹窗同款液态毛玻璃） */}
      <Modal
        open={isHAConfirmModalOpen}
        onCancel={() => {
          setIsHAConfirmModalOpen(false);
          setSaving(false);
        }}
        footer={null}
        closable={false}
        centered
        destroyOnHidden
        width={screens.xs ? 'calc(100vw - 24px)' : 460}
        className="custom-premium-announcement-modal tm-guide-glass-modal"
        rootClassName="custom-premium-announcement-modal-root"
        transitionName="announcement-zoom"
        maskTransitionName="announcement-mask-fade"
        mousePosition={null}
        styles={{
          container: {
            padding: 0,
            background: 'transparent',
            boxShadow: 'none',
          },
          body: {
            padding: 0,
            background: 'transparent',
          },
        }}
        modalRender={(node) => (
          <div className="custom-premium-announcement-modal-shell">{node}</div>
        )}
      >
        <div
          className={`tm-guide-modal${isLight ? ' is-light' : ''}`}
          style={{ padding: screens.xs ? '18px 18px 18px' : '20px 24px 22px', gap: '16px' }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
            <h3
              style={{
                margin: 0,
                fontSize: '16px',
                fontWeight: 600,
                lineHeight: 1.4,
                color: 'var(--tm-text)',
              }}
            >
              {t('tokens.ha_confirm_title')}
            </h3>
            <button
              type="button"
              className="tm-guide-close"
              aria-label={t('common.close', '关闭')}
              onClick={() => {
                setIsHAConfirmModalOpen(false);
                setSaving(false);
              }}
            >
              <CloseOutlined />
            </button>
          </div>

          <p
            style={{
              margin: 0,
              lineHeight: 1.65,
              fontSize: '14px',
              color: 'var(--tm-text-sub)',
            }}
          >
            {t('tokens.ha_confirm_body')}
          </p>

          <div>
            <Checkbox checked={haConfirmDismiss} onChange={(e) => setHaConfirmDismiss(e.target.checked)}>
              <span style={{ color: 'var(--tm-text)', fontSize: '13.5px' }}>
                {t('tokens.ha_confirm_dont_ask')}
              </span>
            </Checkbox>
          </div>

          <div style={{ display: 'flex', justifyContent: 'flex-end', alignItems: 'center', gap: 10, marginTop: 4 }}>
            <button
              type="button"
              className="tm-guide-btn-outline"
              style={{
                height: 34,
                padding: '0 16px',
                width: 'auto',
                minWidth: screens.xs ? 0 : 72,
                flex: screens.xs ? 1 : undefined,
              }}
              onClick={() => {
                setIsHAConfirmModalOpen(false);
                setSaving(false);
              }}
            >
              {t('common.cancel')}
            </button>
            <button
              type="button"
              className="tm-guide-btn-primary"
              style={{
                height: 34,
                padding: '0 18px',
                width: 'auto',
                minWidth: screens.xs ? 0 : 72,
                flex: screens.xs ? 1 : undefined,
              }}
              onClick={() => {
                setIsHAConfirmModalOpen(false);
                executeSave(tempValues, haConfirmDismiss);
              }}
            >
              {t('common.confirm')}
            </button>
          </div>
        </div>
      </Modal>

      {/* 令牌营销：第三方软件双栏引导对接弹窗（支持 API / MCP 双模式与站点实时令牌复制） */}
      <TokenMarketingGuideModal
        open={Boolean(activeMarketingItem)}
        item={activeMarketingItem}
        mode={activeMarketingMode}
        onModeChange={setActiveMarketingMode}
        onClose={() => {
          setActiveMarketingItem(null);
          setPreferredMarketingTokenId(undefined);
        }}
        isLight={isLight}
        isMobile={screens.md === false}
        siteName={settings?.site?.name}
        baseUrl={baseUrl}
        usableTokens={tokens.filter(
          (tok) =>
            !isSystemDedicatedToken(tok) &&
            !isForeignTeamToken(tok, user?.id) &&
            tok.only_playground !== 1 &&
            tok.only_playground_2026 !== 1 &&
            isTokenActive(tok) &&
            !isRecordExpired(tok.expires_at) &&
            typeof tok.token_key === 'string' &&
            tok.token_key.length > 0,
        )}
        preferredTokenId={preferredMarketingTokenId}
        freshPlainKeys={createdPlainKeys}
        onCreateToken={canEditTokens ? handleCreateFromMarketingGuide : undefined}
      />
      {totpModal}
    </Card>
  );
};

// 额度详情的单项进度条组件
const QuotaProgressItem: React.FC<{
  label: string;
  used: number;
  limit: number;
  isCount?: boolean;
  refreshText?: string;
  isLight: boolean;
  isLast: boolean;
  canClear?: boolean;
  clearing?: boolean;
  disabled?: boolean;
  onClear?: () => void;
}> = ({ label, used, limit, isCount, refreshText, isLight, isLast, canClear, clearing, disabled, onClear }) => {
  const { t } = useTranslation();
  const isUnlimited = limit < 0;
  const percent = isUnlimited ? 0 : (limit === 0 ? (used > 0 ? 100 : 0) : Math.min(100, (used / limit) * 100));
  const strokeColor = isUnlimited
    ? (isLight ? '#d4d4d8' : '#3f3f46')
    : (isLight ? '#18181b' : '#fafafa');

  return (
    <div style={{
      display: 'flex',
      justifyContent: 'space-between',
      alignItems: 'center',
      padding: '16px 0',
      borderBottom: isLast ? 'none' : `1px solid ${isLight ? '#e4e4e7' : '#27272a'}`,
    }}>
      <div style={{ display: 'flex', flexDirection: 'column', flex: 1, paddingRight: '16px' }}>
        <Text style={{ 
          fontSize: '14px', 
          fontWeight: 600, 
          color: isLight ? '#09090b' : '#fafafa' 
        }}>
          {label}
        </Text>
        
        {/* 数据层级可视化排版 */}
        <div style={{ display: 'flex', alignItems: 'center', gap: '6px', marginTop: '6px' }}>
          <span style={{ fontSize: '11px', color: isLight ? '#71717a' : '#a1a1aa', fontWeight: 500 }}>{t('tokens.used_label')}</span>
          <span style={{ fontSize: '13px', fontWeight: 600, fontFamily: 'monospace', color: isLight ? '#09090b' : '#fafafa' }}>
            {isCount ? Math.floor(used) : used.toFixed(6)}
          </span>
          <span style={{ fontSize: '12px', color: isLight ? '#e4e4e7' : '#27272a' }}>/</span>
          <span style={{ fontSize: '11px', color: isLight ? '#71717a' : '#a1a1aa', fontWeight: 500 }}>{t('tokens.cap_label')}</span>
          <span style={{ fontSize: '13px', fontWeight: 600, fontFamily: 'monospace', color: isLight ? '#09090b' : '#fafafa' }}>
            {isUnlimited ? t('tokens.unlimited') : (isCount ? Math.floor(limit) : limit.toFixed(6))}
          </span>
        </div>

        {/* 刷新倒计时排版 */}
        {refreshText && (
          <div style={{ 
            display: 'flex', 
            alignItems: 'center', 
            gap: '5px', 
            marginTop: '6px', 
            fontSize: '11px', 
            color: isLight ? '#71717a' : '#a1a1aa'
          }}>
            <SyncOutlined style={{ fontSize: '10px', color: isLight ? '#71717a' : '#a1a1aa' }} />
            <span>{t('tokens.reset_countdown')}</span>
            <span style={{ fontWeight: 500, color: isLight ? '#3f3f46' : '#d4d4d8' }}>{refreshText}</span>
          </div>
        )}
      </div>
      
      <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexShrink: 0 }}>
        <Text style={{ 
          fontSize: '14px', 
          fontWeight: 600, 
          fontFamily: 'monospace',
          color: isUnlimited ? (isLight ? '#71717a' : '#a1a1aa') : (isLight ? '#09090b' : '#fafafa') 
        }}>
          {isUnlimited ? '∞' : `${Math.round(percent)}%`}
        </Text>
        <Progress 
          type="circle" 
          percent={isUnlimited ? 100 : percent} 
          size={32} 
          strokeWidth={7}
          strokeColor={strokeColor}
          trailColor={isLight ? '#e4e4e7' : '#27272a'}
          showInfo={false}
        />
        {canClear && onClear && (
          <Popconfirm
            title={t('tokens.clear_item_confirm', '是否确认重置？')}
            onConfirm={onClear}
            okText={t('common.confirm', '确认')}
            cancelText={t('common.cancel', '取消')}
            okButtonProps={{ loading: clearing }}
          >
            <Button
              size="small"
              className="shadcn-clear-btn"
              icon={<ClearOutlined />}
              loading={clearing}
              disabled={disabled}
            >
              {t('tokens.clear_item', '重置')}
            </Button>
          </Popconfirm>
        )}
      </div>
    </div>
  );
};

export default Tokens;
