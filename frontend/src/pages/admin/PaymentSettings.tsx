/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import {
  DndContext,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
  type DragEndEvent,
} from '@dnd-kit/core';
import { SortableContext, arrayMove, rectSortingStrategy, useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import {
  Card, Form, Input, Button, message, Typography, Tabs, Switch, Alert, Divider,
  InputNumber, Table, Space, Image, Row, Col, Tag, Radio, Badge, Popconfirm, Tooltip,
  Modal, Checkbox, Select,
} from 'antd';
import {
  WechatOutlined, AlipayCircleOutlined, LinkOutlined, SafetyCertificateOutlined,
  DollarOutlined, CreditCardOutlined, ThunderboltOutlined, PlusOutlined, DeleteOutlined,
  SettingOutlined, BankOutlined, ArrowLeftOutlined, EditOutlined, CheckOutlined, CloseOutlined,
  FileTextOutlined, CheckCircleOutlined, ReloadOutlined, StopOutlined, AlertOutlined,
} from '@ant-design/icons';
import ArtsPaySettings from './ArtsPaySettings';
import LakalaIcon from '../../components/LakalaIcon';
import AntomIcon, { AntomMethodIcon } from '../../components/AntomIcon';
import OfficialPayLogo from '../../components/OfficialPayLogo';
import { DISC_SITE_FLOOR, decodeUserLevelDiscountMask } from '../../utils/userLevelDiscount';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { useSearchParams } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import MaskedSecretInput from '../../components/MaskedSecretInput';
import { usePlainTokenAction } from '../../components/usePlainTokenAction';
import { formatRate } from '../../utils/timeMultipliers';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import type { SellerInvoiceSubject } from '../../types';
import {
  getChannelMeta,
  mergeChannelList,
  resolveChannelName,
  resolveChannelSubtitle,
  LAKALA_OFFICIAL_PAY_MODES,
  DEFAULT_LAKALA_SUPPORTED_LOGOS,
  getLakalaSupportedLogos,
  orderByDisplayKeys,
  PAY_CHANNEL_SELF,
  type PaymentChannelUiItem,
  type PaymentFailoverPolicy,
  type PaymentChannelFaultState,
  type PaymentChannelFaultLog,
} from '../../constants/paymentChannels';
import type { ColumnsType } from 'antd/es/table';
import CurrencySettingsTab, { RegionFlagSvg, type FxOverview } from './CurrencySettingsTab';
import RechargePromotionsTab, { type RechargePromoCampaign } from './RechargePromotionsTab';

const { Text } = Typography;

const artsPayEndpoint = '/settings/artsapi-pay';
const defaultArtsPayUrl = '';
interface ArtsPayConfig {
  channel?: string;
  callback: string;
  callback_changed?: boolean;
  base_url?: string;
  app_id?: string;
  currencies?: string[];
}

const ANTOM_REGION_LABELS: Record<string, string> = {
  CN: '中国', HK: '香港', MO: '澳门', TW: '台湾', SG: '新加坡', MY: '马来西亚',
  TH: '泰国', PH: '菲律宾', ID: '印度尼西亚', IT: '意大利', MN: '蒙古', JP: '日本',
  KR: '韩国', US: '美国', GB: '英国', GLOBAL: '全球',
};

const ANTOM_CATEGORY_LABELS: Record<string, string> = {
  WALLET: '钱包',
  ONLINE_BANKING: '网银',
  BANK_TRANSFER: '银行转账',
  OTC: '现金',
  MOBILE_BANKING_APP: '手机银行',
  BUY_NOW_PAY_LATER: '先买后付',
  CARD: '银行卡',
};

const ANTOM_TYPE_CATEGORY: Record<string, string> = {
  RABBIT_LINE_PAY: 'WALLET', BPI: 'ONLINE_BANKING', ALIPAY_CN: 'WALLET', BILLEASE: 'BUY_NOW_PAY_LATER',
  KREDIVO_ID: 'BUY_NOW_PAY_LATER', GCASH: 'WALLET', TINABA: 'WALLET', BOOST: 'WALLET', KPLUS: 'WALLET',
  TNG: 'WALLET', TRUEMONEY: 'WALLET', ALIPAY_HK: 'WALLET', DANA: 'WALLET', HIPAY: 'WALLET', MPAY: 'WALLET',
};

function antomMethodCaption(region?: string, category?: string, paymentMethodType?: string): string {
  const place = region ? (ANTOM_REGION_LABELS[region] || region) : '';
  const raw = category || (paymentMethodType ? ANTOM_TYPE_CATEGORY[paymentMethodType] : '') || '';
  const kind = raw ? (ANTOM_CATEGORY_LABELS[raw] || raw) : '';
  return [place, kind].filter(Boolean).join(' · ') || '—';
}

function withChannelSelf(keys: string[], showParent: boolean): string[] {
  const real = keys.filter((key) => key && key !== PAY_CHANNEL_SELF);
  return showParent ? [PAY_CHANNEL_SELF, ...real] : real;
}

function payMethodCardStyle(checked: boolean, isLight: boolean): React.CSSProperties {
  return {
    padding: '12px 14px',
    borderRadius: 10,
    cursor: 'pointer',
    border: checked ? '1.5px solid #1677ff' : '1px solid var(--ant-color-border-secondary)',
    background: checked
      ? (isLight ? 'rgba(22, 119, 255, 0.04)' : 'rgba(59, 130, 246, 0.12)')
      : 'var(--ant-color-fill-quaternary)',
    boxShadow: checked ? '0 2px 8px rgba(22, 119, 255, 0.08)' : 'none',
    transition: 'all 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
    userSelect: 'none',
  };
}

function formatChannelRechargeLimit(record: PaymentChannelUiItem, t: TFunction): string {
  const min = Number(record.min_recharge_amount) || 0;
  const max = Number(record.max_recharge_amount) || 0;
  if (min > 0 && max > 0) return `${min} – ${max}`;
  if (min > 0) return `≥ ${min}`;
  if (max > 0) return `≤ ${max}`;
  return t('settings.pay_limit_unlimited', '不限制');
}

function SortablePayFace({
  id,
  name,
  badge,
  badgeColor,
  icon,
  isLight,
}: {
  id: string;
  name: string;
  badge?: string;
  badgeColor?: string;
  icon: React.ReactNode;
  isLight: boolean;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id });
  const borderIdle = isLight ? '#e4e4e7' : '#27272a';
  const bgIdle = isLight ? '#fcfcfd' : '#141417';
  const labelColor = isLight ? '#09090b' : '#f4f4f5';
  return (
    <div
      ref={setNodeRef}
      style={{
        transform: CSS.Transform.toString(transform),
        transition,
        opacity: isDragging ? 0.7 : 1,
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        height: 52,
        padding: '10px 12px',
        borderRadius: 12,
        cursor: 'grab',
        border: `2px solid ${borderIdle}`,
        background: bgIdle,
        overflow: 'hidden',
      }}
      {...attributes}
      {...listeners}
    >
      {icon}
      <div style={{ display: 'flex', flexDirection: 'column', overflow: 'hidden', minWidth: 0 }}>
        <span style={{ color: labelColor, fontSize: 13, fontWeight: 600, lineHeight: 1.2, whiteSpace: 'nowrap', textOverflow: 'ellipsis', overflow: 'hidden' }}>{name}</span>
        {badge ? (
          <span style={{ fontSize: 10, color: badgeColor || '#1677ff', fontWeight: 600, marginTop: 2, lineHeight: 1 }}>{badge}</span>
        ) : null}
      </div>
    </div>
  );
}

const PaymentSettings: React.FC = () => {
  const { t } = useTranslation();
  const { updateStoreSettings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { requestSettingSecret, totpModal } = usePlainTokenAction();

  const [searchParams, setSearchParams] = useSearchParams();
  const urlTab = searchParams.get('tab');
  const [activeTab, setActiveTab] = useState(urlTab || 'currency');

  useEffect(() => {
    if (urlTab && urlTab !== activeTab) {
      setActiveTab(urlTab);
    }
  }, [urlTab]);

  const handleTabChange = (key: string) => {
    setActiveTab(key);
    setSearchParams({ tab: key }, { replace: true });
  };

  const [formDisplay] = Form.useForm();
  const rechargeLimitOn = !!Form.useWatch('recharge_limit_enabled', formDisplay);
  const feeOn = !!Form.useWatch('fee_enabled', formDisplay);
  const watchedLakalaLogos = Form.useWatch('lakala_supported_logos', formDisplay);
  const watchedAntomMethods = Form.useWatch('antom_enabled_methods', formDisplay);
  const watchedLakalaFlat = !!Form.useWatch('lakala_show_sub_channels', formDisplay);
  const watchedAntomFlat = !!Form.useWatch('antom_show_sub_channels', formDisplay);
  const [antomCatalog, setAntomCatalog] = useState<Array<{ paymentMethodType: string; name?: string; logoUrl?: string; region?: string; category?: string; enabled?: boolean }>>([]);
  const [formGateway] = Form.useForm();
  const [formInvoices] = Form.useForm();
  const [formSeller] = Form.useForm();
  const [fullSettings, setFullSettings] = useState<any>(null);
  const watchedInvoiceEnabled = Form.useWatch('invoice_enabled', formInvoices);
  const isInvoiceServiceEnabled = watchedInvoiceEnabled !== undefined
    ? !!watchedInvoiceEnabled
    : (fullSettings?.invoices?.invoice_enabled !== false);
  const watchedInvoiceMode = Form.useWatch('invoice_mode', formInvoices);
  const isChinaMode = (watchedInvoiceMode !== undefined
    ? watchedInvoiceMode
    : fullSettings?.invoices?.invoice_mode) === 'china';

  const [sellerModalOpen, setSellerModalOpen] = useState(false);
  const [editingSeller, setEditingSeller] = useState<SellerInvoiceSubject | null>(null);
  const [sellerSubjects, setSellerSubjects] = useState<SellerInvoiceSubject[]>([]);
  const [savingSellerModal, setSavingSellerModal] = useState(false);

  const [fxOverview, setFxOverview] = useState<FxOverview | null>(null);
  const [loadingChannels, setLoadingChannels] = useState(false);
  const [savingInvoices, setSavingInvoices] = useState(false);
  const [userLevels, setUserLevels] = useState<any[]>([]);
  const [loadingUserLevels, setLoadingUserLevels] = useState(false);
  const [updatingLevelId, setUpdatingLevelId] = useState<number | null>(null);
  const [batchUpdating, setBatchUpdating] = useState(false);
  const [selectedLevelKeys, setSelectedLevelKeys] = useState<React.Key[]>([]);
  const [showLevelDetails, setShowLevelDetails] = useState(false);

  const totalLevelsCount = userLevels.length;
  const enabledLevelsCount = useMemo(
    () => userLevels.filter((l) => l.invoice_enabled === 1).length,
    [userLevels]
  );
  const allLevelsEnabled = totalLevelsCount > 0 && enabledLevelsCount === totalLevelsCount;
  const noneLevelsEnabled = totalLevelsCount > 0 && enabledLevelsCount === 0;
  const [savingDrawer, setSavingDrawer] = useState(false);
  const [syncingAntom, setSyncingAntom] = useState(false);
  const [channels, setChannels] = useState<PaymentChannelUiItem[]>([]);
  const [displayOrder, setDisplayOrder] = useState<string[]>([]);
  const [faceOrderOpen, setFaceOrderOpen] = useState(false);
  const [channelFaults, setChannelFaults] = useState<Record<string, PaymentChannelFaultState>>({});
  const [dismissedFaultAlerts, setDismissedFaultAlerts] = useState<Record<string, string>>(() => {
    try {
      const raw = localStorage.getItem('tke_dismissed_payment_fault_alerts');
      return raw ? JSON.parse(raw) : {};
    } catch {
      return {};
    }
  });
  const [faultFilterChannelId, setFaultFilterChannelId] = useState<string>('all');
  const [clearingFaults, setClearingFaults] = useState(false);
  const [failoverPolicies, setFailoverPolicies] = useState<PaymentFailoverPolicy[]>([]);
  const [editingPolicyId, setEditingPolicyId] = useState<string | null>(null);
  const [renamingPolicyId, setRenamingPolicyId] = useState<string | null>(null);
  const [renamingPolicyVal, setRenamingPolicyVal] = useState<string>('');
  const [createPolicyModalOpen, setCreatePolicyModalOpen] = useState(false);
  const [newPolicyName, setNewPolicyName] = useState<string>('');
  const [artsConfig, setArtsConfig] = useState<ArtsPayConfig>();
  const [editingId, setEditingId] = useState<string | null>(null);
  const savingArtsPay = editingId === 'artsapi_pay' && savingDrawer;
  const [wechatVerifyMode, setWechatVerifyMode] = useState<'legacy' | 'pubkey'>('legacy');
  const [editingSubtitleField, setEditingSubtitleField] = useState<string | null>(null);
  const [editingSubtitleVal, setEditingSubtitleVal] = useState<string>('');

  const siteOrigin = window.location.origin;
  const notifyUrl = (path: string) => `${siteOrigin}/api/v1/finance/pay/notify/${path}`;

  useEffect(() => { fetchSettings(); }, []);

  const fetchUserLevels = async () => {
    setLoadingUserLevels(true);
    try {
      const resp = await (request.get('/user_levels') as any);
      const list = resp?.data || resp || [];
      if (Array.isArray(list)) {
        setUserLevels(list);
      }
    } catch (e) {
      console.error('Failed to fetch user levels:', e);
    } finally {
      setLoadingUserLevels(false);
    }
  };

  const fetchFxOverview = async () => {
    try {
      setFxOverview(await (request.get('/settings/currency/fx') as any));
    } catch (e) {
      console.error('Failed to fetch fx overview:', e);
    }
  };

  const fetchSettings = async () => {
    setLoadingChannels(true);
    try {
      fetchUserLevels();
      fetchFxOverview();
      const [response, arts] = await Promise.all([
        request.get('/settings/full') as Promise<any>,
        request.get<never, ArtsPayConfig>(artsPayEndpoint, { skipErrorHandler: true } as any).catch(() => undefined),
      ]);
      setFullSettings(response);
      setArtsConfig(arts);
      if (response?.invoices) {
        formInvoices.setFieldsValue({
          ...response.invoices,
          invoice_enabled: response.invoices.invoice_enabled !== false,
          invoice_show_invoices: response.invoices.invoice_show_invoices !== false,
          invoice_show_receipts: response.invoices.invoice_show_receipts !== false,
        });
        if (response.invoices.invoice_sellers && Array.isArray(response.invoices.invoice_sellers) && response.invoices.invoice_sellers.length > 0) {
          setSellerSubjects(response.invoices.invoice_sellers);
        } else if (response.invoices.invoice_company_name) {
          setSellerSubjects([
            {
              id: 'seller_default',
              company_name: response.invoices.invoice_company_name,
              tax_id: response.invoices.invoice_tax_id || '',
              contact_email: response.invoices.invoice_contact_email || '',
              company_address: response.invoices.invoice_company_address || '',
              company_phone: '',
              bank_name: '',
              bank_account: '',
              support_normal: true,
              support_special: true,
              is_default: true,
              enabled: true,
            },
          ]);
        } else {
          setSellerSubjects([]);
        }
      } else {
        formInvoices.setFieldsValue({
          invoice_enabled: true,
          invoice_mode: 'international',
          invoice_company_name: '',
          invoice_company_address: '',
          invoice_tax_id: '',
          invoice_contact_email: '',
          invoice_currency_symbol: '$',
          invoice_prefix: 'INV-',
          receipt_prefix: 'REC-',
          invoice_notes: 'Thank you for your business! Payment has been processed in full.',
          invoice_show_invoices: true,
          invoice_show_receipts: true,
          china_min_amount: 100,
          china_invoice_content: '*信息技术服务*软件技术服务费',
          china_tax_rate: 6,
          china_invoice_notice: '增值税普通发票将在审核通过后发送至填写的邮箱。',
        });
        setSellerSubjects([]);
      }
      const mergedChs = mergeChannelList(response?.payment_channels_ui?.channels);
      setChannels(mergedChs);
      setDisplayOrder(Array.isArray(response?.payment_channels_ui?.display_order) ? response.payment_channels_ui.display_order : []);
      if (mergedChs.some((c) => c.id === 'antom' && c.enabled && c.antom_show_sub_channels)) {
        request.get('/settings/payment-antom/catalog').then((catalog: any) => {
          setAntomCatalog(Array.isArray(catalog?.methods) ? catalog.methods : []);
        }).catch(() => setAntomCatalog([]));
      }
      setChannelFaults(response?.payment_channel_faults?.channels || {});

      const remotePolicies: PaymentFailoverPolicy[] | undefined =
        response?.payment_channels_ui?.failover_policies;
      let loadedPolicies: PaymentFailoverPolicy[] = [];
      if (Array.isArray(remotePolicies) && remotePolicies.length > 0) {
        loadedPolicies = remotePolicies;
      } else {
        try {
          const cached = localStorage.getItem('tke_payment_failover_policies');
          if (cached) {
            const parsed = JSON.parse(cached);
            if (Array.isArray(parsed) && parsed.length > 0) {
              loadedPolicies = parsed;
            }
          }
        } catch {
          // ignore parse errors
        }
      }
      if (loadedPolicies.length === 0) {
        const autoIds = mergedChs.filter((c) => c.auto_offline_enabled).map((c) => c.id);
        const backupIds = mergedChs.filter((c) => c.is_backup).map((c) => c.id);
        loadedPolicies = [
          {
            id: 'policy_default',
            name: t('settings.pay_default_failover_policy_name', '默认容灾策略'),
            enabled: autoIds.length > 0 || backupIds.length > 0,
            auto_offline_channels: autoIds,
            backup_channels: backupIds,
          },
        ];
      }
      setFailoverPolicies(loadedPolicies);
      try {
        localStorage.setItem('tke_payment_failover_policies', JSON.stringify(loadedPolicies));
      } catch {
        // ignore quota errors
      }
    } catch (error) {
      console.error('Failed to fetch payment settings:', error);
    } finally {
      setLoadingChannels(false);
    }
  };

  const persistChannels = async (
    nextChannels: PaymentChannelUiItem[],
    extraPayload: Record<string, any> = {},
    nextPolicies: PaymentFailoverPolicy[] = failoverPolicies,
    nextOrder: string[] = displayOrder,
  ) => {
    const payload = {
      payment_channels_ui: {
        channels: nextChannels,
        failover_policies: nextPolicies,
        display_order: nextOrder,
      },
      ...extraPayload,
    };
    const updatedSettings = await (request.post('/settings', payload) as any);
    updateStoreSettings(updatedSettings);
    setFullSettings((prev: any) => ({
      ...(prev || {}),
      ...extraPayload,
      payment_channels_ui: {
        channels: nextChannels,
        failover_policies: nextPolicies,
        display_order: nextOrder,
      },
      ...(updatedSettings || {}),
    }));
    setChannels(
      mergeChannelList(
        updatedSettings?.payment_channels_ui?.channels || nextChannels,
      ),
    );
    setDisplayOrder(Array.isArray(updatedSettings?.payment_channels_ui?.display_order) ? updatedSettings.payment_channels_ui.display_order : nextOrder);
    if (updatedSettings?.payment_channel_faults?.channels) {
      setChannelFaults(updatedSettings.payment_channel_faults.channels);
    }
    return updatedSettings;
  };

  const isChannelGatewayReady = (channelId: string, settingsObj: any = fullSettings): boolean => {
    const meta = getChannelMeta(channelId);
    if (!meta) return false;
    const gw = settingsObj?.[meta.gatewayKey] || {};
    const nonEmpty = (...vals: any[]) => vals.every((v) => String(v || '').trim().length > 0);
    switch (channelId) {
      case 'wechat':
        return nonEmpty(gw.mchid, gw.appid, gw.api_v3_key, gw.cert_serial_no, gw.private_key);
      case 'alipay':
        return nonEmpty(gw.app_id, gw.private_key, gw.alipay_public_key);
      case 'stripe':
        return nonEmpty(gw.secret_key, gw.publishable_key);
      case 'hyperbc':
        return nonEmpty(gw.app_id, gw.merchant_private_key, gw.hyperbc_public_key);
      case 'allinpay':
        return nonEmpty(gw.cusid, gw.appid, gw.merchant_private_key, gw.allinpay_public_key);
      case 'lakala':
        return nonEmpty(gw.merchant_no, gw.term_no, gw.appid, gw.serial_no, gw.merchant_private_key, gw.lakala_public_key);
      case 'infini':
        return nonEmpty(gw.key_id, gw.merchant_private_key, gw.webhook_secret);
      case 'artsapi_pay':
        return !!artsConfig?.app_id;
      case 'anyway':
        return nonEmpty(gw.api_key);
      case 'antom':
        return nonEmpty(gw.client_id, gw.merchant_private_key, gw.antom_public_key);
      default:
        return false;
    }
  };

  const syncAntomCatalog = async () => {
    setSyncingAntom(true);
    try {
      const res = await (request.post('/settings/payment-antom/sync', {}, { skipErrorHandler: true } as any) as any);
      const methods = Array.isArray(res?.methods) ? res.methods : [];
      setAntomCatalog(methods);
      const current: string[] = formDisplay.getFieldValue('antom_enabled_methods') || [];
      formDisplay.setFieldValue(
        'antom_enabled_methods',
        withChannelSelf(
          methods.filter((item: { enabled?: boolean }) => item.enabled !== false).map((item: { paymentMethodType: string }) => item.paymentMethodType),
          current.includes(PAY_CHANNEL_SELF),
        ),
      );
      message.success(t('settings.pay_antom_synced', {
        defaultValue: '已同步。电脑 {{web}} 种，iPhone {{ios}} 种，安卓 {{android}} 种。参考金额 {{amount}} {{currency}}',
        web: res.web_count,
        ios: res.ios_count,
        android: res.android_count,
        amount: res.amount,
        currency: res.currency,
      }));
    } catch (err: any) {
      const raw = err.response?.data?.error?.message || err.message || '同步失败';
      message.error(typeof raw === 'string' ? raw : '同步失败');
    } finally {
      setSyncingAntom(false);
    }
  };

  const syncGatewayEnabled = (channelId: string, enabled: boolean, _nextChannels: PaymentChannelUiItem[]) => {
    const meta = getChannelMeta(channelId);
    if (!meta || channelId === 'artsapi_pay') return {};
    return {
      [meta.gatewayKey]: {
        ...(fullSettings?.[meta.gatewayKey] || {}),
        enabled,
      },
    };
  };

  const onToggleChannel = async (id: string, enabled: boolean) => {
    const next = channels.map((c) => {
      if (c.id !== id) return c;
      const updated: PaymentChannelUiItem = {
        ...c,
        enabled,
        fault_offline: enabled ? false : c.fault_offline,
      };
      if (id === 'allinpay' && enabled && !c.allinpay_wechat_enabled && !c.allinpay_alipay_enabled) {
        updated.allinpay_wechat_enabled = true;
        updated.allinpay_alipay_enabled = true;
      }
      return updated;
    });
    try {
      const wasEnabled = !!channels.find((c) => c.id === id)?.enabled;
      await persistChannels(next, syncGatewayEnabled(id, enabled, next));
      message.destroy();
      message.success(enabled ? t('settings.pay_channel_enabled_toast', '已开启') : t('settings.pay_channel_disabled_toast', '已关闭'));
      if (id === 'antom' && enabled && !wasEnabled) {
        await syncAntomCatalog();
      }
    } catch (e) {
      console.error(e);
      await fetchSettings();
    }
  };

  const saveFailoverPolicies = async (
    nextPolicies: PaymentFailoverPolicy[],
    baseChannels: PaymentChannelUiItem[] = channels,
  ) => {
    // 严格保证最多只有 1 个策略处于启用状态
    let seenEnabled = false;
    const normalized = nextPolicies.map((p) => {
      if (p.enabled) {
        if (seenEnabled) return { ...p, enabled: false };
        seenEnabled = true;
      }
      return p;
    });
    const activePolicy = normalized.find((p) => p.enabled);
    const syncedChannels = baseChannels.map((c) => ({
      ...c,
      auto_offline_enabled: activePolicy ? activePolicy.auto_offline_channels.includes(c.id) : false,
      is_backup: activePolicy ? activePolicy.backup_channels.includes(c.id) : false,
    }));

    setFailoverPolicies(normalized);
    setChannels(mergeChannelList(syncedChannels));
    try {
      localStorage.setItem('tke_payment_failover_policies', JSON.stringify(normalized));
    } catch {
      // ignore storage errors
    }
    try {
      await persistChannels(syncedChannels, {}, normalized);
    } catch (e) {
      console.error(e);
      await fetchSettings();
    }
  };

  const handleCreatePolicy = async () => {
    const trimmed = newPolicyName.trim();
    if (!trimmed) {
      message.warning(t('settings.pay_policy_name_required', '请输入容灾策略名称'));
      return;
    }
    const newId = `policy_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
    const hasEnabled = failoverPolicies.some((p) => p.enabled);
    const created: PaymentFailoverPolicy = {
      id: newId,
      name: trimmed,
      enabled: !hasEnabled && failoverPolicies.length === 0,
      auto_offline_channels: [],
      backup_channels: [],
    };
    const next = [...failoverPolicies, created];
    setCreatePolicyModalOpen(false);
    setNewPolicyName('');
    await saveFailoverPolicies(next);
  };

  const handleDeletePolicy = async (policyId: string) => {
    const next = failoverPolicies.filter((p) => p.id !== policyId);
    if (editingPolicyId === policyId) {
      setEditingPolicyId(null);
    }
    await saveFailoverPolicies(next);
  };

  const handleRenamePolicy = async (policyId: string, rawName: string) => {
    const trimmed = rawName.trim();
    if (!trimmed) return;
    const target = failoverPolicies.find((p) => p.id === policyId);
    if (!target || target.name === trimmed) return;
    const next = failoverPolicies.map((p) => (p.id === policyId ? { ...p, name: trimmed } : p));
    await saveFailoverPolicies(next);
  };

  const handleTogglePolicy = async (policyId: string, enable: boolean) => {
    const target = failoverPolicies.find((p) => p.id === policyId);
    if (!target) return;
    if (enable) {
      for (const bid of target.backup_channels) {
        if (!isChannelGatewayReady(bid)) {
          const ch = channels.find((c) => c.id === bid);
          const chName = ch ? resolveChannelName(ch, 'zh') : bid;
          message.warning(t('settings.pay_backup_gateway_incomplete_enable', '请先在「支付渠道」中点击「配置」填写备用渠道「{{name}}」完整的网关密钥参数后再启用该策略', { name: chName }));
          return;
        }
      }
    }
    // 开启当前策略时自动关闭其它策略，保证全局至多仅启用 1 个策略
    const next = failoverPolicies.map((p) => ({
      ...p,
      enabled: p.id === policyId ? enable : false,
    }));
    await saveFailoverPolicies(next);
  };

  const handlePolicyChannelChange = async (
    policyId: string,
    group: 'auto_offline' | 'backup',
    channelId: string,
    add: boolean,
  ) => {
    if (group === 'backup' && add && !isChannelGatewayReady(channelId)) {
      const target = channels.find((c) => c.id === channelId);
      const name = target ? resolveChannelName(target, 'zh') : channelId;
      message.warning(t('settings.pay_backup_gateway_incomplete_add', '请先在「支付渠道」中点击「配置」填写「{{name}}」完整的网关密钥参数后再设为备用渠道', { name }));
      return;
    }
    const next = failoverPolicies.map((p) => {
      if (p.id !== policyId) return p;
      if (group === 'auto_offline') {
        const list = add
          ? Array.from(new Set([...p.auto_offline_channels, channelId]))
          : p.auto_offline_channels.filter((id) => id !== channelId);
        return { ...p, auto_offline_channels: list };
      } else {
        const list = add
          ? Array.from(new Set([...p.backup_channels, channelId]))
          : p.backup_channels.filter((id) => id !== channelId);
        return { ...p, backup_channels: list };
      }
    });
    await saveFailoverPolicies(next);
  };

  const handleClearChannelFaults = async (channelId: string) => {
    setClearingFaults(true);
    try {
      if (channelId === 'all') {
        const activeIds = Object.keys(channelFaults).filter(
          (cid) => (channelFaults[cid]?.logs?.length || 0) > 0,
        );
        await Promise.all(
          activeIds.map((cid) =>
            request.post(`/settings/payment-channels/${cid}/clear-faults`).catch(() => null),
          ),
        );
        setChannelFaults((prev) => {
          const next = { ...prev };
          Object.keys(next).forEach((cid) => {
            next[cid] = {
              ...next[cid],
              consecutive_failures: 0,
              consecutive_fatal_failures: 0,
              logs: [],
            };
          });
          return next;
        });
        message.success(t('settings.pay_faults_all_cleared', '全部渠道故障日志已清空'));
      } else {
        const cleared = await (request.post(`/settings/payment-channels/${channelId}/clear-faults`) as any);
        setChannelFaults((prev) => ({
          ...prev,
          [channelId]: cleared || { fault_offline: false, logs: [] },
        }));
        message.success(t('settings.pay_faults_channel_cleared', '该渠道故障日志已清空'));
      }
    } catch (e: any) {
      console.error('Failed to clear payment channel faults:', e);
    } finally {
      setClearingFaults(false);
    }
  };

  const handleDismissFaultAlert = (channelId: string) => {
    const fState = channelFaults[channelId];
    const stamp = String(fState?.fault_offline_at || fState?.logs?.[0]?.created_at || 'dismissed');
    setDismissedFaultAlerts((prev) => {
      const next = { ...prev, [channelId]: stamp };
      try {
        localStorage.setItem('tke_dismissed_payment_fault_alerts', JSON.stringify(next));
      } catch {
        // ignore storage quota errors
      }
      return next;
    });
    setChannelFaults((prev) => ({
      ...prev,
      [channelId]: prev[channelId]
        ? { ...prev[channelId], alert_dismissed: true }
        : { fault_offline: true, alert_dismissed: true, logs: [] },
    }));
    request.post(`/settings/payment-channels/${channelId}/dismiss-fault-alert`).catch(() => {});
  };

  useEffect(() => {
    if (editingId === 'lakala' && !watchedLakalaFlat) {
      const current: string[] = formDisplay.getFieldValue('lakala_supported_logos') || [];
      if (!current.includes(PAY_CHANNEL_SELF)) {
        formDisplay.setFieldValue('lakala_supported_logos', [PAY_CHANNEL_SELF, ...current]);
      }
    }
    if (editingId === 'antom' && !watchedAntomFlat) {
      const current: string[] = formDisplay.getFieldValue('antom_enabled_methods') || [];
      if (!current.includes(PAY_CHANNEL_SELF)) {
        formDisplay.setFieldValue('antom_enabled_methods', [PAY_CHANNEL_SELF, ...current]);
      }
    }
  }, [editingId, watchedLakalaFlat, watchedAntomFlat, formDisplay]);

  const onSortChange = async (id: string, sort_order: number) => {
    const next = channels.map((c) => (c.id === id ? { ...c, sort_order } : c));
    setChannels(mergeChannelList(next));
    try {
      await persistChannels(next);
    } catch (e) {
      console.error(e);
      await fetchSettings();
    }
  };

  const onFieldCommit = async (
    id: string,
    field: 'display_name' | 'display_name_en' | 'subtitle' | 'subtitle_en',
    raw: string,
  ) => {
    const meta = getChannelMeta(id);
    const defaultVal =
      field === 'display_name'
        ? meta?.defaultName || ''
        : field === 'display_name_en'
        ? meta?.defaultNameEn || ''
        : field === 'subtitle'
        ? meta?.defaultSubtitle || ''
        : meta?.defaultSubtitleEn || '';

    const trimmed = raw.trim();
    const val = !trimmed || trimmed === defaultVal ? null : trimmed;
    const currentItem = channels.find((c) => c.id === id);
    const prev = (currentItem?.[field] || '').trim() || null;
    const prevNorm = !prev || prev === defaultVal ? null : prev;

    if (prevNorm === val) return;

    const next = channels.map((c) => (c.id === id ? { ...c, [field]: val } : c));
    setChannels(mergeChannelList(next));
    try {
      await persistChannels(next);
    } catch (e) {
      console.error(e);
      await fetchSettings();
    }
  };

  const openConfig = async (id: string) => {
    const item = channels.find((c) => c.id === id);
    const meta = getChannelMeta(id);
    if (!item || !meta) return;
    if (id === 'artsapi_pay') {
      try {
        const current = artsConfig ?? await request.get<never, ArtsPayConfig>(artsPayEndpoint);
        setArtsConfig(current);
        formGateway.setFieldsValue({ channel: current.channel || 'antom', base_url: current.base_url || defaultArtsPayUrl, app_id: current.app_id || '', secret: '', webhook_secret: '' });
      } catch {
        return;
      }
    }
    setEditingId(id);
    formDisplay.setFieldsValue({
      enabled: item.enabled,
      sort_order: item.sort_order,
      display_name: item.display_name || '',
      display_name_en: item.display_name_en || '',
      subtitle: item.subtitle || '',
      subtitle_en: item.subtitle_en || '',
      logo_url: item.logo_url || '',
      amount_color: item.amount_color === 'green' ? 'green' : 'red',
      allinpay_wechat_enabled: item.allinpay_wechat_enabled !== false,
      allinpay_alipay_enabled: item.allinpay_alipay_enabled !== false,
      lakala_show_sub_channels: !!item.lakala_show_sub_channels,
      antom_show_sub_channels: !!item.antom_show_sub_channels,
      lakala_supported_logos: withChannelSelf(
        item.lakala_supported_logos?.length ? item.lakala_supported_logos : DEFAULT_LAKALA_SUPPORTED_LOGOS,
        item.lakala_show_parent !== false,
      ),
      currencies: item.currencies || [],
      recharge_limit_enabled: !!item.recharge_limit_enabled,
      min_recharge_amount: Number(item.min_recharge_amount) || 0,
      max_recharge_amount: Number(item.max_recharge_amount) || 0,
      fee_enabled: !!item.fee_enabled,
      fee_percent: Number(item.fee_percent) || 0,
      antom_enabled_methods: item.antom_show_parent === false ? [] : [PAY_CHANNEL_SELF],
    });
    if (id === 'antom') {
      try {
        const catalog = await (request.get('/settings/payment-antom/catalog') as any);
        const methods = Array.isArray(catalog?.methods) ? catalog.methods : [];
        setAntomCatalog(methods);
        formDisplay.setFieldValue(
          'antom_enabled_methods',
          withChannelSelf(
            methods.filter((m: { enabled?: boolean }) => m.enabled !== false).map((m: { paymentMethodType: string }) => m.paymentMethodType),
            item.antom_show_parent !== false,
          ),
        );
      } catch (e) {
        console.error(e);
        setAntomCatalog([]);
      }
    }
    let latestSettings = fullSettings;
    if (id === 'artsapi_pay') return;
    if (!latestSettings?.[meta.gatewayKey]) {
      try {
        const resp = await (request.get('/settings/full') as any);
        if (resp) {
          latestSettings = resp;
          setFullSettings(resp);
        }
      } catch (e) {
        console.error('Failed to reload full settings:', e);
      }
    }
    const gw = latestSettings?.[meta.gatewayKey] || {};
    formGateway.setFieldsValue({ ...gw });
    if (meta.gatewayKey === 'payment_wechat') {
      const hasPub = String(gw.public_key_id || '').trim() || String(gw.public_key || '').trim();
      setWechatVerifyMode(hasPub ? 'pubkey' : 'legacy');
    }
  };

  const closeEditor = () => {
    setEditingId(null);
    setActiveTab('channels');
    formDisplay.resetFields();
    formGateway.resetFields();
    setWechatVerifyMode('legacy');
  };

  const onSaveDrawer = async () => {
    if (!editingId) return;
    const meta = getChannelMeta(editingId);
    if (!meta) return;
    try {
      const displayValues = await formDisplay.validateFields();
      const draft = formGateway.getFieldsValue();
      // An unconfigured, disabled ArtsAPI channel can still save display-only changes.
      const emptyArtsPay = editingId === 'artsapi_pay' && !displayValues.enabled && !artsConfig?.app_id
        && draft.base_url === defaultArtsPayUrl && !draft.app_id && !draft.secret && !draft.webhook_secret;
      const gatewayValues = emptyArtsPay ? draft : await formGateway.validateFields();

      if (editingId === 'allinpay') {
        const wechatOn = !!displayValues.allinpay_wechat_enabled;
        const alipayOn = !!displayValues.allinpay_alipay_enabled;
        if (!wechatOn && !alipayOn) {
          message.error(t('settings.pay_allinpay_sub_required', '请至少开启一个通联子渠道（微信或支付宝）'));
          return;
        }
      }
      if (editingId === 'lakala') {
        const logos = (displayValues.lakala_supported_logos || []).filter((key: string) => key !== PAY_CHANNEL_SELF);
        if (logos.length === 0) {
          message.error(t('settings.pay_lakala_modes_required', '请至少勾选一种拉卡拉支持的支付方式'));
          return;
        }
      }
      if (editingId === 'antom' && antomCatalog.length > 0) {
        const methods = (displayValues.antom_enabled_methods || []).filter((key: string) => key !== PAY_CHANNEL_SELF);
        if (methods.length === 0) {
          message.error(t('settings.pay_antom_modes_required', '请至少勾选一种支付方式'));
          return;
        }
      }

      setSavingDrawer(true);

      const nextChannels = channels.map((c) => {
        if (c.id !== editingId) return c;
        const updated: PaymentChannelUiItem = {
          ...c,
          enabled: !!displayValues.enabled,
          sort_order: Number(displayValues.sort_order) || 0,
          display_name: (displayValues.display_name || '').trim() || null,
          display_name_en: (displayValues.display_name_en || '').trim() || null,
          subtitle: (displayValues.subtitle || '').trim() || null,
          subtitle_en: (displayValues.subtitle_en || '').trim() || null,
          logo_url: (displayValues.logo_url || '').trim() || null,
          amount_color: displayValues.amount_color === 'green' ? 'green' : 'red',
        };
        if (editingId === 'stripe' || editingId === 'antom' || editingId === 'infini' || editingId === 'artsapi_pay') {
          const picked: string[] = displayValues.currencies || [];
          updated.currencies = picked.length > 0 ? picked : null;
        }
        if (editingId === 'allinpay') {
          updated.allinpay_wechat_enabled = !!displayValues.allinpay_wechat_enabled;
          updated.allinpay_alipay_enabled = !!displayValues.allinpay_alipay_enabled;
        }
        if (editingId === 'lakala') {
          const picked: string[] = displayValues.lakala_supported_logos || [];
          const logos = picked.filter((key) => key !== PAY_CHANNEL_SELF);
          updated.lakala_wechat_enabled = logos.includes('wechat');
          updated.lakala_alipay_enabled = logos.includes('alipay');
          updated.lakala_show_sub_channels = !!displayValues.lakala_show_sub_channels;
          updated.lakala_show_parent = !displayValues.lakala_show_sub_channels || picked.includes(PAY_CHANNEL_SELF);
          updated.lakala_supported_logos = logos.length > 0 ? logos : DEFAULT_LAKALA_SUPPORTED_LOGOS;
        }
        if (editingId === 'antom') {
          const picked: string[] = displayValues.antom_enabled_methods || [];
          updated.antom_show_sub_channels = !!displayValues.antom_show_sub_channels;
          updated.antom_show_parent = !displayValues.antom_show_sub_channels || picked.includes(PAY_CHANNEL_SELF);
        }
        updated.recharge_limit_enabled = !!displayValues.recharge_limit_enabled;
        updated.min_recharge_amount = Number(displayValues.min_recharge_amount) || 0;
        updated.max_recharge_amount = Number(displayValues.max_recharge_amount) || 0;
        updated.fee_enabled = !!displayValues.fee_enabled;
        updated.fee_percent = Number(displayValues.fee_percent) || 0;
        if (displayValues.enabled) {
          updated.fault_offline = false;
        }
        return updated;
      });

      let gatewayPayload: Record<string, any> = {};
      if (editingId === 'artsapi_pay' && !emptyArtsPay && artsConfig) {
        const baseUrl = gatewayValues.base_url.trim().replace(/\/$/, '');
        const appId = gatewayValues.app_id.trim();
        const changed = gatewayValues.channel !== (artsConfig.channel || 'antom') || baseUrl !== artsConfig.base_url || appId !== artsConfig.app_id || !!gatewayValues.secret || !!gatewayValues.webhook_secret;
        if (changed || artsConfig.callback_changed) {
          await request.post(artsPayEndpoint, {
            base_url: baseUrl, app_id: appId, channel: gatewayValues.channel, secret: gatewayValues.secret || '', webhook_secret: gatewayValues.webhook_secret || '',
          });
          setArtsConfig({ callback: artsConfig.callback, base_url: baseUrl, app_id: appId, channel: gatewayValues.channel });
          formGateway.setFieldsValue({ secret: '', webhook_secret: '' });
        }
      } else if (meta.gatewayKey === 'payment_wechat') {
        gatewayPayload = {
          payment_wechat: {
            ...(fullSettings?.payment_wechat || {}),
            enabled: !!displayValues.enabled,
            mchid: gatewayValues.mchid || '',
            appid: gatewayValues.appid || '',
            api_v3_key: gatewayValues.api_v3_key || '',
            cert_serial_no: gatewayValues.cert_serial_no || '',
            private_key: gatewayValues.private_key || '',
            public_key_id: wechatVerifyMode === 'pubkey' ? (gatewayValues.public_key_id || '').trim() : '',
            public_key: wechatVerifyMode === 'pubkey' ? (gatewayValues.public_key || '').trim() : '',
          },
        };
      } else if (meta.gatewayKey === 'payment_alipay') {
        gatewayPayload = {
          payment_alipay: {
            ...(fullSettings?.payment_alipay || {}),
            enabled: !!displayValues.enabled,
            app_id: gatewayValues.app_id || '',
            private_key: gatewayValues.private_key || '',
            alipay_public_key: gatewayValues.alipay_public_key || '',
            sign_type: 'RSA2',
          },
        };
      } else if (meta.gatewayKey === 'payment_stripe') {
        gatewayPayload = {
          payment_stripe: {
            ...(fullSettings?.payment_stripe || {}),
            enabled: !!displayValues.enabled,
            secret_key: gatewayValues.secret_key || '',
            publishable_key: gatewayValues.publishable_key || '',
            webhook_secret: gatewayValues.webhook_secret || '',
          },
        };
      } else if (meta.gatewayKey === 'payment_hyperbc') {
        gatewayPayload = {
          payment_hyperbc: {
            ...(fullSettings?.payment_hyperbc || {}),
            enabled: !!displayValues.enabled,
            app_id: gatewayValues.app_id || '',
            merchant_private_key: gatewayValues.merchant_private_key || '',
            hyperbc_public_key: gatewayValues.hyperbc_public_key || '',
            api_url: gatewayValues.api_url || 'https://api.cipherbc.com/shopapi',
            crypto_exchange_rate: gatewayValues.crypto_exchange_rate || 1.0,
          },
        };
      } else if (meta.gatewayKey === 'payment_allinpay') {
        gatewayPayload = {
          payment_allinpay: {
            enabled: !!displayValues.enabled,
            cusid: gatewayValues.cusid || '',
            appid: gatewayValues.appid || '',
            merchant_private_key: gatewayValues.merchant_private_key || '',
            allinpay_public_key: gatewayValues.allinpay_public_key || '',
            sign_type: 'RSA',
            api_url: gatewayValues.api_url || 'https://vsp.allinpay.com/apiweb',
            version: gatewayValues.version || '11',
          },
        };
      } else if (meta.gatewayKey === 'payment_lakala') {
        gatewayPayload = {
          payment_lakala: {
            enabled: !!displayValues.enabled,
            merchant_no: (gatewayValues.merchant_no || '').trim(),
            term_no: (gatewayValues.term_no || '').trim(),
            org_no: (gatewayValues.org_no || '').trim(),
            appid: (gatewayValues.appid || '').trim(),
            serial_no: (gatewayValues.serial_no || '').trim(),
            merchant_private_key: (gatewayValues.merchant_private_key || '').trim(),
            lakala_public_key: (gatewayValues.lakala_public_key || '').trim(),
            api_url: (gatewayValues.api_url || 'https://s2.lakala.com').trim(),
          },
        };
      } else if (meta.gatewayKey === 'payment_infini') {
        gatewayPayload = {
          payment_infini: {
            enabled: !!displayValues.enabled,
            key_id: gatewayValues.key_id.trim(),
            merchant_private_key: gatewayValues.merchant_private_key.trim(),
            webhook_secret: gatewayValues.webhook_secret.trim(),
          },
        };
      } else if (meta.gatewayKey === 'payment_anyway') {
        gatewayPayload = {
          payment_anyway: {
            ...(fullSettings?.payment_anyway || {}),
            enabled: !!displayValues.enabled,
            api_key: (gatewayValues.api_key || '').trim(),
          },
        };
      } else if (meta.gatewayKey === 'payment_antom') {
        gatewayPayload = {
          payment_antom: {
            enabled: !!displayValues.enabled,
            client_id: (gatewayValues.client_id || '').trim(),
            merchant_private_key: (gatewayValues.merchant_private_key || '').trim(),
            antom_public_key: (gatewayValues.antom_public_key || '').trim(),
            key_version: (gatewayValues.key_version || '1').trim(),
            api_url: (gatewayValues.api_url || 'https://open-sea-global.alipay.com').trim(),
          },
        };
      }

      const antomTurnedOn = editingId === 'antom' && !!displayValues.enabled && !channels.find((c) => c.id === 'antom')?.enabled;
      await persistChannels(nextChannels, gatewayPayload);
      message.destroy();
      message.success(t('settings.pay_channel_saved_toast', '支付渠道配置已保存'));
      if (antomTurnedOn) {
        await syncAntomCatalog();
      } else if (editingId === 'antom' && antomCatalog.length > 0) {
        await request.post('/settings/payment-antom/catalog', {
          methods: (displayValues.antom_enabled_methods || []).filter((key: string) => key !== PAY_CHANNEL_SELF),
        });
      }
      closeEditor();
      await fetchSettings();
    } catch (error: any) {
      if (error?.errorFields || editingId === 'artsapi_pay') return;
      console.error('Save channel error:', error);
    } finally {
      setSavingDrawer(false);
    }
  };

  const onCurrencySaved = (updatedSettings: any) => {
    updateStoreSettings(updatedSettings);
    setFullSettings((prev: any) => ({ ...(prev || {}), ...(updatedSettings || {}) }));
    fetchFxOverview();
  };

  const notifyUrlBlock = (url: string, label: string) => (
    <div style={{
      display: 'flex', alignItems: 'center', gap: 8,
      background: 'rgba(22, 119, 255, 0.06)',
      border: '1px dashed rgba(22, 119, 255, 0.3)',
      borderRadius: 8, padding: '10px 14px', marginBottom: 8,
    }}>
      <LinkOutlined style={{ color: '#1677ff', flexShrink: 0 }} />
      <div style={{ flex: 1, minWidth: 0 }}>
        <Text type="secondary" style={{ fontSize: 11, display: 'block' }}>{label}</Text>
        <Text copyable={{ text: url }} style={{ fontFamily: 'monospace', fontSize: 12, wordBreak: 'break-all' }}>{url}</Text>
      </div>
    </div>
  );

  const channelIcon = (id: string, logoUrl?: string | null, size = 22) => {
    const url = (logoUrl || '').trim();
    if (url) {
      return <Image src={url} width={size} height={size} preview={false} style={{ objectFit: 'contain', borderRadius: 4 }} />;
    }
    const meta = getChannelMeta(id);
    const color = meta?.accent || '#666';
    if (id === 'alipay') return <AlipayCircleOutlined style={{ fontSize: size, color }} />;
    if (id === 'wechat') return <WechatOutlined style={{ fontSize: size, color }} />;
    if (id === 'allinpay') return <ThunderboltOutlined style={{ fontSize: size, color }} />;
    if (id === 'lakala') return <LakalaIcon style={{ fontSize: size, color }} />;
    if (id === 'antom') return <AntomIcon style={{ fontSize: size }} />;
    if (id === 'stripe' || id === 'anyway' || id === 'infini') return <CreditCardOutlined style={{ fontSize: size, color }} />;
    if (id === 'hyperbc') return <span style={{ fontSize: size - 2, fontWeight: 'bold', color }}>₿</span>;
    return <BankOutlined style={{ fontSize: size, color }} />;
  };

  const sortedChannels = useMemo(
    () => [...channels].sort((a, b) => (b.sort_order || 0) - (a.sort_order || 0) || a.id.localeCompare(b.id)),
    [channels],
  );
  const faceSensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 6 } }));
  const faceTiles = useMemo(() => {
    const natural: { key: string; name: string; badge?: string; badgeColor?: string; icon: React.ReactNode }[] = [];
    const antomOn = antomCatalog.filter((mode) => mode.enabled !== false);
    for (const channel of sortedChannels) {
      if (!channel.enabled) continue;
      const parent = {
        key: channel.id,
        name: resolveChannelName(channel, 'zh'),
        badge: resolveChannelSubtitle(channel, 'zh') || undefined,
        badgeColor: getChannelMeta(channel.id)?.accent,
        icon: channelIcon(channel.id, channel.logo_url, 22),
      };
      const subs: typeof natural = [];
      if (channel.id === 'lakala' && channel.lakala_show_sub_channels) {
        for (const modeKey of getLakalaSupportedLogos(channel)) {
          const mode = LAKALA_OFFICIAL_PAY_MODES.find((item) => item.key === modeKey);
          subs.push({
            key: `lakala_${modeKey}`,
            name: mode?.label || modeKey,
            badge: '拉卡拉',
            badgeColor: mode?.accent || '#1677ff',
            icon: modeKey === 'wechat'
              ? <WechatOutlined style={{ fontSize: 22, color: '#07c160' }} />
              : modeKey === 'alipay'
                ? <AlipayCircleOutlined style={{ fontSize: 22, color: '#1677ff' }} />
                : <OfficialPayLogo mode={modeKey} size={22} />,
          });
        }
      }
      if (channel.id === 'antom' && channel.antom_show_sub_channels) {
        for (const mode of antomOn) {
          const code = (mode.paymentMethodType || '').trim();
          if (!code) continue;
          subs.push({
            key: `antom:${code}`,
            name: mode.name || code,
            badge: 'Antom',
            badgeColor: '#0284c7',
            icon: <AntomMethodIcon code={code} fallbackUrl={mode.logoUrl} size={26} />,
          });
        }
      }
      const hideParent = subs.length > 0 && (
        (channel.id === 'lakala' && channel.lakala_show_parent === false)
        || (channel.id === 'antom' && channel.antom_show_parent === false)
      );
      if (!hideParent) natural.push(parent);
      natural.push(...subs);
    }
    return orderByDisplayKeys(natural, displayOrder);
  }, [sortedChannels, displayOrder, antomCatalog]);
  const onFaceDragEnd = async (event: DragEndEvent) => {
    const { active, over } = event;
    if (!over || active.id === over.id) return;
    const keys = faceTiles.map((item) => item.key);
    const oldIndex = keys.indexOf(String(active.id));
    const newIndex = keys.indexOf(String(over.id));
    if (oldIndex < 0 || newIndex < 0) return;
    const nextOrder = arrayMove(keys, oldIndex, newIndex);
    setDisplayOrder(nextOrder);
    try {
      await persistChannels(channels, {}, failoverPolicies, nextOrder);
    } catch (e) {
      console.error(e);
      await fetchSettings();
    }
  };

  const editingMeta = editingId ? getChannelMeta(editingId) : undefined;
  const editingFx = fxOverview?.channels.find((c) => c.id === editingId);

  const renderGatewayFields = () => {
    if (!editingMeta) return null;
    const key = editingMeta.gatewayKey;
    if (key === 'payment_artsapi_pay' && artsConfig) return (
      <ArtsPaySettings
        callbackBlock={notifyUrlBlock(artsConfig.callback, 'ArtsAPI Webhook 回调地址')}
        hasCredentials={!!artsConfig.app_id}
      />
    );

    if (key === 'payment_wechat') {
      return (
        <>
          {notifyUrlBlock(notifyUrl('wechat'), t('settings.pay_wechat_notify_url', '微信支付异步回调通知地址'))}
          <Text type="secondary" style={{ display: 'block', fontSize: 12, marginBottom: 12 }}>
            {t('settings.pay_wechat_shared_hint', '商户平台 → 账户中心 → API安全。下面五项新老商户号都要填，用来下单。')}
          </Text>
          <Form.Item label={t('settings.pay_wechat_mchid_label', '商户号 (MCHID)')} name="mchid" rules={[{ required: true, message: t('settings.pay_wechat_mchid_required', '请输入微信支付商户号') }]}>
            <Input placeholder={t('settings.pay_wechat_mchid_placeholder', '例如：1900000109')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_wechat_appid_label', '应用 AppID')} name="appid" rules={[{ required: true, message: t('settings.pay_wechat_appid_required', '请输入绑定的 AppID') }]} extra={t('settings.pay_wechat_appid_extra', '已绑定该商户号的公众号或小程序 AppID')}>
            <Input placeholder={t('settings.pay_wechat_appid_placeholder', '例如：wx8888888888888888')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_wechat_apiv3_label', 'API v3 密钥')} name="api_v3_key" rules={[{ required: true, message: t('settings.pay_wechat_apiv3_required', '请输入 API v3 密钥') }]} extra={t('settings.pay_wechat_apiv3_extra', 'API安全里自己设置的 32 位密钥，平台不回显')}>
            <MaskedSecretInput
              placeholder={t('settings.pay_wechat_apiv3_placeholder', '32位字符串密钥')}
              onRequestPlain={requestSettingSecret('payment_wechat', 'api_v3_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_wechat_cert_serial_label', '商户证书序列号')} name="cert_serial_no" rules={[{ required: true, message: t('settings.pay_wechat_cert_serial_required', '请输入商户证书序列号') }]} extra={t('settings.pay_wechat_cert_serial_extra', '商户API证书的序列号，和下面私钥同一套')}>
            <Input placeholder={t('settings.pay_wechat_cert_serial_placeholder', '例如：7F5C2B3A...')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_wechat_private_key_label', '商户私钥 (apiclient_key.pem)')} name="private_key" rules={[{ required: true, message: t('settings.pay_wechat_private_key_required', '请粘贴私钥全部内容') }]}>
            <MaskedSecretInput
              multiline
              rows={5}
              placeholder="-----BEGIN PRIVATE KEY-----"
              onRequestPlain={requestSettingSecret('payment_wechat', 'private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_wechat_verify_mode', '回调验签')} style={{ marginBottom: 8 }}>
            <Radio.Group
              optionType="button"
              buttonStyle="solid"
              value={wechatVerifyMode}
              onChange={(e) => setWechatVerifyMode(e.target.value as 'legacy' | 'pubkey')}
              options={[
                { label: t('settings.pay_wechat_mode_legacy', '老商户号'), value: 'legacy' },
                { label: t('settings.pay_wechat_mode_pubkey', '新商户号'), value: 'pubkey' },
              ]}
            />
          </Form.Item>
          <Text type="secondary" style={{ display: 'block', fontSize: 12, marginBottom: 12 }}>
            {wechatVerifyMode === 'legacy'
              ? t('settings.pay_wechat_mode_legacy_hint', '系统自动下载平台证书，不用再填。')
              : t('settings.pay_wechat_mode_pubkey_hint', '同一页「微信支付公钥」：复制公钥 ID，下载公钥后粘贴。')}
          </Text>
          {wechatVerifyMode === 'pubkey' && (
            <>
              <Form.Item label={t('settings.pay_wechat_public_key_id_label', '微信支付公钥 ID')} name="public_key_id" rules={[{ required: true, message: t('settings.pay_wechat_public_key_id_required', '请填写公钥 ID') }]}>
                <Input placeholder="PUB_KEY_ID_" />
              </Form.Item>
              <Form.Item label={t('settings.pay_wechat_public_key_label', '微信支付公钥')} name="public_key" rules={[{ required: true, message: t('settings.pay_wechat_public_key_required', '请粘贴微信支付公钥') }]}>
                <Input.TextArea rows={4} placeholder="-----BEGIN PUBLIC KEY-----" style={{ fontFamily: 'monospace', fontSize: 12 }} />
              </Form.Item>
            </>
          )}
        </>
      );
    }

    if (key === 'payment_alipay') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_alipay_guide_title', '支付宝电脑网站支付接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>1. {t('settings.pay_wechat_guide_1_prefix', '登录')} <a href="https://open.alipay.com" target="_blank" rel="noreferrer">{t('settings.pay_alipay_open_platform', '支付宝开放平台')}</a> {t('settings.pay_alipay_guide_1_suffix', '创建应用并获取 App ID')}</div>
              <div>2. {t('settings.pay_alipay_guide_2', '配置 RSA2 密钥，签约电脑网站支付')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('alipay'), t('settings.pay_alipay_notify_url', '支付宝异步回调通知地址'))}
          <Form.Item label="App ID" name="app_id" rules={[{ required: true, message: t('settings.pay_alipay_appid_required', '请输入支付宝应用 AppID') }]}>
            <Input placeholder={t('settings.pay_alipay_appid_placeholder', '例如：2021000000000000')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_alipay_private_key_label', '应用私钥')} name="private_key" rules={[{ required: true, message: t('settings.pay_alipay_private_key_required', '请输入应用私钥') }]}>
            <MaskedSecretInput
              multiline
              rows={5}
              placeholder={t('settings.pay_alipay_private_key_placeholder', '粘贴 RSA2 应用私钥')}
              onRequestPlain={requestSettingSecret('payment_alipay', 'private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_alipay_public_key_label', '支付宝公钥')} name="alipay_public_key" rules={[{ required: true, message: t('settings.pay_alipay_public_key_required', '请输入支付宝公钥') }]}>
            <Input.TextArea rows={4} placeholder={t('settings.pay_alipay_public_key_placeholder', '粘贴支付宝公钥')} style={{ fontFamily: 'monospace', fontSize: 12 }} />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_stripe') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_stripe_guide_title', 'Stripe Checkout 接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>{t('settings.pay_stripe_guide_1', '1. 在 Stripe Dashboard 获取 Secret Key / Publishable Key')}</div>
              <div>{t('settings.pay_stripe_guide_2', '2. Webhooks 监听 checkout.session.completed，填入下方回调地址')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('stripe'), t('settings.pay_stripe_notify_url', 'Stripe Webhook 回调地址'))}
          <Form.Item label="Secret Key" name="secret_key" rules={[{ required: true, message: t('settings.pay_stripe_sk_required', '请输入 Stripe Secret Key') }]}>
            <MaskedSecretInput
              placeholder={t('settings.pay_stripe_sk_placeholder', 'sk_live_xxxx 或 sk_test_xxxx')}
              onRequestPlain={requestSettingSecret('payment_stripe', 'secret_key')}
            />
          </Form.Item>
          <Form.Item label="Publishable Key" name="publishable_key" rules={[{ required: true, message: t('settings.pay_stripe_pk_required', '请输入 Stripe Publishable Key') }]}>
            <Input placeholder={t('settings.pay_stripe_pk_placeholder', 'pk_live_xxxx 或 pk_test_xxxx')} />
          </Form.Item>
          <Form.Item label="Webhook Signing Secret" name="webhook_secret" rules={[{ required: true, message: t('settings.pay_stripe_whsec_required', '请输入 Webhook Secret') }]}>
            <MaskedSecretInput
              placeholder="whsec_xxxx"
              onRequestPlain={requestSettingSecret('payment_stripe', 'webhook_secret')}
            />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_hyperbc') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_hyperbc_guide_title', 'HyperBC 接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>{t('settings.pay_hyperbc_guide_desc', '在 HyperBC 商户后台获取 APP_ID 与密钥，并配置回调地址')}</div>}
          />
          {notifyUrlBlock(notifyUrl('hyperbc'), t('settings.pay_hyperbc_notify_url', 'HyperBC 异步回调通知地址'))}
          <Form.Item label="APP_ID" name="app_id" rules={[{ required: true, message: t('settings.pay_hyperbc_appid_required', '请输入 APP_ID') }]}>
            <Input />
          </Form.Item>
          <Form.Item label={t('settings.pay_merchant_rsa_private_key', '商户 RSA 私钥')} name="merchant_private_key" rules={[{ required: true, message: t('settings.pay_merchant_private_key_required', '请输入商户私钥') }]}>
            <MaskedSecretInput
              multiline
              rows={4}
              onRequestPlain={requestSettingSecret('payment_hyperbc', 'merchant_private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_hyperbc_public_key', 'HyperBC 平台公钥')} name="hyperbc_public_key" rules={[{ required: true, message: t('settings.pay_platform_public_key_required', '请输入平台公钥') }]}>
            <Input.TextArea rows={4} style={{ fontFamily: 'monospace', fontSize: 12 }} />
          </Form.Item>
          <Form.Item label={t('settings.pay_api_url_label', 'API 接口地址')} name="api_url">
            <Input placeholder="https://api.cipherbc.com/shopapi" />
          </Form.Item>
          <Form.Item label={t('settings.pay_crypto_rate_label', '加密货币汇率')} name="crypto_exchange_rate" rules={[{ required: true }]}>
            <InputNumber min={0.01} step={0.1} style={{ width: '100%' }} />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_allinpay') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_allinpay_guide_title', '通联收银宝接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>{t('settings.pay_allinpay_guide_desc', '通联支付为单一通道，可在上方分别开启微信 / 支付宝子渠道；用户端默认看到「通联支付」。')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('allinpay'), t('settings.pay_allinpay_notify_url', '通联支付异步回调通知地址'))}
          <Form.Item label={t('settings.pay_allinpay_cusid_label', '商户号 (cusid)')} name="cusid" rules={[{ required: true, message: t('settings.pay_allinpay_cusid_required', '请输入通联商户号') }]}>
            <Input />
          </Form.Item>
          <Form.Item label={t('settings.pay_allinpay_appid_label', '应用ID (appid)')} name="appid" rules={[{ required: true, message: t('settings.pay_allinpay_appid_required', '请输入通联应用ID') }]}>
            <Input />
          </Form.Item>
          <Form.Item label={t('settings.pay_merchant_rsa_private_key', '商户 RSA 私钥')} name="merchant_private_key" rules={[{ required: true, message: t('settings.pay_merchant_private_key_required', '请输入商户私钥') }]}>
            <MaskedSecretInput
              multiline
              rows={4}
              onRequestPlain={requestSettingSecret('payment_allinpay', 'merchant_private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_allinpay_public_key', '通联 RSA 公钥')} name="allinpay_public_key" rules={[{ required: true, message: t('settings.pay_allinpay_public_key_required', '请输入通联平台公钥') }]}>
            <Input.TextArea rows={4} style={{ fontFamily: 'monospace', fontSize: 12 }} />
          </Form.Item>
          <Form.Item label={t('settings.pay_gateway_url_label', 'API 接口网关地址')} name="api_url" rules={[{ required: true }]} initialValue="https://vsp.allinpay.com/apiweb">
            <Input />
          </Form.Item>
          <Form.Item label={t('settings.pay_protocol_version_label', '协议版本号')} name="version" rules={[{ required: true }]} initialValue="11">
            <Input />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_lakala') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_lakala_guide_title', '拉卡拉聚合支付接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>{t('settings.pay_lakala_guide_1', '拉卡拉为聚合主扫支付（C扫B 预下单），支持微信、支付宝扫码付款；用户端原地渲染原生支付二维码。')}</div>
              <div>{t('settings.pay_lakala_guide_2', '回调通知地址会在每次预下单时自动提交，如拉卡拉开放平台需登记，可复制下方地址填写。')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('lakala'), t('settings.pay_lakala_notify_url', '拉卡拉支付异步回调通知地址'))}
          <Form.Item label={t('settings.pay_lakala_merchant_no_label', '商户号 (merchant_no)')} name="merchant_no" rules={[{ required: true, message: t('settings.pay_lakala_merchant_no_required', '请输入拉卡拉商户号') }]}>
            <Input placeholder={t('settings.pay_lakala_merchant_no_placeholder', '如 822000000000001')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_lakala_term_no_label', '终端号 (term_no)')} name="term_no" rules={[{ required: true, message: t('settings.pay_lakala_term_no_required', '请输入拉卡拉终端号') }]}>
            <Input placeholder={t('settings.pay_lakala_term_no_placeholder', '如 P0000001')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_lakala_org_no_label', '机构号 (org_no)')} name="org_no">
            <Input placeholder={t('settings.pay_lakala_org_no_placeholder', '选填，如 100000')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_lakala_appid_label', '开放平台 AppID (appid)')} name="appid" rules={[{ required: true, message: t('settings.pay_lakala_appid_required', '请输入拉卡拉 AppID') }]}>
            <Input placeholder={t('settings.pay_lakala_appid_placeholder', '如 OP10000000')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_lakala_serial_no_label', '证书序列号 (serial_no)')} name="serial_no" rules={[{ required: true, message: t('settings.pay_lakala_serial_no_required', '请输入证书序列号') }]}>
            <Input placeholder={t('settings.pay_lakala_serial_no_placeholder', '如 0123456789AB')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_merchant_rsa_private_key', '商户 RSA 私钥')} name="merchant_private_key" rules={[{ required: true, message: t('settings.pay_merchant_private_key_required', '请输入商户私钥') }]}>
            <MaskedSecretInput
              multiline
              rows={4}
              placeholder={t('settings.pay_private_key_pem_placeholder', '-----BEGIN PRIVATE KEY----- ... 或 Base64')}
              onRequestPlain={requestSettingSecret('payment_lakala', 'merchant_private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_lakala_public_key_label', '拉卡拉平台 RSA 公钥')} name="lakala_public_key" rules={[{ required: true, message: t('settings.pay_lakala_public_key_required', '请输入拉卡拉平台公钥') }]}>
            <Input.TextArea rows={4} style={{ fontFamily: 'monospace', fontSize: 12 }} placeholder={t('settings.pay_public_key_pem_placeholder', '-----BEGIN PUBLIC KEY----- ... 或 Base64')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_gateway_url_label', 'API 接口网关地址')} name="api_url" rules={[{ required: true }]} initialValue="https://s2.lakala.com">
            <Input placeholder={t('settings.pay_lakala_api_url_placeholder', '默认: https://s2.lakala.com')} />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_infini') {
      return (
        <>
          <Alert type="info" showIcon title={t('settings.pay_infini_guide')} />
          {notifyUrlBlock(notifyUrl('infini'), 'Infini Webhook URL')}
          <Form.Item label="Key ID" name="key_id" rules={[{ required: true, pattern: /^[1-9A-HJ-NP-Za-km-z]{32}$/, message: t('settings.pay_infini_key_id') }]}>
            <Input autoComplete="off" />
          </Form.Item>
          <Form.Item label={t('settings.pay_infini_private_key')} tooltip="PKCS#8 PEM" name="merchant_private_key" rules={[{ required: true, whitespace: true }]}>
            <MaskedSecretInput multiline rows={4} placeholder="-----BEGIN PRIVATE KEY-----" onRequestPlain={requestSettingSecret('payment_infini', 'merchant_private_key')} />
          </Form.Item>
          <Form.Item label="Webhook Secret" name="webhook_secret" rules={[{ required: true, whitespace: true }]}>
            <MaskedSecretInput onRequestPlain={requestSettingSecret('payment_infini', 'webhook_secret')} />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_anyway') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_anyway_guide_title', 'Anyway Checkout 接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>1. {t('settings.pay_anyway_guide_1_prefix', '在')} <a href="https://app.anyway.sh" target="_blank" rel="noreferrer">Anyway</a> {t('settings.pay_anyway_guide_1_suffix', '完成企业认证与账户审核，开通银行卡 / 美元收款')}</div>
              <div>2. {t('settings.pay_anyway_guide_2', 'Business → Developers → API Keys 创建 Merchant API Key')}</div>
              <div>3. {t('settings.pay_anyway_guide_3', 'Developers → Webhooks 添加下方地址并订阅 order.paid；验签使用平台公钥，无需填写密钥')}</div>
              <div>4. {t('settings.pay_anyway_guide_4', '只收 USD：默认货币不是 USD 时，需在货币设置里开启实时汇率或配置手动汇率')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('anyway'), t('settings.pay_anyway_notify_url', 'Anyway Webhook 回调地址'))}
          <Form.Item label="Merchant API Key" name="api_key" rules={[{ required: true, message: t('settings.pay_anyway_api_key_required', '请输入 Anyway Merchant API Key') }]}>
            <MaskedSecretInput
              placeholder="ak_xxxx"
              onRequestPlain={requestSettingSecret('payment_anyway', 'api_key')}
            />
          </Form.Item>
        </>
      );
    }

    if (key === 'payment_antom') {
      return (
        <>
          <Alert type="info" showIcon style={{ borderRadius: 8 }}
            message={t('settings.pay_antom_guide_title', 'Antom（蚂蚁国际）全球支付接入指引')}
            description={<div style={{ fontSize: 13, lineHeight: 1.8 }}>
              <div>{t('settings.pay_antom_guide_1', '1. Antom 提供 CKP（Cashier Payment）全托管全球收银台，支持 Visa/MasterCard 等全球信用卡及各类主流电子钱包。')}</div>
              <div>{t('settings.pay_antom_guide_2', '2. 异步通知地址（paymentNotifyUrl）会在发起支付时随请求动态提交；若 Antom 开发者中心要求在控制台预置通知地址，请复制下方地址。')}</div>
              <div>{t('settings.pay_antom_guide_3', '3. 沙箱联调时，Client ID 需以 SANDBOX_ 开头，系统会自动调用沙箱接口端点。')}</div>
            </div>}
          />
          {notifyUrlBlock(notifyUrl('antom'), t('settings.pay_antom_notify_url', 'Antom 支付异步回调通知地址'))}
          <Form.Item label={t('settings.pay_antom_client_id_label', '商户 Client ID')} name="client_id" rules={[{ required: true, message: t('settings.pay_antom_client_id_required', '请输入 Client ID') }]}>
            <Input placeholder={t('settings.pay_antom_client_id_placeholder', '生产如 2188... 或沙箱如 SANDBOX_XXXXXXXXXXXX')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_antom_private_key_label', '商户 RSA 私钥 (PKCS#8 / PKCS#1)')} name="merchant_private_key" rules={[{ required: true, message: t('settings.pay_merchant_private_key_required', '请输入商户私钥') }]}>
            <MaskedSecretInput
              multiline
              rows={4}
              placeholder={t('settings.pay_private_key_pem_placeholder', '-----BEGIN PRIVATE KEY----- ... 或 Base64')}
              onRequestPlain={requestSettingSecret('payment_antom', 'merchant_private_key')}
            />
          </Form.Item>
          <Form.Item label={t('settings.pay_antom_public_key_label', 'Antom 平台 RSA 公钥')} name="antom_public_key" rules={[{ required: true, message: t('settings.pay_antom_public_key_required', '请输入 Antom 平台公钥') }]}>
            <Input.TextArea rows={4} style={{ fontFamily: 'monospace', fontSize: 12 }} placeholder={t('settings.pay_public_key_pem_placeholder', '-----BEGIN PUBLIC KEY----- ... 或 Base64')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_antom_key_version_label', '密钥版本号 (keyVersion)')} name="key_version" rules={[{ required: true }]} initialValue="1">
            <Input placeholder={t('settings.pay_antom_key_version_placeholder', '默认: 1')} />
          </Form.Item>
          <Form.Item label={t('settings.pay_gateway_url_label', 'API 接口网关地址')} name="api_url" rules={[{ required: true }]} initialValue="https://open-sea-global.alipay.com">
            <Input placeholder={t('settings.pay_antom_api_url_placeholder', '默认: https://open-sea-global.alipay.com')} />
          </Form.Item>
        </>
      );
    }

    return null;
  };

  const channelColumns = [
    {
      title: 'Logo',
      key: 'logo',
      width: 68,
      align: 'center' as const,
      render: (_: unknown, record: PaymentChannelUiItem) => (
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
          {channelIcon(record.id, record.logo_url, 26)}
        </div>
      ),
    },
    {
      title: t('settings.pay_col_zh_config', '中文配置'),
      key: 'zh_config',
      width: 220,
      render: (_: unknown, record: PaymentChannelUiItem) => {
        const meta = getChannelMeta(record.id);
        const nameZh = resolveChannelName(record, 'zh');
        const subHint = record.id === 'allinpay'
          ? [
              record.allinpay_wechat_enabled !== false ? t('settings.pay_sub_wechat', '微信') : null,
              record.allinpay_alipay_enabled !== false ? t('settings.pay_sub_alipay', '支付宝') : null,
            ].filter(Boolean).join(' / ') || t('settings.pay_no_sub_channel', '未开子渠道')
          : record.id === 'lakala'
          ? (() => {
              const logos = record.lakala_supported_logos?.length
                ? record.lakala_supported_logos
                : DEFAULT_LAKALA_SUPPORTED_LOGOS;
              const labels = logos.map((k) => LAKALA_OFFICIAL_PAY_MODES.find((m) => m.key === k)?.label || k);
              return t('settings.pay_lakala_aggregate_prefix', '聚合展示：{{labels}}', { labels: labels.join(' / ') });
            })()
          : '';
        const isEditing = editingSubtitleField === `${record.id}:subtitle`;
        const subZhDisplay = record.subtitle || meta?.defaultSubtitle || t('settings.pay_none_text', '无');

        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <div style={{ fontWeight: 600, fontSize: 14 }}>{nameZh}</div>
            {isEditing ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginTop: 2 }}>
                <Input
                  size="small"
                  autoFocus
                  value={editingSubtitleVal}
                  placeholder={meta?.defaultSubtitle || t('settings.pay_none_text', '无')}
                  maxLength={32}
                  allowClear
                  onChange={(e) => setEditingSubtitleVal(e.target.value)}
                  onPressEnter={() => {
                    onFieldCommit(record.id, 'subtitle', editingSubtitleVal);
                    setEditingSubtitleField(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') setEditingSubtitleField(null);
                  }}
                  style={{ width: 130 }}
                />
                <Button
                  size="small"
                  type="text"
                  icon={<CheckOutlined style={{ color: '#52c41a' }} />}
                  onClick={() => {
                    onFieldCommit(record.id, 'subtitle', editingSubtitleVal);
                    setEditingSubtitleField(null);
                  }}
                  title={t('common.save')}
                />
                <Button
                  size="small"
                  type="text"
                  icon={<CloseOutlined style={{ color: '#ff4d4f' }} />}
                  onClick={() => setEditingSubtitleField(null)}
                  title={t('common.cancel')}
                />
              </div>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 2 }}>
                <Text
                  type="secondary"
                  style={{
                    fontSize: 13,
                    maxWidth: 160,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {subZhDisplay}
                </Text>
                <Button
                  type="text"
                  size="small"
                  icon={<EditOutlined style={{ fontSize: 13, color: '#1677ff' }} />}
                  onClick={() => {
                    setEditingSubtitleField(`${record.id}:subtitle`);
                    setEditingSubtitleVal(record.subtitle ?? meta?.defaultSubtitle ?? '');
                  }}
                  title={t('settings.pay_edit_subtitle_tooltip', '编辑副标题')}
                  style={{ padding: '0 2px', height: 20 }}
                />
              </div>
            )}
            {subHint ? (
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                {t('settings.pay_sub_channel_prefix', '子渠道：{{hint}}', { hint: subHint })}
              </Text>
            ) : null}
            {record.recharge_limit_enabled ? (
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                {t('settings.pay_channel_limit_prefix', '单独限额：{{limit}}', { limit: formatChannelRechargeLimit(record, t) })}
              </Text>
            ) : null}
            {record.fee_enabled && Number(record.fee_percent) > 0 ? (
              <Text type="secondary" style={{ fontSize: 11, display: 'block', marginTop: 2 }}>
                {t('settings.pay_channel_fee_prefix', '手续费：{{percent}}%', { percent: Number(record.fee_percent) })}
              </Text>
            ) : null}
          </div>
        );
      },
    },
    {
      title: t('settings.pay_col_en_config', '英文配置'),
      key: 'en_config',
      width: 220,
      render: (_: unknown, record: PaymentChannelUiItem) => {
        const meta = getChannelMeta(record.id);
        const nameEn = resolveChannelName(record, 'en');
        const isEditing = editingSubtitleField === `${record.id}:subtitle_en`;
        const subEnDisplay = record.subtitle_en || meta?.defaultSubtitleEn || 'None';

        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <div style={{ fontWeight: 600, fontSize: 14 }}>{nameEn}</div>
            {isEditing ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginTop: 2 }}>
                <Input
                  size="small"
                  autoFocus
                  value={editingSubtitleVal}
                  placeholder={meta?.defaultSubtitleEn || 'None'}
                  maxLength={32}
                  allowClear
                  onChange={(e) => setEditingSubtitleVal(e.target.value)}
                  onPressEnter={() => {
                    onFieldCommit(record.id, 'subtitle_en', editingSubtitleVal);
                    setEditingSubtitleField(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') setEditingSubtitleField(null);
                  }}
                  style={{ width: 130 }}
                />
                <Button
                  size="small"
                  type="text"
                  icon={<CheckOutlined style={{ color: '#52c41a' }} />}
                  onClick={() => {
                    onFieldCommit(record.id, 'subtitle_en', editingSubtitleVal);
                    setEditingSubtitleField(null);
                  }}
                  title="Save"
                />
                <Button
                  size="small"
                  type="text"
                  icon={<CloseOutlined style={{ color: '#ff4d4f' }} />}
                  onClick={() => setEditingSubtitleField(null)}
                  title="Cancel"
                />
              </div>
            ) : (
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginTop: 2 }}>
                <Text
                  type="secondary"
                  style={{
                    fontSize: 13,
                    maxWidth: 160,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {subEnDisplay}
                </Text>
                <Button
                  type="text"
                  size="small"
                  icon={<EditOutlined style={{ fontSize: 13, color: '#1677ff' }} />}
                  onClick={() => {
                    setEditingSubtitleField(`${record.id}:subtitle_en`);
                    setEditingSubtitleVal(record.subtitle_en ?? meta?.defaultSubtitleEn ?? '');
                  }}
                  title="Edit English subtitle"
                  style={{ padding: '0 2px', height: 20 }}
                />
              </div>
            )}
          </div>
        );
      },
    },
    {
      title: (
        <Tooltip title={t('settings.pay_col_currencies_tooltip', '渠道可收款币种，蓝色为按默认货币下单时的实际收款币种；渠道不收默认货币时按实时汇率换算收款')}>
          <span>{t('settings.pay_col_currencies', '支持货币')}</span>
        </Tooltip>
      ),
      key: 'currencies',
      render: (_: unknown, record: PaymentChannelUiItem) => {
        const row = fxOverview?.channels.find((c) => c.id === record.id);
        if (!row) return <Text type="secondary">—</Text>;
        const shown = row.currencies.slice(0, 4);
        const rest = row.currencies.slice(4);
        return (
          <Space size={[4, 4]} wrap>
            {shown.map((code) => (
              <Tag key={code} color={code === row.pay_currency ? 'blue' : undefined} style={{ marginInlineEnd: 0 }}>{code}</Tag>
            ))}
            {rest.length > 0 && (
              <Tooltip title={rest.join(', ')}><Tag style={{ marginInlineEnd: 0 }}>+{rest.length}</Tag></Tooltip>
            )}
            {row.needs_conversion && (row.pay_rate
              ? (
                <Tooltip title={t('settings.pay_conversion_tooltip', '按 1 {{default_currency}} = {{rate}} {{pay_currency}} 换算收款（含加价）', {
                  default_currency: fxOverview?.default_currency,
                  rate: row.pay_rate,
                  pay_currency: row.pay_currency,
                })}>
                  <Tag color="orange" style={{ marginInlineEnd: 0 }}>{t('settings.pay_conversion_tag', '换算收款')}</Tag>
                </Tooltip>
              )
              : (
                <Tooltip title={t('settings.pay_missing_rate_tooltip', '实时汇率未开启，或没有可用汇率。用户端暂不展示该渠道')}>
                  <Tag color="error" style={{ marginInlineEnd: 0 }}>{t('settings.pay_missing_rate_tag', '缺汇率')}</Tag>
                </Tooltip>
              ))}
          </Space>
        );
      },
    },
    {
      title: t('settings.pay_col_sort', '排序'),
      key: 'sort_order',
      width: 100,
      sorter: (a: PaymentChannelUiItem, b: PaymentChannelUiItem) => (a.sort_order || 0) - (b.sort_order || 0),
      defaultSortOrder: 'descend' as const,
      render: (_: unknown, record: PaymentChannelUiItem) => (
        <InputNumber
          size="small"
          min={0}
          max={9999}
          value={record.sort_order || 0}
          onChange={(val) => onSortChange(record.id, val ?? 0)}
          style={{ width: 82 }}
        />
      ),
    },
    {
      title: t('common.status'),
      key: 'enabled',
      width: 90,
      render: (_: unknown, record: PaymentChannelUiItem) => (
        <Switch checked={!!record.enabled} onChange={(v) => onToggleChannel(record.id, v)} />
      ),
    },
    {
      title: t('common.actions'),
      key: 'action',
      width: 90,
      render: (_: unknown, record: PaymentChannelUiItem) => (
        <Button
          type="link"
          size="small"
          icon={<SettingOutlined />}
          onClick={() => openConfig(record.id)}
          style={{ padding: '0 4px' }}
        >
          {t('settings.pay_configure_btn', '配置')}
        </Button>
      ),
    },
  ];

  const handleToggleLevelInvoice = async (record: any, checked: boolean) => {
    setUpdatingLevelId(record.id);
    const targetVal = checked ? 1 : 0;
    try {
      await request.put(`/user_levels/${record.id}`, {
        invoice_enabled: targetVal,
      });
      message.success(
        checked
          ? t('settings.pay_level_invoice_enabled_toast', '已开启等级「{{name}}」的发票与收据权限', { name: record.name })
          : t('settings.pay_level_invoice_disabled_toast', '已关闭等级「{{name}}」的发票与收据权限', { name: record.name })
      );
      setUserLevels((prev) =>
        prev.map((l) => (l.id === record.id ? { ...l, invoice_enabled: targetVal } : l))
      );
    } catch (e: any) {
      console.error('Failed to toggle invoice enabled for user level:', e);
      message.error(e?.message || t('settings.pay_level_invoice_update_failed', '更新用户等级发票权限失败'));
    } finally {
      setUpdatingLevelId(null);
    }
  };

  const handleToggleAllLevels = async (enable: boolean) => {
    if (userLevels.length === 0) return;
    const targetVal = enable ? 1 : 0;
    const needUpdate = userLevels.filter((l) => (l.invoice_enabled ?? 0) !== targetVal);
    if (needUpdate.length === 0) {
      message.info(enable ? t('settings.pay_all_levels_already_on', '所有用户等级已全部处于开启状态') : t('settings.pay_all_levels_already_off', '所有用户等级已全部处于关闭状态'));
      return;
    }

    setBatchUpdating(true);
    try {
      // 乐观更新前端状态
      setUserLevels((prev) => prev.map((l) => ({ ...l, invoice_enabled: targetVal })));
      if (enable) {
        setShowLevelDetails(false);
      }
      // 并发持久化至后端数据库
      await Promise.all(
        needUpdate.map((l) =>
          request.put(`/user_levels/${l.id}`, {
            invoice_enabled: targetVal,
          })
        )
      );
      message.success(
        enable
          ? t('settings.pay_all_levels_enabled_toast', '已成功开启全部用户等级的发票与收据权限（共 {{count}} 个等级）', { count: totalLevelsCount })
          : t('settings.pay_all_levels_disabled_toast', '已成功关闭全部用户等级的发票与收据权限（共 {{count}} 个等级）', { count: totalLevelsCount })
      );
    } catch (e: any) {
      console.error('Failed to toggle all user levels invoice permission:', e);
      message.error(e?.message || t('settings.pay_all_levels_update_failed', '批量更新用户等级开票权限失败，正在重新获取最新状态'));
      await fetchUserLevels();
    } finally {
      setBatchUpdating(false);
    }
  };

  const handleBatchToggleSelectedLevels = async (enable: boolean) => {
    if (selectedLevelKeys.length === 0) {
      message.warning(t('settings.pay_select_levels_warning', '请先勾选需要批量操作的用户等级'));
      return;
    }
    const targetVal = enable ? 1 : 0;
    const selectedLevels = userLevels.filter((l) => selectedLevelKeys.includes(l.id));
    const needUpdate = selectedLevels.filter((l) => (l.invoice_enabled ?? 0) !== targetVal);

    if (needUpdate.length === 0) {
      message.info(enable ? t('settings.pay_selected_levels_already_on', '所选等级已全部处于开启状态') : t('settings.pay_selected_levels_already_off', '所选等级已全部处于关闭状态'));
      return;
    }

    setBatchUpdating(true);
    try {
      setUserLevels((prev) =>
        prev.map((l) => (selectedLevelKeys.includes(l.id) ? { ...l, invoice_enabled: targetVal } : l))
      );
      await Promise.all(
        needUpdate.map((l) =>
          request.put(`/user_levels/${l.id}`, {
            invoice_enabled: targetVal,
          })
        )
      );
      message.success(
        enable
          ? t('settings.pay_selected_levels_enabled_toast', '已批量开启所选 {{count}} 个等级的发票权限', { count: selectedLevelKeys.length })
          : t('settings.pay_selected_levels_disabled_toast', '已批量关闭所选 {{count}} 个等级的发票权限', { count: selectedLevelKeys.length })
      );
      setSelectedLevelKeys([]);
    } catch (e: any) {
      console.error('Failed to batch toggle selected levels invoice permission:', e);
      message.error(e?.message || t('settings.pay_selected_levels_update_failed', '批量更新选中等级开票权限失败'));
      await fetchUserLevels();
    } finally {
      setBatchUpdating(false);
    }
  };

  // ── 多开票主体（销方资质）管理 ──
  const handleOpenAddSeller = () => {
    setEditingSeller(null);
    formSeller.resetFields();
    formSeller.setFieldsValue({
      contact_email: '',
      company_phone: '',
      company_address: '',
      company_website: '',
      support_normal: true,
      support_special: !isChinaMode,
      is_default: sellerSubjects.length === 0,
      enabled: true,
    });
    setSellerModalOpen(true);
  };

  const handleOpenEditSeller = (seller: SellerInvoiceSubject) => {
    setEditingSeller(seller);
    formSeller.setFieldsValue({
      company_name: seller.company_name,
      tax_id: seller.tax_id,
      contact_email: seller.contact_email || '',
      company_phone: seller.company_phone || '',
      company_address: seller.company_address || '',
      company_website: seller.company_website || seller.website || '',
      support_normal: seller.support_normal !== false,
      support_special: !!seller.support_special,
      is_default: !!seller.is_default,
      enabled: seller.enabled !== false,
    });
    setSellerModalOpen(true);
  };

  const persistSellerSubjects = async (nextList: SellerInvoiceSubject[]) => {
    const currentInvoicesValues = formInvoices.getFieldsValue();
    const defaultSeller = nextList.find((s) => s.is_default) || nextList[0];
    const payload = {
      invoices: {
        ...(fullSettings?.invoices || {}),
        ...currentInvoicesValues,
        invoice_enabled: currentInvoicesValues.invoice_enabled !== false,
        invoice_sellers: nextList,
        invoice_company_name: defaultSeller?.company_name || '',
        invoice_tax_id: defaultSeller?.tax_id || '',
        invoice_contact_email: defaultSeller?.contact_email || '',
        invoice_company_address: defaultSeller?.company_address || '',
        invoice_company_phone: defaultSeller?.company_phone || '',
        invoice_company_website: defaultSeller?.company_website || defaultSeller?.website || '',
      },
    };
    const updatedSettings = await (request.post('/settings', payload) as any);
    updateStoreSettings(updatedSettings);
    setFullSettings((prev: any) => ({
      ...(prev || {}),
      invoices: payload.invoices,
    }));
    setSellerSubjects(nextList);
    return updatedSettings;
  };

  const handleSaveSellerModal = async () => {
    try {
      const vals = await formSeller.validateFields();
      if (isChinaMode && !vals.support_normal && !vals.support_special) {
        message.error(t('settings.pay_seller_invoice_type_required', '请至少选择支持一种发票类型（普通发票或专用发票）'));
        return;
      }
      setSavingSellerModal(true);
      const isDef = !!vals.is_default || sellerSubjects.length === 0;
      const normalizedVals = {
        ...vals,
        contact_email: vals.contact_email?.trim() || '',
        company_phone: vals.company_phone?.trim() || '',
        company_address: vals.company_address?.trim() || '',
        company_website: (vals.company_website || vals.website)?.trim() || '',
        support_normal: isChinaMode ? !!vals.support_normal : true,
        support_special: isChinaMode ? !!vals.support_special : true,
      };
      let nextList: SellerInvoiceSubject[];
      if (editingSeller) {
        nextList = sellerSubjects.map((s) => {
          if (s.id === editingSeller.id) {
            return {
              ...s,
              ...normalizedVals,
              id: s.id,
              is_default: isDef,
            };
          }
          return isDef ? { ...s, is_default: false } : s;
        });
      } else {
        const newSubject: SellerInvoiceSubject = {
          id: `seller_${Date.now()}`,
          ...normalizedVals,
          is_default: isDef,
        };
        nextList = isDef
          ? [...sellerSubjects.map((s) => ({ ...s, is_default: false })), newSubject]
          : [...sellerSubjects, newSubject];
      }

      await persistSellerSubjects(nextList);
      setSellerModalOpen(false);
      message.success(editingSeller ? t('settings.pay_seller_saved_toast', '开票主体已保存') : t('settings.pay_seller_added_toast', '开票主体已添加并保存'));
    } catch (err: any) {
      if (err?.errorFields) return;
      console.error(err);
      message.error(err?.message || t('settings.pay_save_failed', '保存失败'));
    } finally {
      setSavingSellerModal(false);
    }
  };

  const handleDeleteSeller = async (id: string) => {
    if (sellerSubjects.length <= 1) {
      message.warning(t('settings.pay_seller_keep_one_warn', '系统需保留至少一个开票主体'));
      return;
    }
    const deleted = sellerSubjects.find((s) => s.id === id);
    let next = sellerSubjects.filter((s) => s.id !== id);
    if (deleted?.is_default && next.length > 0) {
      next[0].is_default = true;
    }
    try {
      await persistSellerSubjects(next);
      message.success(t('settings.pay_seller_removed_toast', '已移除开票主体'));
    } catch (e: any) {
      console.error(e);
      message.error(e?.message || t('settings.pay_delete_failed', '删除失败'));
    }
  };

  const handleSetDefaultSeller = async (id: string) => {
    const next = sellerSubjects.map((s) => ({ ...s, is_default: s.id === id }));
    try {
      await persistSellerSubjects(next);
    } catch (e: any) {
      console.error(e);
      message.error(e?.message || t('settings.pay_switch_failed', '切换失败'));
    }
  };

  const handleSaveInvoices = async (values: any) => {
    setSavingInvoices(true);
    try {
      const defaultSeller = sellerSubjects.find((s) => s.is_default) || sellerSubjects[0];
      const payload = {
        invoices: {
          ...values,
          invoice_enabled: values.invoice_enabled !== false,
          invoice_show_invoices: values.invoice_show_invoices !== false,
          invoice_show_receipts: values.invoice_show_receipts !== false,
          invoice_sellers: sellerSubjects,
          // 兼容旧字段
          invoice_company_name: defaultSeller?.company_name || values.invoice_company_name || '',
          invoice_tax_id: defaultSeller?.tax_id || values.invoice_tax_id || '',
          invoice_contact_email: defaultSeller?.contact_email || values.invoice_contact_email || '',
          invoice_company_address: defaultSeller?.company_address || values.invoice_company_address || '',
        },
      };
      const updatedSettings = await (request.post('/settings', payload) as any);
      updateStoreSettings(updatedSettings);
      setFullSettings((prev: any) => ({
        ...(prev || {}),
        invoices: payload.invoices,
      }));
      message.success(t('settings.pay_invoices_save_success', 'Invoices 发票与收据全局配置保存成功'));
    } catch (e: any) {
      console.error('Failed to save invoices settings:', e);
      message.error(e?.message || t('settings.pay_invoices_save_failed', '保存发票设置失败'));
    } finally {
      setSavingInvoices(false);
    }
  };

  const userLevelColumns = [
    {
      title: 'ID',
      dataIndex: 'id',
      key: 'id',
      width: 70,
    },
    {
      title: t('settings.pay_level_name_col', '用户等级名称'),
      dataIndex: 'name',
      key: 'name',
      render: (name: string, record: any) => (
        <Space>
          <span style={{ fontWeight: 600 }}>{name}</span>
          {record.is_default === 1 && <Tag color="green">{t('settings.pay_default_level', '默认等级')}</Tag>}
        </Space>
      ),
    },
    {
      title: t('settings.pay_group_key_col', '分组标识 (group_key)'),
      dataIndex: 'group_key',
      key: 'group_key',
      render: (val: string) => <Tag color="blue">{val}</Tag>,
    },
    {
      title: t('settings.pay_level_discount_col', '专属折扣'),
      dataIndex: 'discount',
      key: 'discount',
      render: (val: number, record: any) => {
        const mask = decodeUserLevelDiscountMask(record.discount_type);
        if (mask === DISC_SITE_FLOOR) {
          return (
            <span
              style={{ color: '#1677ff', fontWeight: 500 }}
              title={t('user_levels.disc_tip_site_floor', '单选互斥模式：已开启「API 折扣限价」的模型直接按对应限价计费（含聊天缓存读取独立限价、时段/限时与 Seedance 2 分辨率限价）；未开启限价的模型按模型刊例价或全站折扣正常计费。')}
            >
              {t('user_levels.site_floor_rate_tag', '按站点折扣限价')}
            </span>
          );
        }
        const hasLevelDisc = (mask & 1) !== 0;
        const num = Number(val ?? 1);
        return hasLevelDisc ? (
          <span style={{ fontFamily: 'monospace' }}>{formatRate(num)}x</span>
        ) : (
          <span style={{ fontFamily: 'monospace', color: '#94a3b8' }} title={t('settings.pay_level_discount_disabled_hint', '未勾选用户等级折扣，此等级倍率未启用')}>
            <span style={{ textDecoration: 'line-through' }}>{formatRate(num)}x</span>
            <span style={{ fontSize: 11, marginLeft: 4 }}>({t('settings.not_enabled', '未启用')})</span>
          </span>
        );
      },
    },
    {
      title: t('settings.pay_level_invoice_status_col', '发票开具权限状态'),
      dataIndex: 'invoice_enabled',
      key: 'invoice_enabled',
      width: 160,
      render: (enabled: number) => {
        const isOk = enabled === 1;
        return (
          <span
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 6,
              padding: '2px 10px',
              borderRadius: 9999,
              fontSize: 12,
              fontWeight: 500,
              backgroundColor: isOk ? 'rgba(16, 185, 129, 0.1)' : 'rgba(148, 163, 184, 0.12)',
              color: isOk ? '#059669' : '#64748b',
              border: `1px solid ${isOk ? 'rgba(16, 185, 129, 0.28)' : 'rgba(148, 163, 184, 0.25)'}`,
            }}
          >
            <span
              style={{
                width: 6,
                height: 6,
                borderRadius: '50%',
                backgroundColor: isOk ? '#10b981' : '#94a3b8',
              }}
            />
            {isOk ? t('settings.pay_invoice_opened', '已开通使用') : t('settings.pay_invoice_closed', '已关闭隐藏')}
          </span>
        );
      },
    },
    {
      title: t('settings.pay_level_invoice_toggle_col', '快捷开启/关闭发票功能'),
      key: 'action',
      width: 180,
      render: (_: any, record: any) => (
        <Switch
          checked={record.invoice_enabled === 1}
          disabled={!isInvoiceServiceEnabled}
          loading={updatingLevelId === record.id || batchUpdating}
          checkedChildren={t('settings.enabled', '已开启')}
          unCheckedChildren={t('settings.disabled', '已关闭')}
          onChange={(checked) => handleToggleLevelInvoice(record, checked)}
        />
      ),
    },
  ];

  const tabItems = [
    {
      key: 'currency',
      label: t('menu.currency_settings', '货币设置'),
      children: (
        <CurrencySettingsTab
          currency={fullSettings?.currency}
          supportedLanguages={fullSettings?.site?.supported_languages || []}
          overview={fxOverview}
          onOverviewChange={setFxOverview}
          onSaved={onCurrencySaved}
        />
      ),
    },
    {
      key: 'channels',
      label: t('settings.pay_tab_channels', '支付渠道'),
      children: (
        <div>
          <Alert
            type="info"
            showIcon
            style={{ marginBottom: 16, borderRadius: 8 }}
            message={t('settings.pay_channels_alert_title', '支付渠道列表')}
            description={t('settings.pay_channels_alert_desc', '排序数字越大越靠前。中文与英文副标题默认直接展示，点击后方编辑按钮可进行修改，留空则使用系统默认。点击「配置」可修改网关参数、Logo及子渠道。')}
          />
          <div style={{ display: 'flex', justifyContent: 'flex-end', marginBottom: 16 }}>
            <Button onClick={() => setFaceOrderOpen(true)} disabled={faceTiles.length === 0}>配置展示顺序</Button>
          </div>
          <Modal
            title="充值弹窗支付方式"
            open={faceOrderOpen}
            footer={null}
            width={560}
            onCancel={() => setFaceOrderOpen(false)}
            styles={{ body: { maxHeight: '70vh', overflowY: 'auto' } }}
          >
            <Text type="secondary" style={{ display: 'block', marginBottom: 12, fontSize: 13 }}>
              下面就是用户充值时看到的支付方式，一行两个。按住卡片拖动即可排序。这个顺序只影响充值弹窗，不会改下面支付渠道列表的排序数字。
            </Text>
            <DndContext sensors={faceSensors} collisionDetection={closestCenter} onDragEnd={(event) => { void onFaceDragEnd(event); }}>
              <SortableContext items={faceTiles.map((item) => item.key)} strategy={rectSortingStrategy}>
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                  {faceTiles.map((item) => (
                    <SortablePayFace
                      key={item.key}
                      id={item.key}
                      name={item.name}
                      badge={item.badge}
                      badgeColor={item.badgeColor}
                      icon={item.icon}
                      isLight={isLight}
                    />
                  ))}
                </div>
              </SortableContext>
            </DndContext>
          </Modal>
          <Table
            rowKey="id"
            loading={loadingChannels}
            dataSource={sortedChannels}
            columns={channelColumns}
            pagination={false}
            size="middle"
          />
        </div>
      ),
    },
    {
      key: 'failover',
      label: (() => {
        const unackCount = sortedChannels.filter((c) => {
          if (c.enabled || !(c.fault_offline || channelFaults[c.id]?.fault_offline)) return false;
          const fState = channelFaults[c.id];
          if (fState?.alert_dismissed) return false;
          const stamp = String(fState?.fault_offline_at || fState?.logs?.[0]?.created_at || 'dismissed');
          if (dismissedFaultAlerts[c.id] && dismissedFaultAlerts[c.id] === stamp) return false;
          return true;
        }).length;
        return (
          <Space size={6}>
            <span>{t('settings.pay_tab_failover', '支付容灾')}</span>
            {unackCount > 0 && <Badge count={unackCount} size="small" />}
          </Space>
        );
      })(),
      children: (() => {
        const faultOfflinedList = sortedChannels.filter((c) => {
          if (c.enabled || !(c.fault_offline || channelFaults[c.id]?.fault_offline)) return false;
          const fState = channelFaults[c.id];
          if (fState?.alert_dismissed) return false;
          const stamp = String(fState?.fault_offline_at || fState?.logs?.[0]?.created_at || 'dismissed');
          if (dismissedFaultAlerts[c.id] && dismissedFaultAlerts[c.id] === stamp) return false;
          return true;
        });

        const editingPolicy = failoverPolicies.find((p) => p.id === editingPolicyId) || null;
        const policyAutoOfflineSet = new Set(editingPolicy?.auto_offline_channels || []);
        const policyBackupSet = new Set(editingPolicy?.backup_channels || []);

        const autoOfflineChannels = sortedChannels.filter((c) => policyAutoOfflineSet.has(c.id));
        const availableForAutoOffline = sortedChannels.filter((c) => !policyAutoOfflineSet.has(c.id));

        const backupChannels = sortedChannels.filter((c) => policyBackupSet.has(c.id));
        const availableForBackup = sortedChannels.filter((c) => !policyBackupSet.has(c.id));

        // 汇总所有渠道故障日志并按时间倒序保留最新 100 条
        const allFaultLogs: PaymentChannelFaultLog[] = Object.entries(channelFaults)
          .flatMap(([cid, fState]) =>
            (fState?.logs || []).map((log) => ({
              ...log,
              channel_id: log.channel_id || cid,
            })),
          )
          .sort((a, b) => {
            const ta = typeof a.created_at === 'number' ? a.created_at * 1000 : Date.parse(String(a.created_at)) || 0;
            const tb = typeof b.created_at === 'number' ? b.created_at * 1000 : Date.parse(String(b.created_at)) || 0;
            return tb - ta;
          })
          .slice(0, 100);

        const filteredFaultLogs =
          faultFilterChannelId === 'all'
            ? allFaultLogs
            : allFaultLogs.filter((l) => l.channel_id === faultFilterChannelId);

        const faultBannerNode = faultOfflinedList.length > 0 && (
          <Alert
            type="error"
            showIcon
            icon={<AlertOutlined />}
            style={{ borderRadius: 8 }}
            message={
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                <span style={{ fontWeight: 600 }}>
                  {t('settings.pay_fault_detected_banner', '检测到 {{count}} 个支付渠道因连续网关异常已自动熔断下线', { count: faultOfflinedList.length })}
                </span>
                {faultOfflinedList.length > 1 && (
                  <Button
                    size="small"
                    onClick={() => faultOfflinedList.forEach((ch) => handleDismissFaultAlert(ch.id))}
                  >
                    {t('settings.pay_ack_all', '全部知道了')}
                  </Button>
                )}
              </div>
            }
            description={
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8, marginTop: 6 }}>
                {faultOfflinedList.map((item) => {
                  const fState = channelFaults[item.id];
                  const latestLog = fState?.logs?.[0];
                  const triggerLog =
                    fState?.logs?.find((l) => l.action === 'auto_offline' || l.action === 'auto_offlined') ||
                    latestLog;
                  const isFatalRule = triggerLog
                    ? triggerLog.fault_level === 'fatal'
                    : (fState?.consecutive_fatal_failures || 0) >= 2;
                  const ruleText =
                    fState?.fault_rule ||
                    (isFatalRule
                      ? t('settings.pay_fault_rule_fatal', '10 分钟内累计 2 次致命封控/鉴权异常 ({{progress}})', { progress: triggerLog?.progress || '2/2' })
                      : t('settings.pay_fault_rule_timeout', '10 分钟内累计 5 次网关通信/超时异常 ({{progress}})', { progress: triggerLog?.progress || '5/5' }));
                  const rawBackups =
                    fState?.activated_backups?.length
                      ? fState.activated_backups
                      : latestLog?.activated_backups || [];
                  const activatedNames = rawBackups
                    .map((bid) => {
                      const found = channels.find((x) => x.id === bid);
                      return found ? resolveChannelName(found, 'zh') : getChannelMeta(bid)?.defaultName || bid;
                    })
                    .join('、');
                  const rawTime = fState?.fault_offline_at || latestLog?.created_at;
                  const timeStr =
                    typeof rawTime === 'number'
                      ? new Date(rawTime * 1000).toLocaleString('zh-CN', { hour12: false })
                      : rawTime || '';
                  return (
                    <div
                      key={item.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        flexWrap: 'wrap',
                        gap: 8,
                        padding: '8px 12px',
                        borderRadius: 6,
                        background: isLight ? 'rgba(255, 77, 79, 0.06)' : 'rgba(255, 77, 79, 0.12)',
                        border: '1px solid rgba(255, 77, 79, 0.25)',
                      }}
                    >
                      <div style={{ fontSize: 13, display: 'flex', flexDirection: 'column', gap: 4 }}>
                        <div style={{ display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: 6 }}>
                          <span style={{ fontWeight: 600 }}>{resolveChannelName(item, 'zh')}</span>
                          {timeStr && (
                            <span style={{ color: 'var(--ant-color-text-secondary)', fontSize: 12 }}>
                              ({timeStr})
                            </span>
                          )}
                          <Tag color="volcano" style={{ margin: 0 }}>
                            {t('settings.pay_fault_hit_rule', '命中规则：{{rule}}', { rule: ruleText })}
                          </Tag>
                          {activatedNames && (
                            <Tag color="success" style={{ margin: 0 }}>
                              {t('settings.pay_fault_backup_activated', '已自动启用备用渠道：{{names}}', { names: activatedNames })}
                            </Tag>
                          )}
                        </div>
                        <div style={{ color: 'var(--ant-color-text)', lineHeight: 1.4 }}>
                          {t('settings.pay_fault_reason', '原因：{{reason}}', { reason: fState?.fault_reason || latestLog?.error_message || t('settings.pay_fault_default_reason', '连续触发上游网关故障') })}
                        </div>
                      </div>
                      <Space size={8}>
                        <Button
                          size="small"
                          type="primary"
                          onClick={() => onToggleChannel(item.id, true)}
                        >
                          {t('settings.pay_restore_online', '恢复上线')}
                        </Button>
                        <Button
                          size="small"
                          onClick={() => handleDismissFaultAlert(item.id)}
                        >
                          {t('header.i_know', '我知道了')}
                        </Button>
                      </Space>
                    </div>
                  );
                })}
              </div>
            }
          />
        );

        const policyColumns: ColumnsType<PaymentFailoverPolicy> = [
          {
            title: t('settings.pay_policy_name_col', '策略名称'),
            dataIndex: 'name',
            key: 'name',
            width: 260,
            render: (_, record) => {
              if (renamingPolicyId === record.id) {
                return (
                  <Space.Compact style={{ width: '100%', maxWidth: 230 }}>
                    <Input
                      size="small"
                      value={renamingPolicyVal}
                      autoFocus
                      maxLength={32}
                      onChange={(e) => setRenamingPolicyVal(e.target.value)}
                      onPressEnter={async () => {
                        await handleRenamePolicy(record.id, renamingPolicyVal);
                        setRenamingPolicyId(null);
                      }}
                    />
                    <Button
                      size="small"
                      type="primary"
                      icon={<CheckOutlined />}
                      onClick={async () => {
                        await handleRenamePolicy(record.id, renamingPolicyVal);
                        setRenamingPolicyId(null);
                      }}
                    />
                    <Button
                      size="small"
                      icon={<CloseOutlined />}
                      onClick={() => setRenamingPolicyId(null)}
                    />
                  </Space.Compact>
                );
              }
              return (
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <a
                    style={{ fontWeight: 600, fontSize: 13.5, color: 'var(--ant-color-text)' }}
                    onClick={() => setEditingPolicyId(record.id)}
                  >
                    {record.name}
                  </a>
                  <Tooltip title={t('settings.pay_rename_policy', '重命名策略')}>
                    <Button
                      type="text"
                      size="small"
                      icon={<EditOutlined style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }} />}
                      style={{ width: 22, height: 22, padding: 0 }}
                      onClick={() => {
                        setRenamingPolicyId(record.id);
                        setRenamingPolicyVal(record.name);
                      }}
                    />
                  </Tooltip>
                </div>
              );
            },
          },
          {
            title: t('settings.pay_auto_offline_col', '异常下线'),
            key: 'auto_offline_channels',
            render: (_, record) => {
              const list = record.auto_offline_channels || [];
              if (list.length === 0) {
                return <Text type="secondary" style={{ fontSize: 12 }}>{t('settings.pay_no_monitor_channels', '未配置监控渠道')}</Text>;
              }
              return (
                <Space size={[6, 6]} wrap>
                  {list.map((cid) => {
                    const ch = channels.find((c) => c.id === cid);
                    const chName = ch ? resolveChannelName(ch, 'zh') : getChannelMeta(cid)?.defaultName || cid;
                    return (
                      <Tag
                        key={cid}
                        style={{
                          margin: 0,
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 5,
                          padding: '2px 8px',
                        }}
                      >
                        {channelIcon(cid, ch?.logo_url, 14)}
                        <span>{chName}</span>
                      </Tag>
                    );
                  })}
                </Space>
              );
            },
          },
          {
            title: t('settings.pay_backup_channels_col', '备用渠道'),
            key: 'backup_channels',
            render: (_, record) => {
              const list = record.backup_channels || [];
              if (list.length === 0) {
                return <Text type="secondary" style={{ fontSize: 12 }}>{t('settings.pay_no_backup_channels', '未配置备用渠道')}</Text>;
              }
              return (
                <Space size={[6, 6]} wrap>
                  {list.map((cid) => {
                    const ch = channels.find((c) => c.id === cid);
                    const chName = ch ? resolveChannelName(ch, 'zh') : getChannelMeta(cid)?.defaultName || cid;
                    return (
                      <Tag
                        key={cid}
                        color="green"
                        style={{
                          margin: 0,
                          display: 'inline-flex',
                          alignItems: 'center',
                          gap: 5,
                          padding: '2px 8px',
                        }}
                      >
                        {channelIcon(cid, ch?.logo_url, 14)}
                        <span>{chName}</span>
                      </Tag>
                    );
                  })}
                </Space>
              );
            },
          },
          {
            title: t('settings.pay_policy_status_col', '状态（仅能启用 1 个）'),
            key: 'enabled',
            width: 170,
            render: (_, record) => (
              <Space size={8}>
                <Switch
                  checked={!!record.enabled}
                  onChange={(checked) => handleTogglePolicy(record.id, checked)}
                />
                {record.enabled ? (
                  <Tag color="success" style={{ margin: 0 }}>{t('settings.enabled_short', '已启用')}</Tag>
                ) : (
                  <Tag color="default" style={{ margin: 0 }}>{t('settings.not_enabled', '未启用')}</Tag>
                )}
              </Space>
            ),
          },
          {
            title: t('common.actions', '操作'),
            key: 'action',
            width: 160,
            render: (_, record) => (
              <Space size={4}>
                <Button
                  type="link"
                  size="small"
                  icon={<SettingOutlined />}
                  onClick={() => setEditingPolicyId(record.id)}
                  style={{ padding: '0 4px' }}
                >
                  {t('settings.pay_configure', '配置')}
                </Button>
                <Popconfirm
                  title={t('settings.pay_delete_policy_confirm', '确定删除容灾策略「{{name}}」？', { name: record.name })}
                  description={
                    record.enabled
                      ? t('settings.pay_delete_enabled_policy_desc', '该策略当前处于启用状态，删除后系统将清空当前生效的异常下线与备用渠道规则。')
                      : t('settings.pay_delete_policy_desc', '删除后该策略配置无法恢复。')
                  }
                  okText={t('settings.pay_confirm_delete', '确定删除')}
                  cancelText={t('common.cancel', '取消')}
                  okButtonProps={{ danger: true }}
                  onConfirm={() => handleDeletePolicy(record.id)}
                >
                  <Button
                    type="link"
                    size="small"
                    danger
                    icon={<DeleteOutlined />}
                    style={{ padding: '0 4px' }}
                  >
                    {t('common.delete', '删除')}
                  </Button>
                </Popconfirm>
              </Space>
            ),
          },
        ];

        const faultColumns: ColumnsType<PaymentChannelFaultLog> = [
          {
            title: t('settings.pay_fault_time_col', '发生时间'),
            dataIndex: 'created_at',
            key: 'created_at',
            width: 160,
            render: (val: string | number) => {
              const timeStr =
                typeof val === 'number'
                  ? new Date(val * 1000).toLocaleString('zh-CN', { hour12: false })
                  : val || '-';
              return (
                <Text type="secondary" style={{ fontSize: 12, fontFamily: 'monospace' }}>
                  {timeStr}
                </Text>
              );
            },
          },
          {
            title: t('settings.pay_tab_channels', '支付渠道'),
            key: 'channel_info',
            width: 190,
            render: (_, log) => {
              const ch = channels.find((c) => c.id === log.channel_id);
              const chName = ch
                ? resolveChannelName(ch, 'zh')
                : log.channel_name || getChannelMeta(log.channel_id)?.defaultName || log.channel_id || '-';
              return (
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <div style={{ flexShrink: 0 }}>
                    {channelIcon(log.channel_id, ch?.logo_url, 22)}
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
                    <Text strong style={{ fontSize: 13, lineHeight: 1.25 }} ellipsis={{ tooltip: chName }}>
                      {chName}
                    </Text>
                    <div>
                      <Text code style={{ fontSize: 11 }}>{log.payment_method || log.channel_id || '-'}</Text>
                    </div>
                  </div>
                </div>
              );
            },
          },
          {
            title: t('settings.pay_fault_level_action_col', '故障级别与动作'),
            key: 'status',
            width: 230,
            render: (_, log) => {
              const isFatal = log.fault_level === 'fatal';
              const isAutoOfflined = log.action === 'auto_offline' || log.action === 'auto_offlined';
              const isRetainedNoBackup = log.action === 'retained_no_backup';
              const progressText = log.progress || (isFatal ? '1/2' : '1/5');
              const chLogs = channelFaults[log.channel_id]?.logs || [];
              const idxInCh = chLogs.findIndex((x) => x.id === log.id);
              const prevInCh = idxInCh >= 0 ? chLogs[idxInCh + 1] : undefined;
              const isDedupRecorded =
                log.action === 'dedup_recorded' ||
                (log.action === 'recorded' &&
                  !!prevInCh &&
                  prevInCh.progress === log.progress &&
                  !!log.user_id &&
                  prevInCh.user_id === log.user_id);
              const backupNames = (log.activated_backups || [])
                .map((bid) => {
                  const found = channels.find((x) => x.id === bid);
                  return found ? resolveChannelName(found, 'zh') : getChannelMeta(bid)?.defaultName || bid;
                })
                .join('、');

              return (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <Space size={4} wrap>
                    <Tag color={isFatal ? 'error' : 'warning'} style={{ margin: 0 }}>
                      {isFatal ? t('settings.pay_fault_level_fatal', '致命封控/鉴权') : t('settings.pay_fault_level_timeout', '网关通信/超时')}
                    </Tag>
                    {isAutoOfflined ? (
                      <Tag color="volcano" style={{ margin: 0 }}>
                        {t('settings.pay_fault_action_offlined', '触发自动下线 ({{progress}})', { progress: progressText })}
                      </Tag>
                    ) : isRetainedNoBackup ? (
                      <Tag color="gold" style={{ margin: 0 }}>
                        {t('settings.pay_fault_action_retained', '无备用保底 ({{progress}})', { progress: progressText })}
                      </Tag>
                    ) : isDedupRecorded ? (
                      <Tooltip title={t('settings.pay_fault_action_dedup_tip', '同一用户 10 秒内重复点击下单报错，仅记录日志、不重复累加熔断计数')}>
                        <Tag color="default" style={{ margin: 0 }}>
                          {t('settings.pay_fault_action_dedup', '同用户10s防抖 ({{progress}})', { progress: progressText })}
                        </Tag>
                      </Tooltip>
                    ) : (
                      <Tag color="default" style={{ margin: 0 }}>
                        {t('settings.pay_fault_action_recorded', '异常计数 ({{progress}})', { progress: progressText })}
                      </Tag>
                    )}
                  </Space>
                  {backupNames && (
                    <div style={{ fontSize: 11.5, color: '#10b981', fontWeight: 500, lineHeight: 1.35 }}>
                      {t('settings.pay_fault_backup_enabled_line', '✓ 启用备用：{{names}}', { names: backupNames })}
                    </div>
                  )}
                </div>
              );
            },
          },
          {
            title: t('settings.pay_fault_amount_col', '订单金额'),
            dataIndex: 'amount_display',
            key: 'amount_display',
            width: 115,
            render: (val: string) => <Text strong style={{ fontSize: 13 }}>{val || '-'}</Text>,
          },
          {
            title: t('settings.pay_fault_order_user_col', '订单号 / 用户 UID'),
            key: 'order_user',
            width: 210,
            render: (_, log) => (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 2, fontSize: 12 }}>
                <div>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>{t('settings.pay_order_no_prefix', '单号：')}</Text>
                  <Text code style={{ fontSize: 11 }}>{log.out_trade_no || '-'}</Text>
                </div>
                <div>
                  <Text type="secondary" style={{ fontSize: 11.5 }}>UID：</Text>
                  <Text code style={{ fontSize: 11 }}>{log.user_id || '-'}</Text>
                </div>
              </div>
            ),
          },
          {
            title: t('settings.pay_fault_upstream_error_col', '上游报错详情'),
            dataIndex: 'error_message',
            key: 'error_message',
            render: (val: string) => (
              <div
                style={{
                  fontFamily: 'monospace',
                  fontSize: 11.5,
                  wordBreak: 'break-all',
                  lineHeight: 1.45,
                  color: 'var(--ant-color-text)',
                }}
              >
                {val || '-'}
              </div>
            ),
          },
        ];

        // 视图 1：支付容灾策略列表
        if (!editingPolicy) {
          return (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
              {faultBannerNode}

              <Alert
                type="info"
                showIcon
                style={{ borderRadius: 8 }}
                message={
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                    <span>{t('settings.pay_failover_list_title', '支付容灾策略列表')}</span>
                    <Button
                      type="primary"
                      size="small"
                      icon={<PlusOutlined />}
                      onClick={() => {
                        setNewPolicyName(t('settings.pay_policy_default_numbered', '容灾策略 {{num}}', { num: failoverPolicies.length + 1 }));
                        setCreatePolicyModalOpen(true);
                      }}
                    >
                      {t('settings.pay_create_policy_btn', '新建容灾策略')}
                    </Button>
                  </div>
                }
                description={t('settings.pay_failover_list_desc', '可创建多套支付容灾策略，点击「配置」进入该策略的异常下线、备用渠道及故障日志界面。全局仅允许启用 1 个容灾策略，开启新策略将自动停用其它策略。')}
              />

              <Table<PaymentFailoverPolicy>
                rowKey="id"
                loading={loadingChannels}
                dataSource={failoverPolicies}
                columns={policyColumns}
                pagination={false}
                size="middle"
                locale={{
                  emptyText: (
                    <div style={{ padding: '28px 16px', textAlign: 'center' }}>
                      <div style={{ fontSize: 13.5, fontWeight: 500, color: 'var(--ant-color-text)' }}>
                        {t('settings.pay_no_policies_title', '暂未创建支付容灾策略')}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginTop: 4, marginBottom: 12 }}>
                        {t('settings.pay_no_policies_desc', '点击右上角「新建容灾策略」创建第一套容灾切换规则')}
                      </div>
                      <Button
                        type="primary"
                        size="small"
                        icon={<PlusOutlined />}
                        onClick={() => {
                          setNewPolicyName(t('settings.pay_default_policy_name', '默认容灾策略'));
                          setCreatePolicyModalOpen(true);
                        }}
                      >
                        {t('settings.pay_create_policy_btn', '新建容灾策略')}
                      </Button>
                    </div>
                  ),
                }}
              />

              <Modal
                title={t('settings.pay_create_policy_modal_title', '新建支付容灾策略')}
                open={createPolicyModalOpen}
                onCancel={() => {
                  setCreatePolicyModalOpen(false);
                  setNewPolicyName('');
                }}
                onOk={handleCreatePolicy}
                okText={t('settings.pay_confirm_create', '确定创建')}
                cancelText={t('common.cancel', '取消')}
                destroyOnHidden
              >
                <div style={{ padding: '8px 0' }}>
                  <div style={{ marginBottom: 8, fontSize: 13 }}>{t('settings.pay_policy_name_col', '策略名称')}</div>
                  <Input
                    placeholder={t('settings.pay_policy_name_placeholder', '例如：日常主力容灾策略 / 节假日备用策略')}
                    value={newPolicyName}
                    maxLength={32}
                    autoFocus
                    onChange={(e) => setNewPolicyName(e.target.value)}
                    onPressEnter={handleCreatePolicy}
                  />
                </div>
              </Modal>
            </div>
          );
        }

        // 视图 2：单个容灾策略详情配置页（包含异常下线、备用渠道与故障日志）
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            {/* 顶部策略导航与状态栏 */}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 12,
                padding: '10px 14px',
                borderRadius: 8,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
              }}
            >
              <Space size={10} wrap>
                <Button
                  size="small"
                  icon={<ArrowLeftOutlined />}
                  onClick={() => {
                    setEditingPolicyId(null);
                    setRenamingPolicyId(null);
                  }}
                >
                  {t('settings.pay_back_to_policies', '返回策略列表')}
                </Button>
                <Divider type="vertical" style={{ margin: 0 }} />
                {renamingPolicyId === editingPolicy.id ? (
                  <Space.Compact>
                    <Input
                      size="small"
                      value={renamingPolicyVal}
                      autoFocus
                      maxLength={32}
                      style={{ width: 200 }}
                      onChange={(e) => setRenamingPolicyVal(e.target.value)}
                      onPressEnter={async () => {
                        await handleRenamePolicy(editingPolicy.id, renamingPolicyVal);
                        setRenamingPolicyId(null);
                      }}
                    />
                    <Button
                      size="small"
                      type="primary"
                      icon={<CheckOutlined />}
                      onClick={async () => {
                        await handleRenamePolicy(editingPolicy.id, renamingPolicyVal);
                        setRenamingPolicyId(null);
                      }}
                    />
                    <Button
                      size="small"
                      icon={<CloseOutlined />}
                      onClick={() => setRenamingPolicyId(null)}
                    />
                  </Space.Compact>
                ) : (
                  <Space size={6}>
                    <span style={{ fontWeight: 600, fontSize: 15 }}>{editingPolicy.name}</span>
                    <Tooltip title={t('settings.pay_rename_policy', '重命名策略')}>
                      <Button
                        type="text"
                        size="small"
                        icon={<EditOutlined style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }} />}
                        style={{ width: 22, height: 22, padding: 0 }}
                        onClick={() => {
                          setRenamingPolicyId(editingPolicy.id);
                          setRenamingPolicyVal(editingPolicy.name);
                        }}
                      />
                    </Tooltip>
                  </Space>
                )}
                {editingPolicy.enabled ? (
                  <Tag color="success" style={{ margin: 0 }}>{t('settings.enabled_short', '已启用')}</Tag>
                ) : (
                  <Tag color="default" style={{ margin: 0 }}>{t('settings.not_enabled', '未启用')}</Tag>
                )}
              </Space>

              <Space size={8}>
                <span style={{ fontSize: 13, color: 'var(--ant-color-text-secondary)' }}>{t('settings.pay_enable_this_policy', '启用该策略')}</span>
                <Switch
                  checked={!!editingPolicy.enabled}
                  onChange={(checked) => handleTogglePolicy(editingPolicy.id, checked)}
                />
              </Space>
            </div>

            {faultBannerNode}

            <Alert
              type="info"
              showIcon
              style={{ borderRadius: 8 }}
              message={t('settings.pay_failover_rule_title', '支付容灾策略与自动切换规则')}
              description={t('settings.pay_failover_rule_desc', '当「异常下线」中的支付渠道在 10 分钟内累计触发 2 次「致命封控/鉴权异常」或 5 次「网关通信/超时异常」有效故障时，系统将自动下线该故障渠道并启用「备用渠道」中所有健康的备用渠道无缝接管收款（同一用户 10 秒内重复连点仅记录日志、不重复累加计数；若无可用健康备用渠道则触发最后幸存者保护保底留存）。')}
            />

            {/* 容灾策略：异常下线 & 备用渠道 */}
            <Row gutter={[16, 16]}>
              <Col xs={24} lg={12}>
                <div
                  style={{
                    height: '100%',
                    padding: '16px',
                    borderRadius: 10,
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 12,
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <AlertOutlined style={{ color: '#faad14', fontSize: 16 }} />
                      <span style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_auto_offline_col', '异常下线')}</span>
                      <Tag color="warning" style={{ margin: 0 }}>
                        {t('settings.pay_channel_count', '{{count}} 个渠道', { count: autoOfflineChannels.length })}
                      </Tag>
                    </div>
                    <Select
                      size="small"
                      style={{ width: 175 }}
                      placeholder={t('settings.pay_add_monitor_channel', '+ 添加监控渠道')}
                      value={null as any}
                      disabled={availableForAutoOffline.length === 0}
                      onChange={(cid: string) => {
                        if (cid) handlePolicyChannelChange(editingPolicy.id, 'auto_offline', cid, true);
                      }}
                      options={availableForAutoOffline.map((c) => ({
                        value: c.id,
                        label: `${resolveChannelName(c, 'zh')}${c.enabled ? ` (${t('settings.enabled', '已开启')})` : ` (${t('settings.not_enabled_open', '未开启')})`}`,
                      }))}
                    />
                  </div>
                  <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }}>
                    {t('settings.pay_auto_offline_hint', '列表内渠道发生连续真实网关故障达阈值且存在可用备用渠道时，自动熔断下线并触发备用渠道接管')}
                  </div>
                  {autoOfflineChannels.length === 0 ? (
                    <div
                      style={{
                        padding: '24px 12px',
                        textAlign: 'center',
                        borderRadius: 8,
                        border: '1px dashed var(--ant-color-border-secondary)',
                        color: 'var(--ant-color-text-secondary)',
                        fontSize: 12.5,
                      }}
                    >
                      {t('settings.pay_auto_offline_empty', '暂未添加异常下线监控渠道，请点击右上角「+ 添加监控渠道」')}
                    </div>
                  ) : (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                      {autoOfflineChannels.map((item) => {
                        const isFaultOffline =
                          !item.enabled && !!(item.fault_offline || channelFaults[item.id]?.fault_offline);
                        return (
                          <div
                            key={item.id}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              padding: '8px 12px',
                              borderRadius: 8,
                              background: 'var(--ant-color-bg-container)',
                              border: isFaultOffline
                                ? '1px solid rgba(255, 77, 79, 0.45)'
                                : '1px solid var(--ant-color-border-secondary)',
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                              {channelIcon(item.id, item.logo_url, 22)}
                              <span style={{ fontWeight: 500, fontSize: 13.5 }}>
                                {resolveChannelName(item, 'zh')}
                              </span>
                              {isFaultOffline ? (
                                <Tag color="error" style={{ margin: 0 }}>{t('settings.pay_status_fault_offline', '故障自动下线中')}</Tag>
                              ) : item.enabled ? (
                                <Tag color="success" style={{ margin: 0 }}>{t('settings.pay_status_monitoring', '在线监控中')}</Tag>
                              ) : (
                                <Tag color="default" style={{ margin: 0 }}>{t('settings.pay_status_not_open', '当前未开启')}</Tag>
                              )}
                            </div>
                            <Space size={4}>
                              {isFaultOffline && (
                                <Button
                                  size="small"
                                  type="link"
                                  onClick={() => onToggleChannel(item.id, true)}
                                  style={{ padding: '0 4px' }}
                                >
                                  {t('settings.pay_restore_online', '恢复上线')}
                                </Button>
                              )}
                              <Button
                                size="small"
                                type="text"
                                danger
                                icon={<DeleteOutlined />}
                                onClick={() => handlePolicyChannelChange(editingPolicy.id, 'auto_offline', item.id, false)}
                              >
                                {t('settings.remove', '移除')}
                              </Button>
                            </Space>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </Col>

              <Col xs={24} lg={12}>
                <div
                  style={{
                    height: '100%',
                    padding: '16px',
                    borderRadius: 10,
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 12,
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <SafetyCertificateOutlined style={{ color: '#10b981', fontSize: 16 }} />
                      <span style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_backup_channels_col', '备用渠道')}</span>
                      <Tag color="success" style={{ margin: 0 }}>
                        {t('settings.pay_channel_count', '{{count}} 个渠道', { count: backupChannels.length })}
                      </Tag>
                    </div>
                    <Select
                      size="small"
                      style={{ width: 175 }}
                      placeholder={t('settings.pay_add_backup_channel', '+ 添加备用渠道')}
                      value={null as any}
                      disabled={availableForBackup.length === 0}
                      onChange={(cid: string) => {
                        if (cid) handlePolicyChannelChange(editingPolicy.id, 'backup', cid, true);
                      }}
                      options={availableForBackup.map((c) => {
                        const ready = isChannelGatewayReady(c.id);
                        return {
                          value: c.id,
                          label: `${resolveChannelName(c, 'zh')}${ready ? '' : ` (${t('settings.pay_missing_secret', '未配密钥')})`}`,
                        };
                      })}
                    />
                  </div>
                  <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }}>
                    {t('settings.pay_backup_channels_hint', '当其它支付渠道因故障自动下线时，系统将自动启用所有已配置好密钥的健康备用渠道接管')}
                  </div>
                  {backupChannels.length === 0 ? (
                    <div
                      style={{
                        padding: '24px 12px',
                        textAlign: 'center',
                        borderRadius: 8,
                        border: '1px dashed var(--ant-color-border-secondary)',
                        color: 'var(--ant-color-text-secondary)',
                        fontSize: 12.5,
                      }}
                    >
                      {t('settings.pay_backup_channels_empty', '暂未添加备用接管渠道，请点击右上角「+ 添加备用渠道」')}
                    </div>
                  ) : (
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                      {backupChannels.map((item) => {
                        const isFaultOffline =
                          !item.enabled && !!(item.fault_offline || channelFaults[item.id]?.fault_offline);
                        return (
                          <div
                            key={item.id}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'space-between',
                              padding: '8px 12px',
                              borderRadius: 8,
                              background: 'var(--ant-color-bg-container)',
                              border: '1px solid var(--ant-color-border-secondary)',
                            }}
                          >
                            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                              {channelIcon(item.id, item.logo_url, 22)}
                              <span style={{ fontWeight: 500, fontSize: 13.5 }}>
                                {resolveChannelName(item, 'zh')}
                              </span>
                              {isFaultOffline ? (
                                <Tag color="error" style={{ margin: 0 }}>{t('settings.pay_backup_fault_locked', '故障锁定中')}</Tag>
                              ) : item.enabled ? (
                                <Tag color="success" style={{ margin: 0 }}>{t('settings.pay_backup_online_takeover', '已在线 / 接管中')}</Tag>
                              ) : (
                                <Tag color="processing" style={{ margin: 0 }}>{t('settings.pay_backup_standby', '待命就绪')}</Tag>
                              )}
                            </div>
                            <Button
                              size="small"
                              type="text"
                              danger
                              icon={<DeleteOutlined />}
                              onClick={() => handlePolicyChannelChange(editingPolicy.id, 'backup', item.id, false)}
                            >
                              {t('settings.remove', '移除')}
                            </Button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </Col>
            </Row>

            {/* 全渠道故障日志分页列表（最多保留 100 条） */}
            <div
              style={{
                padding: '16px',
                borderRadius: 10,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 10,
                  marginBottom: 12,
                }}
              >
                <Space size={8}>
                  <AlertOutlined style={{ color: '#ff4d4f', fontSize: 15 }} />
                  <span style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_fault_logs_title', '支付渠道故障日志')}</span>
                  <Tag style={{ margin: 0 }}>
                    {t('settings.pay_fault_logs_count', '共 {{count}} 条（最多保留最近 100 条）', { count: filteredFaultLogs.length })}
                  </Tag>
                </Space>
                <Space size={8} wrap>
                  <Select
                    size="small"
                    style={{ width: 170 }}
                    value={faultFilterChannelId}
                    onChange={(val) => setFaultFilterChannelId(val)}
                    options={[
                      { value: 'all', label: t('settings.pay_all_channels', '全部支付渠道') },
                      ...sortedChannels.map((c) => ({
                        value: c.id,
                        label: resolveChannelName(c, 'zh'),
                      })),
                    ]}
                  />
                  <Button
                    size="small"
                    icon={<ReloadOutlined />}
                    onClick={() => fetchSettings()}
                    loading={loadingChannels}
                  >
                    {t('common.refresh', '刷新')}
                  </Button>
                  <Popconfirm
                    title={
                      faultFilterChannelId === 'all'
                        ? t('settings.pay_clear_all_faults_confirm', '确定清空全部支付渠道的故障日志？')
                        : t('settings.pay_clear_channel_faults_confirm', '确定清空当前筛选渠道的故障日志？')
                    }
                    description={t('settings.pay_clear_faults_desc', '清空后历史故障记录将被移除，不影响当前各渠道的开关状态。')}
                    okText={t('settings.pay_confirm_clear', '确定清空')}
                    cancelText={t('common.cancel', '取消')}
                    okButtonProps={{ danger: true }}
                    onConfirm={() => handleClearChannelFaults(faultFilterChannelId)}
                    disabled={filteredFaultLogs.length === 0}
                  >
                    <Button
                      size="small"
                      danger
                      icon={<DeleteOutlined />}
                      loading={clearingFaults}
                      disabled={filteredFaultLogs.length === 0}
                    >
                      {faultFilterChannelId === 'all' ? t('settings.pay_clear_all_logs_btn', '清空全部日志') : t('settings.pay_clear_channel_logs_btn', '清空该渠道日志')}
                    </Button>
                  </Popconfirm>
                </Space>
              </div>

              <Table<PaymentChannelFaultLog>
                rowKey="id"
                size="small"
                dataSource={filteredFaultLogs}
                columns={faultColumns}
                locale={{
                  emptyText: (
                    <div style={{ padding: '28px 16px', textAlign: 'center' }}>
                      <CheckCircleOutlined style={{ fontSize: 26, color: '#10b981', marginBottom: 8, display: 'block' }} />
                      <div style={{ fontSize: 13.5, fontWeight: 500, color: 'var(--ant-color-text)' }}>
                        {t('settings.pay_no_fault_logs_title', '暂无支付网关故障记录')}
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginTop: 4 }}>
                        {t('settings.pay_no_fault_logs_desc', '当各支付渠道在创建订单或网关探活时发生风控拦截、签名鉴权错误或超时异常，将在此汇总展示最近 100 条明细')}
                      </div>
                    </div>
                  ),
                }}
                pagination={{
                  defaultPageSize: 10,
                  showSizeChanger: true,
                  pageSizeOptions: ['10', '20', '50', '100'],
                  showTotal: (total) => t('settings.pay_total_records', '共 {{total}} 条记录', { total }),
                }}
              />
            </div>
          </div>
        );
      })(),
    },
    {
      key: 'invoices',
      label: t('settings.pay_tab_invoices', '收据与发票'),
      children: (
        <div>
          {/* 1. 发票与收据全局参数设置 */}
          <div>
            <div style={{ marginBottom: 16 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <FileTextOutlined style={{ color: '#722ed1', fontSize: 16 }} />
                <span style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_invoices_global_title', '发票与收据全局业务参数配置')}</span>
              </div>
            </div>
            <Form
              form={formInvoices}
              layout="vertical"
              onFinish={handleSaveInvoices}
              autoComplete="off"
            >
              <div style={{ marginBottom: 20, padding: '14px 16px', background: 'var(--ant-color-fill-quaternary)', borderRadius: 8, display: 'flex', alignItems: 'center', justifyContent: 'space-between', border: '1px solid var(--ant-color-border-secondary)' }}>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_enable_invoices_service', '开启 Invoices 收据与发票服务')}</div>
                </div>
                <Form.Item name="invoice_enabled" valuePropName="checked" noStyle>
                  <Switch checkedChildren={t('settings.enabled', '已开启')} unCheckedChildren={t('settings.disabled', '已关闭')} />
                </Form.Item>
              </div>

              <Form.Item
                name="invoice_mode"
                label={t('settings.pay_invoice_mode_label', '发票模式选择')}
                rules={[{ required: true, message: t('settings.pay_invoice_mode_required', '请选择发票模式') }]}
              >
                <Radio.Group optionType="button" buttonStyle="solid">
                  <Radio.Button value="international">{t('settings.pay_invoice_mode_intl', '🌐 国际模式 (海外模式 - Invoices & Receipts)')}</Radio.Button>
                  <Radio.Button value="china">
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      <RegionFlagSvg code="CNY" />
                      <span>{t('settings.pay_invoice_mode_china', '中国大陆境内模式 (增值税发票申请)')}</span>
                    </span>
                  </Radio.Button>
                </Radio.Group>
              </Form.Item>

              <Divider style={{ margin: '24px 0 20px' }} />

              {/* 2. 各用户等级开票权限快捷配置（实时双向同步） */}
          <div style={{ opacity: isInvoiceServiceEnabled ? 1 : 0.65, transition: 'opacity 0.2s ease-in-out', marginBottom: 28 }}>
            {!isInvoiceServiceEnabled && (
              <Alert
                type="warning"
                showIcon
                style={{ marginBottom: 16, borderRadius: 8 }}
                message={t('settings.pay_invoices_service_disabled_title', '发票与收据全局服务未开启')}
                description={t('settings.pay_invoices_service_disabled_desc', '需在上方开启「Invoices 收据与发票服务」总开关，下方方可配置各用户等级的开票权限。')}
              />
            )}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 12,
                marginBottom: 14,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <CheckCircleOutlined style={{ color: '#10b981', fontSize: 16 }} />
                  <span style={{ fontWeight: 600, fontSize: 14 }}>{t('settings.pay_level_invoice_perm_title', '各用户等级开票权限配置（实时双向同步）')}</span>
                </div>
                <span
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 6,
                    padding: '1px 8px',
                    borderRadius: 9999,
                    fontSize: 12,
                    fontWeight: 500,
                    backgroundColor: allLevelsEnabled
                      ? 'rgba(16, 185, 129, 0.1)'
                      : noneLevelsEnabled
                      ? 'rgba(148, 163, 184, 0.12)'
                      : 'rgba(59, 130, 246, 0.1)',
                    color: allLevelsEnabled ? '#059669' : noneLevelsEnabled ? '#64748b' : '#2563eb',
                    border: `1px solid ${
                      allLevelsEnabled
                        ? 'rgba(16, 185, 129, 0.28)'
                        : noneLevelsEnabled
                        ? 'rgba(148, 163, 184, 0.25)'
                        : 'rgba(59, 130, 246, 0.28)'
                    }`,
                  }}
                >
                  <span
                    style={{
                      width: 6,
                      height: 6,
                      borderRadius: '50%',
                      backgroundColor: allLevelsEnabled ? '#10b981' : noneLevelsEnabled ? '#94a3b8' : '#3b82f6',
                    }}
                  />
                  {t('settings.pay_levels_enabled_ratio', '已开启 {{enabled}} / {{total}} 个等级', { enabled: enabledLevelsCount, total: totalLevelsCount })}
                </span>
              </div>
              <span style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)' }}>
                {t('settings.pay_levels_sidebar_hint', '开启后，属于该等级的用户登录后即可在左侧「账户中心」访问「财务发票」二级菜单')}
              </span>
            </div>
            {/* 顶部总控栏 (shadcn 风格) */}
            <div
              style={{
                display: 'flex',
                flexWrap: 'wrap',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 12,
                padding: '12px 16px',
                marginBottom: 16,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
                borderRadius: 8,
              }}
            >
              {/* 左侧：全部等级统一开关 + 状态 */}
              <div style={{ display: 'flex', alignItems: 'center', gap: 14, flexWrap: 'wrap' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span style={{ fontWeight: 600, fontSize: 13 }}>{t('settings.pay_enable_all_levels', '全部等级统一开启')}</span>
                  <Switch
                    checked={allLevelsEnabled}
                    loading={batchUpdating}
                    disabled={!isInvoiceServiceEnabled}
                    checkedChildren={t('settings.pay_all_opened', '已全开')}
                    unCheckedChildren={t('settings.pay_not_all_opened', '未全开')}
                    onChange={(checked) => handleToggleAllLevels(checked)}
                  />
                </div>
                {allLevelsEnabled && (
                  <Button
                    type="link"
                    size="small"
                    onClick={() => setShowLevelDetails((prev) => !prev)}
                    style={{ fontSize: 12, padding: 0 }}
                  >
                    {showLevelDetails ? t('settings.pay_collapse_level_details', '收起各等级明细') : t('settings.pay_expand_level_details', '按等级单独配置 / 查看明细')}
                  </Button>
                )}
              </div>

              {/* 右侧：一键全部开启 / 一键全部关闭 快捷操作组 */}
              <Space size={8} wrap>
                <Button
                  size="small"
                  type="primary"
                  icon={<CheckCircleOutlined />}
                  loading={batchUpdating}
                  disabled={!isInvoiceServiceEnabled || allLevelsEnabled || totalLevelsCount === 0}
                  onClick={() => handleToggleAllLevels(true)}
                  style={{
                    backgroundColor: '#10b981',
                    borderColor: '#10b981',
                    borderRadius: 6,
                    fontWeight: 500,
                  }}
                >
                  {t('settings.pay_batch_enable_all_btn', '一键全部开启')}
                </Button>

                <Popconfirm
                  title={t('settings.pay_disable_all_levels_confirm', '确认关闭全部用户等级的发票权限？')}
                  description={t('settings.pay_disable_all_levels_desc', '关闭后，所有等级的普通用户将无法在个人中心使用发票与交易凭单功能（管理员不受影响）。')}
                  okText={t('settings.pay_confirm_close', '确定关闭')}
                  cancelText={t('common.cancel', '取消')}
                  okButtonProps={{ danger: true }}
                  disabled={!isInvoiceServiceEnabled || noneLevelsEnabled || totalLevelsCount === 0 || batchUpdating}
                  onConfirm={() => handleToggleAllLevels(false)}
                >
                  <Button
                    size="small"
                    danger
                    icon={<StopOutlined />}
                    loading={batchUpdating}
                    disabled={!isInvoiceServiceEnabled || noneLevelsEnabled || totalLevelsCount === 0}
                    style={{ borderRadius: 6, fontWeight: 500 }}
                  >
                    {t('settings.pay_batch_disable_all_btn', '一键全部关闭')}
                  </Button>
                </Popconfirm>

                <Button
                  size="small"
                  icon={<ReloadOutlined />}
                  loading={loadingUserLevels || batchUpdating}
                  onClick={fetchUserLevels}
                  style={{ borderRadius: 6 }}
                >
                  {t('settings.refresh_list', '刷新列表')}
                </Button>
              </Space>
            </div>

            {(!allLevelsEnabled || showLevelDetails) ? (
              <>
                {/* 多选批量操作工具栏 */}
                {selectedLevelKeys.length > 0 && (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      padding: '8px 14px',
                      marginBottom: 12,
                      background: 'rgba(59, 130, 246, 0.08)',
                      border: '1px solid rgba(59, 130, 246, 0.25)',
                      borderRadius: 8,
                    }}
                  >
                    <span style={{ fontSize: 13, color: '#2563eb', fontWeight: 500 }}>
                      {t('settings.pay_selected_levels_count', '已勾选 {{count}} 个用户等级', { count: selectedLevelKeys.length })}
                    </span>
                    <Space size={8}>
                      <Button
                        size="small"
                        type="primary"
                        icon={<CheckOutlined />}
                        loading={batchUpdating}
                        disabled={!isInvoiceServiceEnabled}
                        onClick={() => handleBatchToggleSelectedLevels(true)}
                        style={{ borderRadius: 6, fontSize: 12 }}
                      >
                        {t('settings.pay_batch_enable_selected', '批量开启所选')}
                      </Button>
                      <Button
                        size="small"
                        danger
                        icon={<CloseOutlined />}
                        loading={batchUpdating}
                        disabled={!isInvoiceServiceEnabled}
                        onClick={() => handleBatchToggleSelectedLevels(false)}
                        style={{ borderRadius: 6, fontSize: 12 }}
                      >
                        {t('settings.pay_batch_disable_selected', '批量关闭所选')}
                      </Button>
                      <Button
                        size="small"
                        type="text"
                        onClick={() => setSelectedLevelKeys([])}
                        style={{ fontSize: 12 }}
                      >
                        {t('settings.pay_deselect', '取消选择')}
                      </Button>
                    </Space>
                  </div>
                )}

                <Table
                  rowKey="id"
                  loading={loadingUserLevels || batchUpdating}
                  dataSource={userLevels}
                  columns={userLevelColumns}
                  pagination={false}
                  size="middle"
                  rowSelection={{
                    selectedRowKeys: selectedLevelKeys,
                    onChange: (keys) => setSelectedLevelKeys(keys),
                    getCheckboxProps: () => ({
                      disabled: !isInvoiceServiceEnabled,
                    }),
                  }}
                />
              </>
            ) : (
              <div
                style={{
                  padding: '12px 16px',
                  borderRadius: 8,
                  backgroundColor: 'rgba(16, 185, 129, 0.05)',
                  border: '1px dashed rgba(16, 185, 129, 0.28)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  flexWrap: 'wrap',
                  gap: 10,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <CheckCircleOutlined style={{ color: '#10b981', fontSize: 14 }} />
                  <span style={{ fontSize: 13, color: 'var(--ant-color-text-secondary)' }}>
                    {t('settings.pay_all_levels_collapsed_hint', '已开启「全部等级统一开启」，所有用户等级（共 {{count}} 个）均已默认开通发票与收据权限，各等级明细已自动精简折叠。', { count: totalLevelsCount })}
                  </span>
                </div>
                <Button
                  type="link"
                  size="small"
                  onClick={() => setShowLevelDetails(true)}
                  style={{ fontSize: 12, padding: 0 }}
                >
                  {t('settings.pay_custom_per_level', '按等级自定义配置')}
                </Button>
              </div>
            )}
          </div>

              <Divider style={{ margin: '24px 0 20px' }} />

              {/* 🏢 开票主体与销方基础信息 (支持多主体及普票/专票资质配置) */}
              <div
                style={{
                  background: 'var(--ant-color-bg-container)',
                  border: '1px solid var(--ant-color-border-secondary)',
                  borderRadius: 8,
                  padding: '16px 18px',
                  marginTop: 14,
                  marginBottom: 16,
                }}
              >
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    flexWrap: 'wrap',
                    gap: 10,
                    marginBottom: 14,
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontWeight: 600, fontSize: 14 }}>
                      <BankOutlined style={{ color: '#1677ff' }} />
                      <span>{isChinaMode ? t('settings.pay_seller_title_china', '开票主体与销方基础信息 (Company & Seller Info)') : t('settings.pay_seller_title_intl', '开票主体信息 (Issuer / Seller Info)')}</span>
                      <span
                        style={{
                          fontSize: 12,
                          fontWeight: 'normal',
                          color: 'var(--ant-color-text-secondary)',
                          marginLeft: 4,
                        }}
                      >
                        {t('settings.pay_seller_count', '（共 {{count}} 个主体）', { count: sellerSubjects.length })}
                      </span>
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--ant-color-text-secondary)', marginTop: 2 }}>
                      {isChinaMode
                        ? t('settings.pay_seller_desc_china', '配置对外开票的销方主体。支持增设多个主体，并独立配置是否支持开具增值税普通发票与增值税专用发票资质。')
                        : t('settings.pay_seller_desc_intl', '配置对外开具 Receipt & Invoice 的收款销方主体，支持增设多个主体并设置默认开票主体。')}
                    </div>
                  </div>

                  <Button
                    type="primary"
                    size="small"
                    icon={<PlusOutlined />}
                    onClick={handleOpenAddSeller}
                    style={{
                      borderRadius: 6,
                      background: isLight ? '#09090b' : '#fafafa',
                      color: isLight ? '#fafafa' : '#09090b',
                    }}
                  >
                    {t('settings.pay_add_seller_btn', '添加开票主体')}
                  </Button>
                </div>

                {/* 主体列表 */}
                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                  {sellerSubjects.map((seller) => {
                    const isDef = !!seller.is_default;
                    return (
                      <div
                        key={seller.id}
                        style={{
                          padding: '12px 16px',
                          borderRadius: 6,
                          border: isDef
                            ? (isLight ? '1px solid #10b981' : '1px solid #059669')
                            : '1px solid var(--ant-color-border-secondary)',
                          background: isDef
                            ? (isLight ? 'rgba(16, 185, 129, 0.04)' : 'rgba(16, 185, 129, 0.08)')
                            : 'var(--ant-color-fill-quaternary)',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          flexWrap: 'wrap',
                          gap: 12,
                        }}
                      >
                        {/* 左侧主体信息与资质标签 */}
                        <div style={{ flex: 1, minWidth: 260 }}>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap', marginBottom: 4 }}>
                            <span style={{ fontWeight: 600, fontSize: 14 }}>{seller.company_name}</span>
                            {isDef && (
                              <Tag color="success" style={{ borderRadius: 4, fontSize: 11, margin: 0 }}>
                                {t('settings.pay_default_seller_tag', '默认主体')}
                              </Tag>
                            )}
                            {/* 境内模式展示普票/专票支持资质标签 */}
                            {isChinaMode && (
                              <>
                                <Tag
                                  style={{
                                    borderRadius: 4,
                                    fontSize: 11,
                                    margin: 0,
                                    background: seller.support_normal
                                      ? (isLight ? '#eff6ff' : '#1e293b')
                                      : (isLight ? '#f4f4f5' : '#27272a'),
                                    color: seller.support_normal ? '#2563eb' : '#a1a1aa',
                                    border: seller.support_normal
                                      ? '1px solid #bfdbfe'
                                      : '1px solid var(--ant-color-border-secondary)',
                                  }}
                                >
                                  {seller.support_normal ? t('settings.pay_vat_normal_ok', '✓ 增值税普通发票') : t('settings.pay_vat_normal_no', '✕ 不支持普票')}
                                </Tag>
                                <Tag
                                  style={{
                                    borderRadius: 4,
                                    fontSize: 11,
                                    margin: 0,
                                    background: seller.support_special
                                      ? (isLight ? '#faf5ff' : '#3b0764')
                                      : (isLight ? '#f4f4f5' : '#27272a'),
                                    color: seller.support_special ? '#9333ea' : '#a1a1aa',
                                    border: seller.support_special
                                      ? '1px solid #e9d5ff'
                                      : '1px solid var(--ant-color-border-secondary)',
                                  }}
                                >
                                  {seller.support_special ? t('settings.pay_vat_special_ok', '★ 增值税专用发票') : t('settings.pay_vat_special_no', '✕ 不支持专票')}
                                </Tag>
                              </>
                            )}
                          </div>

                          <div
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: 16,
                              fontSize: 12,
                              color: 'var(--ant-color-text-secondary)',
                              flexWrap: 'wrap',
                            }}
                          >
                            <span>
                              {isChinaMode ? t('settings.pay_tax_id_prefix_china', '税号: ') : t('settings.pay_tax_id_prefix_intl', '营业执照号码: ')}
                              <Text code style={{ fontSize: 11 }}>{seller.tax_id || t('settings.pay_not_configured', '未配置')}</Text>
                            </span>
                            {seller.contact_email && (
                              <span>
                                {t('settings.pay_email_prefix', '邮箱: ')}<Text style={{ fontSize: 12 }}>{seller.contact_email}</Text>
                              </span>
                            )}
                            {seller.company_phone && (
                              <span>
                                {t('settings.pay_phone_prefix', '电话: ')}<Text style={{ fontSize: 12 }}>{seller.company_phone}</Text>
                              </span>
                            )}
                            {seller.company_address && (
                              <span>
                                {t('settings.pay_address_prefix', '地址: ')}<Text style={{ fontSize: 12 }}>{seller.company_address}</Text>
                              </span>
                            )}
                            {(seller.company_website || (seller as any).website) && (
                              <span>
                                {t('settings.pay_website_prefix', '网站: ')}<Text style={{ fontSize: 12 }}>{seller.company_website || (seller as any).website}</Text>
                              </span>
                            )}
                          </div>
                        </div>

                        {/* 右侧操作按钮组 */}
                        <Space size={8}>
                          {!isDef && (
                            <Button
                              size="small"
                              onClick={() => handleSetDefaultSeller(seller.id)}
                              style={{ borderRadius: 4, fontSize: 12 }}
                            >
                              {t('settings.pay_set_default', '设为默认')}
                            </Button>
                          )}
                          <Button
                            size="small"
                            icon={<EditOutlined />}
                            onClick={() => handleOpenEditSeller(seller)}
                            style={{ borderRadius: 4, fontSize: 12 }}
                          >
                            {t('common.edit', '编辑')}
                          </Button>
                          <Popconfirm
                            title={t('settings.pay_delete_seller_confirm', '确定删除此开票主体？')}
                            description={t('settings.pay_delete_seller_desc', '删除后，该主体将从开票主体列表中移除。')}
                            okText={t('common.delete', '删除')}
                            cancelText={t('common.cancel', '取消')}
                            okButtonProps={{ danger: true }}
                            onConfirm={() => handleDeleteSeller(seller.id)}
                          >
                            <Button
                              size="small"
                              danger
                              type="text"
                              icon={<DeleteOutlined />}
                              disabled={sellerSubjects.length <= 1}
                              style={{ borderRadius: 4, fontSize: 12 }}
                            />
                          </Popconfirm>
                        </Space>
                      </div>
                    );
                  })}
                </div>
              </div>

              <Form.Item noStyle dependencies={['invoice_mode']}>
                {({ getFieldValue }) => {
                  const mode = getFieldValue('invoice_mode') || 'international';
                  if (mode === 'china') {
                    return (
                      <Card
                        size="small"
                        title={
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                            <RegionFlagSvg code="CNY" />
                            <span>{t('settings.pay_china_invoice_card_title', '中国大陆境内发票设置 (China Domestic Invoice Settings)')}</span>
                          </span>
                        }
                        style={{ background: 'var(--ant-color-bg-container)', marginTop: 12, marginBottom: 16 }}
                      >
                        <Row gutter={16}>
                          <Col xs={24} md={12}>
                            <Form.Item
                              name="china_min_amount"
                              label={t('settings.pay_china_min_amount_label', '最低开票金额限制 (元)')}
                              extra={t('settings.pay_china_min_amount_extra', '单次申请开票的最低充值消费金额门槛')}
                            >
                              <InputNumber style={{ width: '100%' }} min={0} step={10} precision={2} />
                            </Form.Item>
                          </Col>
                          <Col xs={24} md={12}>
                            <Form.Item
                              name="china_tax_rate"
                              label={t('settings.pay_china_tax_rate_label', '发票税率 (%)')}
                              extra={t('settings.pay_china_tax_rate_extra', '通常为 6% 或 3%')}
                            >
                              <InputNumber style={{ width: '100%' }} min={0} max={100} step={1} precision={2} />
                            </Form.Item>
                          </Col>
                        </Row>
                        <Form.Item
                          name="china_invoice_content"
                          label={t('settings.pay_china_invoice_content_label', '发票内容 / 货物或应税劳务名称')}
                          extra={t('settings.pay_china_invoice_content_extra', '如：*信息技术服务*软件技术服务费')}
                        >
                          <Input placeholder={t('settings.pay_china_invoice_content_placeholder', '*信息技术服务*软件技术服务费')} />
                        </Form.Item>
                        <Form.Item
                          name="china_invoice_notice"
                          label={t('settings.pay_china_invoice_notice_label', '开票说明与注意事项')}
                          extra={t('settings.pay_china_invoice_notice_extra', '展示在用户端申请开票界面的温馨提示')}
                        >
                          <Input.TextArea rows={3} placeholder={t('settings.pay_china_invoice_notice_placeholder', '增值税普通发票将在审核通过后发送至填写的邮箱...')} />
                        </Form.Item>
                      </Card>
                    );
                  }

                  return (
                    <Card size="small" title={t('settings.pay_intl_invoice_card_title', '🌐 国际模式凭单与展示配置 (International Format & Card Settings)')} style={{ background: 'var(--ant-color-bg-container)', marginTop: 12, marginBottom: 16 }}>
                      <div style={{ marginBottom: 16, fontSize: 13, color: 'var(--ant-color-text-secondary)' }}>
                        {t('settings.pay_intl_invoice_card_hint', '💡 以下配置信息将直接呈现在用户端商业发票（Commercial Invoice）与付款收据（Payment Receipt）的打印/预览文件中。')}
                      </div>
                      <Row gutter={16}>
                        <Col xs={24} md={8}>
                          <Form.Item
                            name="invoice_currency_symbol"
                            label={t('settings.pay_invoice_currency_symbol_label', '货币符号 (Currency Symbol)')}
                          >
                            <Input placeholder="$" />
                          </Form.Item>
                        </Col>
                        <Col xs={24} md={8}>
                          <Form.Item
                            name="invoice_prefix"
                            label={t('settings.pay_invoice_prefix_label', '发票编号前缀 (Invoice No. Prefix)')}
                          >
                            <Input placeholder="INV-" />
                          </Form.Item>
                        </Col>
                        <Col xs={24} md={8}>
                          <Form.Item
                            name="receipt_prefix"
                            label={t('settings.pay_receipt_prefix_label', '收据编号前缀 (Receipt No. Prefix)')}
                          >
                            <Input placeholder="REC-" />
                          </Form.Item>
                        </Col>
                      </Row>
                      <Form.Item
                        name="invoice_notes"
                        label={t('settings.pay_invoice_notes_label', '底部附言与条款 (Default Notes & Terms)')}
                        extra={t('settings.pay_invoice_notes_extra', '将显示在发票和收据底部的感谢语或业务须知')}
                      >
                        <Input.TextArea rows={2} placeholder="Thank you for your business! Payment has been processed in full." />
                      </Form.Item>
                      <Space size={24} style={{ marginTop: 8 }}>
                        <Form.Item
                          name="invoice_show_invoices"
                          label={t('settings.pay_show_invoices_label', '展示 Invoices 账单列表卡片')}
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                        <Form.Item
                          name="invoice_show_receipts"
                          label={t('settings.pay_show_receipts_label', '展示 Receipts 交易凭证卡片')}
                          valuePropName="checked"
                        >
                          <Switch />
                        </Form.Item>
                      </Space>
                    </Card>
                  );
                }}
              </Form.Item>

              <Form.Item style={{ marginTop: 16 }}>
                <Button type="primary" htmlType="submit" loading={savingInvoices}>
                  {t('settings.pay_save_invoices_btn', '保存发票全局设置')}
                </Button>
              </Form.Item>
            </Form>
          </div>
        </div>
      ),
    },
    {
      key: 'promotions',
      label: t('settings.tab_recharge_promotions', '营销活动'),
      children: (
        <RechargePromotionsTab
          campaigns={fullSettings?.recharge_promotions?.campaigns || []}
          currencySymbol={fullSettings?.currency?.currency_symbol || '¥'}
          onSave={async (nextCampaigns: RechargePromoCampaign[]) => {
            const updatedSettings = await (request.post('/settings', {
              recharge_promotions: { campaigns: nextCampaigns },
            }) as any);
            updateStoreSettings(updatedSettings);
            setFullSettings((prev: any) => ({
              ...(prev || {}),
              ...(updatedSettings || {}),
              recharge_promotions: updatedSettings?.recharge_promotions || {
                campaigns: nextCampaigns,
              },
            }));
          }}
        />
      ),
    },
  ];

  const getPageTitle = () => {
    if (editingId) {
      const fState = channelFaults[editingId];
      const logsCount = fState?.logs?.length || 0;
      return (
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 12 }}>
          <Space size={12}>
            <Button icon={<ArrowLeftOutlined />} onClick={closeEditor} disabled={savingArtsPay} size="small">
              {t('common.back')}
            </Button>
            <span>{t('settings.pay_editing_channel_title', '配置支付渠道 · {{name}}', { name: editingMeta?.defaultName || editingId })}</span>
          </Space>
          <Badge count={logsCount} size="small" offset={[-4, 2]}>
            <Button
              size="small"
              icon={<AlertOutlined />}
              disabled={savingArtsPay}
              danger={!!fState?.fault_offline}
              onClick={() => {
                setFaultFilterChannelId(editingId);
                closeEditor();
                handleTabChange('failover');
              }}
            >
              {t('settings.pay_fault_logs_btn', '故障日志')}
            </Button>
          </Badge>
        </div>
      );
    }
    return t('menu.payment_settings', '支付设置');
  };

  return (
    <Card
      bordered={false}
      title={getPageTitle()}
      style={{ borderRadius: 12 }}
      styles={editingId ? { body: { padding: '4px 20px 8px' } } : undefined}
    >
      <style>{`
        .settings-compact-form .ant-form-item {
          margin-bottom: 12px;
        }
        .settings-compact-form .ant-form-item-label {
          padding-bottom: 2px;
        }
        .settings-compact-form .ant-form-item-label > label {
          font-size: 13px;
          font-weight: 500;
        }
        .settings-compact-form .ant-form-item-extra {
          font-size: 12px;
          margin-top: 2px;
          line-height: 1.4;
        }
        .settings-compact-form .ant-card-body {
          padding: 16px 20px;
        }
        .settings-compact-form .ant-tabs-nav {
          margin-bottom: 14px;
        }
        .channel-edit-compact .ant-form-item {
          margin-bottom: 8px;
        }
        .channel-edit-compact .ant-divider-horizontal {
          margin: 8px 0;
        }
        .channel-edit-compact .ant-alert {
          margin-bottom: 8px;
        }
      `}</style>
      {!editingId ? (
        <div className="settings-compact-form">
          <Tabs activeKey={activeTab} onChange={handleTabChange} items={tabItems} />
        </div>
      ) : (
        <div style={{ animation: 'fadeIn 0.3s' }} className="settings-compact-form channel-edit-compact">
          <div style={{ maxWidth: 880, width: '100%' }}>
            <Form form={formDisplay} layout="vertical" autoComplete="off" disabled={savingArtsPay}>
              <Divider plain>{t('settings.pay_section_user_display', '用户端展示')}</Divider>

              <Form.Item
                label={t('settings.pay_amount_color_label', '充值金额显示颜色')}
                name="amount_color"
                extra={t('settings.pay_amount_color_hint', '控制该渠道应付金额、手续费和到账金额的显示颜色')}
              >
                <Radio.Group options={[
                  { label: t('settings.pay_amount_color_red', '红色（默认）'), value: 'red' },
                  { label: t('settings.pay_amount_color_green', '绿色'), value: 'green' },
                ]} />
              </Form.Item>

              <div style={{
                display: 'flex',
                flexWrap: 'wrap',
                alignItems: 'center',
                gap: 16,
                marginBottom: 8,
              }}>
                <Form.Item label={t('settings.pay_enable_channel_label', '启用该渠道')} name="enabled" valuePropName="checked" style={{ marginBottom: 0 }}>
                  <Switch />
                </Form.Item>
                {editingId === 'allinpay' && (
                  <>
                    <Form.Item
                      label={t('settings.pay_sub_wechat_label', '微信子渠道')}
                      name="allinpay_wechat_enabled"
                      valuePropName="checked"
                      style={{ marginBottom: 0 }}
                    >
                      <Switch />
                    </Form.Item>
                    <Form.Item
                      label={t('settings.pay_sub_alipay_label', '支付宝子渠道')}
                      name="allinpay_alipay_enabled"
                      valuePropName="checked"
                      style={{ marginBottom: 0 }}
                    >
                      <Switch />
                    </Form.Item>
                  </>
                )}
                {editingId === 'lakala' && (
                  <>
                    <Form.Item
                      label={t('settings.pay_lakala_show_sub_label', '平级展示子渠道')}
                      name="lakala_show_sub_channels"
                      valuePropName="checked"
                      style={{ marginBottom: 0 }}
                      tooltip={t('settings.pay_lakala_show_sub_tooltip', '开启后，充值页按下面勾选的支付方式各出一张卡片。取消勾选「拉卡拉支付」本体后，只显示打开的子渠道。')}
                    >
                      <Switch />
                    </Form.Item>
                  </>
                )}
                {editingId === 'antom' && (
                  <Form.Item
                    label={t('settings.pay_lakala_show_sub_label', '平级展示子渠道')}
                    name="antom_show_sub_channels"
                    valuePropName="checked"
                    style={{ marginBottom: 0 }}
                    tooltip={t('settings.pay_antom_show_sub_tooltip', '开启后，按已勾选且当前设备可用的支付方式各出一张卡片。取消勾选「Antom」本体后，只显示打开的子渠道。')}
                  >
                    <Switch />
                  </Form.Item>
                )}
                <Form.Item
                  label={t('settings.pay_sort_weight_label', '排序权重')}
                  name="sort_order"
                  style={{ marginBottom: 0 }}
                >
                  <InputNumber min={0} max={9999} style={{ width: 100 }} placeholder="0" />
                </Form.Item>
              </div>

              <Row gutter={16}>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={
                      <Space size={4}>
                        <span>{t('settings.pay_zh_title_label', '中文主标题')}</span>
                        <Text type="secondary" style={{ fontSize: 12, fontWeight: 'normal' }}>{t('settings.pay_zh_title_hint', '（用户端展示名称）')}</Text>
                      </Space>
                    }
                    name="display_name"
                    extra={t('settings.pay_default_name_extra', '留空使用默认名称：{{name}}', { name: editingMeta?.defaultName || editingId })}
                  >
                    <Input placeholder={editingMeta?.defaultName} allowClear maxLength={32} />
                  </Form.Item>
                </Col>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={
                      <Space size={4}>
                        <span>{t('settings.pay_en_title_label', '英文主标题')}</span>
                        <Text type="secondary" style={{ fontSize: 12, fontWeight: 'normal' }}>{t('settings.pay_en_title_hint', '（英文站点展示名称）')}</Text>
                      </Space>
                    }
                    name="display_name_en"
                    extra={t('settings.pay_default_name_extra', '留空使用默认名称：{{name}}', { name: editingMeta?.defaultNameEn || editingMeta?.defaultName || editingId })}
                  >
                    <Input placeholder={editingMeta?.defaultNameEn || editingMeta?.defaultName} allowClear maxLength={32} />
                  </Form.Item>
                </Col>
              </Row>

              <Row gutter={16}>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={
                      <Space size={4}>
                        <span>{t('settings.pay_zh_subtitle_label', '中文副标题')}</span>
                        <Text type="secondary" style={{ fontSize: 12, fontWeight: 'normal' }}>{t('settings.pay_subtitle_badge_hint', '（角标/说明）')}</Text>
                      </Space>
                    }
                    name="subtitle"
                    extra={t('settings.pay_default_subtitle_extra', '留空使用默认：{{val}}', { val: editingMeta?.defaultSubtitle || t('settings.pay_none_text', '无') })}
                  >
                    <Input placeholder={editingMeta?.defaultSubtitle} allowClear maxLength={32} />
                  </Form.Item>
                </Col>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={
                      <Space size={4}>
                        <span>{t('settings.pay_en_subtitle_label', '英文副标题')}</span>
                        <Text type="secondary" style={{ fontSize: 12, fontWeight: 'normal' }}>{t('settings.pay_subtitle_badge_hint', '（角标/说明）')}</Text>
                      </Space>
                    }
                    name="subtitle_en"
                    extra={t('settings.pay_default_subtitle_extra', '留空使用默认：{{val}}', { val: editingMeta?.defaultSubtitleEn || 'None' })}
                  >
                    <Input placeholder={editingMeta?.defaultSubtitleEn} allowClear maxLength={32} />
                  </Form.Item>
                </Col>
              </Row>

              <Form.Item
                label={t('settings.pay_logo_url_label', 'Logo 图片 URL')}
                name="logo_url"
                extra={t('settings.pay_logo_url_extra', '支持输入自定义 Logo 图片链接（PNG/SVG/WebP），留空则使用系统内置官方矢量图标')}
              >
                <Input placeholder="https://..." allowClear />
              </Form.Item>

              {editingId === 'antom' && (
                <Form.Item
                  label={
                    <Space size={6}>
                      <span style={{ fontWeight: 600 }}>{t('settings.pay_antom_modes_label', '支持的支付方式')}</span>
                      <Button
                        htmlType="button"
                        size="small"
                        icon={<ReloadOutlined />}
                        loading={syncingAntom}
                        onClick={() => { void syncAntomCatalog(); }}
                      >
                        {t('settings.pay_antom_sync', '同步支付方式')}
                      </Button>
                    </Space>
                  }
                  name="antom_enabled_methods"
                  extra={t('settings.pay_antom_modes_extra', '勾选后才会出现在用户充值里。未开平级时只显示 Antom 本体这一张卡，所以本体保持勾选。开了平级后可以取消本体，只留打开的子渠道。')}
                >
                  <Checkbox.Group style={{ width: '100%', marginTop: 8 }}>
                    <Row gutter={[16, 16]}>
                      <Col xs={24} sm={12} key={PAY_CHANNEL_SELF}>
                        <div
                          onClick={(e) => {
                            if (!watchedAntomFlat) return;
                            const target = e.target as HTMLElement;
                            if (target.tagName.toLowerCase() === 'input' || target.closest('.ant-checkbox')) return;
                            const current: string[] = formDisplay.getFieldValue('antom_enabled_methods') || [];
                            const next = current.includes(PAY_CHANNEL_SELF)
                              ? current.filter((k) => k !== PAY_CHANNEL_SELF)
                              : [PAY_CHANNEL_SELF, ...current];
                            formDisplay.setFieldValue('antom_enabled_methods', next);
                          }}
                          style={{
                            ...payMethodCardStyle(true, isLight),
                            cursor: watchedAntomFlat ? 'pointer' : 'not-allowed',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                            <Checkbox value={PAY_CHANNEL_SELF} disabled={!watchedAntomFlat} />
                            <AntomIcon style={{ fontSize: 22 }} />
                            <span style={{ flex: 1, minWidth: 0, fontSize: 13.5, fontWeight: 600, lineHeight: 1.2 }}>
                              {t('settings.pay_antom_self', 'Antom 全球支付')}
                            </span>
                            <span style={{
                              fontSize: 10.5, fontFamily: 'monospace', fontWeight: 600, padding: '2px 7px', borderRadius: 4,
                              background: isLight ? 'rgba(100, 116, 139, 0.10)' : 'rgba(255, 255, 255, 0.08)',
                              color: isLight ? '#475569' : '#94a3b8', flexShrink: 0,
                            }}>本体</span>
                          </div>
                          <div style={{ marginTop: 6, paddingLeft: 24, fontSize: 12, color: 'var(--ant-color-text-secondary)', lineHeight: 1.4 }}>
                            {watchedAntomFlat
                              ? t('settings.pay_antom_self_desc', '主渠道本身。平级展示时可取消，只显示打开的子渠道')
                              : t('settings.pay_self_locked_desc', '未开平级时充值页只显示这一张卡，不能取消')}
                          </div>
                        </div>
                      </Col>
                      {antomCatalog.map((mode) => {
                          const checked = Array.isArray(watchedAntomMethods) && watchedAntomMethods.includes(mode.paymentMethodType);
                          const logo = mode.logoUrl && mode.logoUrl.startsWith('https://') ? mode.logoUrl : '';
                          return (
                            <Col xs={24} sm={12} key={mode.paymentMethodType}>
                              <div
                                onClick={(e) => {
                                  const target = e.target as HTMLElement;
                                  if (target.tagName.toLowerCase() === 'input' || target.closest('.ant-checkbox')) return;
                                  const current: string[] = formDisplay.getFieldValue('antom_enabled_methods') || [];
                                  const next = current.includes(mode.paymentMethodType)
                                    ? current.filter((k) => k !== mode.paymentMethodType)
                                    : [...current, mode.paymentMethodType];
                                  formDisplay.setFieldValue('antom_enabled_methods', next);
                                }}
                                style={{
                                  padding: '12px 14px',
                                  borderRadius: 10,
                                  cursor: 'pointer',
                                  border: checked ? '1.5px solid #1677ff' : '1px solid var(--ant-color-border-secondary)',
                                  background: checked
                                    ? (isLight ? 'rgba(22, 119, 255, 0.04)' : 'rgba(59, 130, 246, 0.12)')
                                    : 'var(--ant-color-fill-quaternary)',
                                  boxShadow: checked ? '0 2px 8px rgba(22, 119, 255, 0.08)' : 'none',
                                  transition: 'all 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
                                  userSelect: 'none',
                                }}
                              >
                                <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                                  <Checkbox value={mode.paymentMethodType} />
                                  <AntomMethodIcon code={mode.paymentMethodType} fallbackUrl={logo} size={28} />
                                  <span style={{
                                    flex: 1,
                                    minWidth: 0,
                                    fontSize: 13.5,
                                    fontWeight: 600,
                                    lineHeight: 1.2,
                                    whiteSpace: 'nowrap',
                                    overflow: 'hidden',
                                    textOverflow: 'ellipsis',
                                    color: checked ? (isLight ? '#1677ff' : '#60a5fa') : 'var(--ant-color-text)',
                                  }}>
                                    {mode.name || mode.paymentMethodType}
                                  </span>
                                  <span style={{
                                    fontSize: 10.5,
                                    fontFamily: 'monospace',
                                    fontWeight: 600,
                                    padding: '2px 7px',
                                    borderRadius: 4,
                                    background: isLight ? 'rgba(100, 116, 139, 0.10)' : 'rgba(255, 255, 255, 0.08)',
                                    color: isLight ? '#475569' : '#94a3b8',
                                    flexShrink: 0,
                                  }}>
                                    {mode.paymentMethodType}
                                  </span>
                                </div>
                                <div style={{
                                  marginTop: 6,
                                  paddingLeft: 24,
                                  fontSize: 12,
                                  color: 'var(--ant-color-text-secondary)',
                                  lineHeight: 1.4,
                                  whiteSpace: 'nowrap',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                }}>
                                  {antomMethodCaption(mode.region, mode.category, mode.paymentMethodType)}
                                </div>
                              </div>
                            </Col>
                          );
                        })}
                      </Row>
                      {antomCatalog.length === 0 && (
                        <Text type="secondary">{t('settings.pay_antom_modes_empty', '还没有名单。开启并保存后会自动同步，也可以点同步支付方式。')}</Text>
                      )}
                    </Checkbox.Group>
                </Form.Item>
              )}

              {editingId === 'lakala' && (
                <Form.Item
                  label={
                    <Space size={6}>
                      <span style={{ fontWeight: 600 }}>{t('settings.pay_lakala_modes_label', '支持的支付方式（二维码下方展示 Logo）')}</span>
                      <Tag color="blue" bordered={false} style={{ fontSize: 11, borderRadius: 10 }}>{t('settings.pay_lakala_ccss_tag', '拉卡拉官方 CCSS 聚合')}</Tag>
                    </Space>
                  }
                  name="lakala_supported_logos"
                  extra={t('settings.pay_lakala_modes_extra', '未开平级时充值页只显示拉卡拉本体这一张卡，所以本体保持勾选。开了平级后可以取消本体，只留下面打开的子渠道。其余勾选决定聚合码下方的 Logo，以及平级时出现的子卡片。')}
                  rules={[{ required: true, message: t('settings.pay_lakala_modes_rule', '请至少勾选一种支持的支付方式') }]}
                >
                  <Checkbox.Group style={{ width: '100%' }}>
                    <Row gutter={[12, 12]}>
                      <Col xs={24} sm={12} key={PAY_CHANNEL_SELF}>
                        <div
                          onClick={(e) => {
                            if (!watchedLakalaFlat) return;
                            const target = e.target as HTMLElement;
                            if (target.tagName.toLowerCase() === 'input' || target.closest('.ant-checkbox')) return;
                            const current: string[] = formDisplay.getFieldValue('lakala_supported_logos') || [];
                            const next = current.includes(PAY_CHANNEL_SELF)
                              ? current.filter((k) => k !== PAY_CHANNEL_SELF)
                              : [PAY_CHANNEL_SELF, ...current];
                            formDisplay.setFieldValue('lakala_supported_logos', next);
                          }}
                          style={{
                            ...payMethodCardStyle(true, isLight),
                            cursor: watchedLakalaFlat ? 'pointer' : 'not-allowed',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                            <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                              <Checkbox value={PAY_CHANNEL_SELF} disabled={!watchedLakalaFlat} />
                              <LakalaIcon style={{ fontSize: 22 }} />
                              <span style={{ fontSize: 13.5, fontWeight: 600, lineHeight: 1.2, whiteSpace: 'nowrap' }}>
                                {t('settings.pay_lakala_self', '拉卡拉支付')}
                              </span>
                            </div>
                            <span style={{
                              fontSize: 10.5, fontFamily: 'monospace', fontWeight: 600, padding: '2px 7px', borderRadius: 4,
                              background: isLight ? 'rgba(100, 116, 139, 0.10)' : 'rgba(255, 255, 255, 0.08)',
                              color: isLight ? '#475569' : '#94a3b8', flexShrink: 0,
                            }}>本体</span>
                          </div>
                          <div style={{ marginTop: 6, paddingLeft: 48, fontSize: 12, color: 'var(--ant-color-text-secondary)', lineHeight: 1.4 }}>
                            {watchedLakalaFlat
                              ? t('settings.pay_lakala_self_desc', '聚合收银台本身。平级展示时可取消，只显示打开的子渠道')
                              : t('settings.pay_self_locked_desc', '未开平级时充值页只显示这一张卡，不能取消')}
                          </div>
                        </div>
                      </Col>
                      {LAKALA_OFFICIAL_PAY_MODES.map((mode) => {
                        const isChecked =
                          Array.isArray(watchedLakalaLogos) && watchedLakalaLogos.includes(mode.key);
                        return (
                          <Col xs={24} sm={12} key={mode.key}>
                            <div
                              onClick={(e) => {
                                const target = e.target as HTMLElement;
                                if (target.tagName.toLowerCase() === 'input' || target.closest('.ant-checkbox')) {
                                  return;
                                }
                                const current: string[] = formDisplay.getFieldValue('lakala_supported_logos') || [];
                                const next = current.includes(mode.key)
                                  ? current.filter((k) => k !== mode.key)
                                  : [...current, mode.key];
                                formDisplay.setFieldValue('lakala_supported_logos', next);
                              }}
                              style={{
                                padding: '12px 14px',
                                borderRadius: 10,
                                cursor: 'pointer',
                                border: isChecked
                                  ? '1.5px solid #1677ff'
                                  : '1px solid var(--ant-color-border-secondary)',
                                background: isChecked
                                  ? (isLight ? 'rgba(22, 119, 255, 0.04)' : 'rgba(59, 130, 246, 0.12)')
                                  : 'var(--ant-color-fill-quaternary)',
                                boxShadow: isChecked ? '0 2px 8px rgba(22, 119, 255, 0.08)' : 'none',
                                transition: 'all 0.2s cubic-bezier(0.4, 0, 0.2, 1)',
                                userSelect: 'none',
                              }}
                            >
                              {/* 上行：Checkbox + Logo + 主标题 + 右侧 Code 胶囊 */}
                              <div
                                style={{
                                  display: 'flex',
                                  alignItems: 'center',
                                  justifyContent: 'space-between',
                                  gap: 8,
                                }}
                              >
                                <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
                                  <Checkbox value={mode.key} />
                                  <OfficialPayLogo mode={mode.key} size={22} />
                                  <span
                                    style={{
                                      fontSize: 13.5,
                                      fontWeight: 600,
                                      color: isChecked
                                        ? (isLight ? '#1677ff' : '#60a5fa')
                                        : 'var(--ant-color-text)',
                                      whiteSpace: 'nowrap',
                                      lineHeight: 1.2,
                                    }}
                                  >
                                    {mode.label}
                                  </span>
                                </div>
                                <span
                                  style={{
                                    fontSize: 10.5,
                                    fontFamily: 'monospace',
                                    fontWeight: 600,
                                    padding: '2px 7px',
                                    borderRadius: 4,
                                    background: isLight ? 'rgba(100, 116, 139, 0.10)' : 'rgba(255, 255, 255, 0.08)',
                                    color: isLight ? '#475569' : '#94a3b8',
                                    letterSpacing: 0.5,
                                    flexShrink: 0,
                                  }}
                                >
                                  {mode.code}
                                </span>
                              </div>

                              {/* 下行：说明文字，左侧缩进对齐标题（避开勾选框与Logo宽度） */}
                              <div
                                style={{
                                  marginTop: 6,
                                  paddingLeft: 48,
                                  fontSize: 12,
                                  color: 'var(--ant-color-text-secondary)',
                                  lineHeight: 1.4,
                                  whiteSpace: 'nowrap',
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                }}
                                title={mode.description}
                              >
                                {mode.description}
                              </div>
                            </div>
                          </Col>
                        );
                      })}
                    </Row>
                  </Checkbox.Group>
                </Form.Item>
              )}

              <Form.Item
                label={t('settings.pay_currencies_label', '收款币种')}
                name="currencies"
                extra={editingId === 'artsapi_pay'
                  ? '请选择 ArtsAPI 商户获准使用的收款币种。'
                  : editingId === 'stripe' || editingId === 'infini'
                  ? t('settings.pay_currencies_stripe_extra', '按顺序优先：包含站点默认货币时直接按默认货币收款，否则需在货币设置中开启实时汇率后按第一个币种换算。留空表示支持全部。')
                  : t('settings.pay_currencies_fixed_extra', '该渠道固定按 {{currencies}} 收款。与默认货币不同时，需在货币设置中开启实时汇率后才换算。', { currencies: (editingFx?.capable || []).join(' / ') || '—' })}
              >
                <Select
                  mode="multiple"
                  allowClear
                  disabled={editingId !== 'stripe' && editingId !== 'infini' && editingId !== 'artsapi_pay'}
                  placeholder={editingId === 'stripe' || editingId === 'infini' ? t('settings.pay_currencies_all_placeholder', '全部币种') : (editingFx?.capable || []).join(' / ')}
                  options={((editingId === 'artsapi_pay' && artsConfig?.currencies?.length ? artsConfig.currencies : editingFx?.capable) || []).map((code) => ({ value: code, label: code }))}
                />
              </Form.Item>

              <Divider plain>{t('settings.pay_section_recharge_limit', '充值金额限制')}</Divider>
              <Form.Item
                label={t('settings.pay_recharge_limit_enabled_label', '单独限制充值金额')}
                name="recharge_limit_enabled"
                valuePropName="checked"
                extra={editingId === 'allinpay' || editingId === 'lakala'
                  ? t('settings.pay_recharge_limit_sub_extra', '关闭时使用「通用充值设置」的最小/最大金额。开启后，该渠道微信和支付宝子渠道都按下面的金额校验钱包充值。0 表示这一侧不限制。')
                  : t('settings.pay_recharge_limit_single_extra', '关闭时使用「通用充值设置」的最小/最大金额。开启后，只按下面的金额校验该渠道的钱包充值。0 表示这一侧不限制。')}
              >
                <Switch />
              </Form.Item>
              <Row gutter={16} style={{ display: rechargeLimitOn ? undefined : 'none' }}>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={t('settings.pay_min_recharge_label', '最小充值金额')}
                    name="min_recharge_amount"
                    rules={[{
                      validator: async (_, value) => {
                        if (!formDisplay.getFieldValue('recharge_limit_enabled')) return;
                        if (value === undefined || value === null || value === '') {
                          throw new Error(t('settings.min_recharge_amount_required', '请输入最小充值金额'));
                        }
                      },
                    }]}
                  >
                    <InputNumber style={{ width: '100%' }} min={0} step={1} />
                  </Form.Item>
                </Col>
                <Col xs={24} sm={12}>
                  <Form.Item
                    label={t('settings.pay_max_recharge_label', '最大充值金额')}
                    name="max_recharge_amount"
                    rules={[{
                      validator: async (_, value) => {
                        if (!formDisplay.getFieldValue('recharge_limit_enabled')) return;
                        if (value === undefined || value === null || value === '') {
                          throw new Error(t('settings.max_recharge_amount_required', '请输入最大充值金额'));
                        }
                        const min = Number(formDisplay.getFieldValue('min_recharge_amount')) || 0;
                        const max = Number(value) || 0;
                        if (min > 0 && max > 0 && min > max) {
                          throw new Error(t('settings.pay_min_gt_max_error', '最小充值金额不能大于最大充值金额'));
                        }
                      },
                    }]}
                  >
                    <InputNumber style={{ width: '100%' }} min={0} step={1} />
                  </Form.Item>
                </Col>
              </Row>

              <Divider plain>{t('settings.pay_section_fee', '支付手续费')}</Divider>
              <Form.Item
                label={t('settings.pay_fee_enabled_label', '收取手续费')}
                name="fee_enabled"
                valuePropName="checked"
                extra={editingId === 'allinpay' || editingId === 'lakala'
                  ? t('settings.pay_fee_sub_extra', '开启后，该渠道微信和支付宝子渠道的钱包充值都在充值金额之外按百分比加收手续费，到账金额不变，手续费写入充值记录备注。卡券订单不收。')
                  : t('settings.pay_fee_single_extra', '开启后，该渠道的钱包充值在充值金额之外按百分比加收手续费，到账金额不变，手续费写入充值记录备注。卡券订单不收。')}
              >
                <Switch />
              </Form.Item>
              <Form.Item
                label={t('settings.pay_fee_percent_label', '手续费百分比')}
                name="fee_percent"
                style={{ display: feeOn ? undefined : 'none' }}
                extra={t('settings.pay_fee_percent_extra', '按充值金额计算，向上取整到分。例如 3 表示充值 100 需支付 103。')}
                rules={[{
                  validator: async (_, value) => {
                    if (!formDisplay.getFieldValue('fee_enabled')) return;
                    const n = Number(value);
                    if (!(n > 0 && n <= 50)) {
                      throw new Error(t('settings.pay_fee_percent_range_error', '手续费百分比须大于 0 且不超过 50'));
                    }
                  },
                }]}
              >
                <InputNumber style={{ width: '100%' }} min={0} max={50} step={0.1} precision={2} addonAfter="%" />
              </Form.Item>
            </Form>

            <Form form={formGateway} layout="vertical" autoComplete="off" disabled={savingArtsPay}>
              <Divider plain>{t('settings.pay_section_gateway', '网关参数')}</Divider>
              {renderGatewayFields()}
            </Form>

            <Space style={{ marginTop: 8, marginBottom: 8 }}>
              <Button type="primary" loading={savingDrawer} onClick={onSaveDrawer}>
                {t('settings.pay_save_config_btn', '保存配置')}
              </Button>
              <Button onClick={closeEditor} disabled={savingArtsPay}>
                {t('common.cancel', '取消')}
              </Button>
            </Space>
          </div>
        </div>
      )}

      {/* 添加 / 编辑开票主体与销方资质 Modal */}
      <Modal
        title={
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <BankOutlined style={{ color: '#1677ff' }} />
            <span>
              {editingSeller
                ? (isChinaMode ? t('settings.pay_edit_seller_china_title', '编辑开票主体与销方资质') : t('settings.pay_edit_seller_title', '编辑开票主体'))
                : t('settings.pay_add_seller_btn', '添加开票主体')}
            </span>
          </div>
        }
        open={sellerModalOpen}
        onCancel={() => setSellerModalOpen(false)}
        onOk={handleSaveSellerModal}
        confirmLoading={savingSellerModal}
        okText={t('common.ok')}
        cancelText={t('common.cancel')}
        width={540}
        destroyOnClose
      >
        <Form form={formSeller} layout="vertical" style={{ marginTop: 16 }}>
          <Form.Item
            name="company_name"
            label={t('settings.pay_seller_company_name_label', '开票主体 / 销方公司名称')}
            rules={[{ required: true, message: t('settings.pay_seller_company_name_required', '请输入开票主体公司名称') }]}
          >
            <Input placeholder={isChinaMode ? t('settings.pay_seller_company_name_china_ph', '如：示例科技有限公司') : t('settings.pay_seller_company_name_intl_ph', '如：ACME TECHNOLOGY LIMITED')} />
          </Form.Item>

          <Form.Item
            name="tax_id"
            label={isChinaMode ? t('settings.pay_seller_tax_id_china_label', '纳税人识别号 / 统一社会信用代码') : t('settings.pay_seller_license_intl_label', '营业执照号码')}
            rules={[{ required: true, message: isChinaMode ? t('settings.pay_seller_tax_id_required', '请输入纳税人识别号') : t('settings.pay_seller_license_required', '请输入营业执照号码') }]}
          >
            <Input placeholder={isChinaMode ? t('settings.pay_seller_tax_id_china_ph', '如：91110108MA01XXXXXX') : t('settings.pay_seller_license_intl_ph', '如：No.00000000 或商业登记证号')} />
          </Form.Item>

          <Row gutter={16}>
            <Col xs={24} sm={12}>
              <Form.Item
                name="contact_email"
                label={t('settings.pay_seller_email_label', '联系邮箱')}
                rules={[
                  {
                    type: 'email',
                    message: t('settings.pay_seller_email_invalid', '请输入有效的邮箱地址'),
                    transform: (value) => (value ? value.trim() : value),
                  },
                ]}
              >
                <Input placeholder={t('settings.pay_seller_email_ph', '如：billing@company.com')} allowClear />
              </Form.Item>
            </Col>
            <Col xs={24} sm={12}>
              <Form.Item
                name="company_phone"
                label={t('settings.pay_seller_phone_label', '联系电话')}
              >
                <Input placeholder={t('settings.pay_seller_phone_ph', '如：+1 555-0199 或 010-88888888')} allowClear />
              </Form.Item>
            </Col>
          </Row>

          <Form.Item
            name="company_address"
            label={t('settings.pay_seller_address_label', '公司地址')}
          >
            <Input placeholder={isChinaMode ? t('settings.pay_seller_address_china_ph', '如：北京市海淀区中关村南大街1号') : t('settings.pay_seller_address_intl_ph', '如：100 Innovation Way, Suite 300, San Francisco, CA 94107')} allowClear />
          </Form.Item>

          <Form.Item
            name="company_website"
            label={t('settings.pay_seller_website_label', '网站地址')}
          >
            <Input placeholder={t('settings.pay_seller_website_ph', '如：https://www.example.com')} allowClear />
          </Form.Item>

          {/* 境内模式：核心资质配置属性 */}
          {isChinaMode && (
            <div
              style={{
                padding: '12px 14px',
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
                borderRadius: 6,
                marginBottom: 16,
              }}
            >
              <div style={{ fontWeight: 600, fontSize: 13, marginBottom: 8 }}>
                {t('settings.pay_seller_supported_types_title', '支持的发票类型资质 (至少勾选一项)')}
              </div>
              <Row gutter={[16, 10]}>
                <Col xs={24} sm={12}>
                  <Form.Item name="support_normal" valuePropName="checked" noStyle>
                    <Checkbox>{t('settings.pay_seller_normal_invoice', '增值税普通发票')}</Checkbox>
                  </Form.Item>
                </Col>
                <Col xs={24} sm={12}>
                  <Form.Item name="support_special" valuePropName="checked" noStyle>
                    <Checkbox>{t('settings.pay_seller_special_invoice', '增值税专用发票')}</Checkbox>
                  </Form.Item>
                </Col>
              </Row>
            </div>
          )}

          <Form.Item name="is_default" valuePropName="checked" style={{ marginTop: 8, marginBottom: 0 }}>
            <Checkbox>{t('settings.pay_seller_set_default_checkbox', '设为默认开票主体（系统优先采用此主体进行开票）')}</Checkbox>
          </Form.Item>
        </Form>
      </Modal>
      {totpModal}
    </Card>
  );
};

export default PaymentSettings;
