/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import {
  Table, Tag, Card, Typography, Space, Button, Input,
  Popconfirm, Switch, App, Tooltip, Row, Col, Drawer, Radio, Pagination
} from 'antd';
import { listPagination, useListPager } from '../../components/ListPagination';
import {
  SyncOutlined,
  PlusOutlined,
  DeleteOutlined,
  CopyOutlined,
  EyeOutlined,
  CloseCircleOutlined,
  StopOutlined,
  CheckCircleOutlined,
  RollbackOutlined,
  ArrowLeftOutlined,
  WalletOutlined,
  ClockCircleOutlined,
  SafetyCertificateOutlined,
  TeamOutlined,
  EditOutlined,
  CheckOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLocation, useNavigate } from 'react-router-dom';
import { adminRequest as request } from '../../utils/request';
import useSettingsStore from '../../store/settings';
import { copyToClipboard as copyToClipboardUtil } from '../../utils/clipboard';
import type { Redemption, RedemptionGroup } from '../../types';
import dayjs from 'dayjs';
import { isRedemptionExpired, isRedemptionNotStarted } from '../../utils/quotaPeriod';

const { Title, Text } = Typography;

function isPlaygroundSpaceType(codeType?: string | null): boolean {
  return (codeType || '').trim() === 'playground_space';
}

function isModelVoucherCountType(codeType?: string | null): boolean {
  return (codeType || '').trim() === 'model_voucher_count';
}

function isModelVoucherType(codeType?: string | null): boolean {
  const ct = (codeType || '').trim();
  return ct === 'model_voucher' || ct === 'model_voucher_count';
}

function isRedeemedCode(record: Redemption): boolean {
  return (record.used_count ?? 0) > 0 || (record.is_used ?? 0) !== 0;
}

function isRedeemedBalanceCode(record: Redemption): boolean {
  const codeType = (record.code_type || '').trim();
  const balance = codeType === '' || codeType === 'balance';
  return balance && isRedeemedCode(record);
}

function isRedeemedSpaceCode(record: Redemption): boolean {
  return isPlaygroundSpaceType(record.code_type) && isRedeemedCode(record);
}

function isRedeemedVoucherCode(record: Redemption): boolean {
  return isModelVoucherType(record.code_type) && isRedeemedCode(record);
}

function hasOpenUses(record: Redemption): boolean {
  if (record.status === -2) return false;
  const people = record.redeemers || [];
  if (!people.length) return isRedeemedCode(record);
  return people.some((p) => {
    const uses = p.uses || [];
    if (!uses.length) return true;
    return uses.some((u) => (u.refunded ?? 0) === 0);
  });
}

function eligibilitySummary(
  record: {
    condition_match?: number;
    cond_min_balance?: number;
    cond_month_spend?: number;
    cond_total_spend?: number;
    cond_month_recharge?: number;
    cond_total_recharge?: number;
  },
  currencySymbol: string,
  t: (key: string, opts?: any) => string,
) {
  const items = [
    [record.cond_min_balance, t('redemptions.cond_min_balance')],
    [record.cond_month_spend, t('redemptions.cond_month_spend')],
    [record.cond_total_spend, t('redemptions.cond_total_spend')],
    [record.cond_month_recharge, t('redemptions.cond_month_recharge')],
    [record.cond_total_recharge, t('redemptions.cond_total_recharge')],
  ].filter((item) => Number(item[0]) > 0);
  if (!items.length) return '';
  const mode = record.condition_match === 1
    ? t('redemptions.cond_match_any')
    : t('redemptions.cond_match_all');
  const body = items.map(([amount, label]) => `${label} ≥ ${currencySymbol}${Number(amount)}`).join('; ');
  return `${mode}: ${body}`;
}

function formatRedemptionAmount(amount: number, codeType: string | undefined, currencySymbol: string, timesUnit = '次') {
  if (isPlaygroundSpaceType(codeType)) return `${Math.round(Number(amount) || 0)} MB`;
  if (isModelVoucherCountType(codeType)) return `${Math.round(Number(amount) || 0)} ${timesUnit}`;
  const num = Number(amount) || 0;
  const formatted = num.toFixed(6).replace(/(\.\d{2,}?)0+$/, '$1');
  return `${currencySymbol}${formatted}`;
}

type ModelInfo = {
  mid?: string | null;
  name?: string | null;
  model_id?: string | null;
  remark?: string | null;
};

const Redemptions: React.FC = () => {
  const { t } = useTranslation();
  const { message: msgApi } = App.useApp();
  const navigate = useNavigate();
  const location = useLocation();
  const { settings, updateStoreSettings, fetchSettings } = useSettingsStore();
  const currencySymbol = settings?.currency?.currency_symbol || '$';
  const quotaTz = settings?.site?.default_timezone || 'Asia/Shanghai';
  
  // Group states
  const [groups, setGroups] = useState<RedemptionGroup[]>([]);
  const [modelMap, setModelMap] = useState<Record<string, ModelInfo>>({});
  const [loading, setLoading] = useState(true);
  const { page: currentPage, pageSize, setPage: setCurrentPage, setPageSize } = useListPager();
  const [total, setTotal] = useState(0);

  // Drawer states
  const [drawerVisible, setDrawerVisible] = useState(false);
  const [selectedGroup, setSelectedGroup] = useState<string | null>(null);
  const [selectedGroupInfo, setSelectedGroupInfo] = useState<RedemptionGroup | null>(null);
  const [drawerCodes, setDrawerCodes] = useState<Redemption[]>([]);
  const [drawerLoading, setDrawerLoading] = useState(false);
  const { page: drawerCurrentPage, pageSize: drawerPageSize, setPage: setDrawerCurrentPage, setPageSize: setDrawerPageSize } = useListPager();
  const [drawerTotal, setDrawerTotal] = useState(0);
  const [codeKeyword, setCodeKeyword] = useState('');
  const codeKeywordRef = React.useRef('');

  // Redeeming logs inspector drawer for multi-use codes
  const [activeCodeLogs, setActiveCodeLogs] = useState<Redemption | null>(null);
  const activeCodeLogsRef = React.useRef<Redemption | null>(null);
  const [logSearchText, setLogSearchText] = useState('');
  const [logFilterStatus, setLogFilterStatus] = useState<'all' | 'open' | 'refunded'>('all');
  const [logDrawerPage, setLogDrawerPage] = useState(1);

  const [toggleLoading, setToggleLoading] = useState(false);
  const [enabled, setEnabled] = useState(false);
  const [searchKeyword, setSearchKeyword] = useState('');
  const [codeTypeFilter, setCodeTypeFilter] = useState<string | null>(null);
  const codeTypeFilterRef = React.useRef<string | null>(null);
  codeTypeFilterRef.current = codeTypeFilter;
  const fetchGroups = async (
    page = currentPage,
    size = pageSize,
    search = searchKeyword,
    typeFilter: string | null = codeTypeFilterRef.current,
  ) => {
    setLoading(true);
    try {
      const queryParam = search.trim() ? `&name=${encodeURIComponent(search.trim())}` : '';
      const typeParam = typeFilter ? `&code_type=${encodeURIComponent(typeFilter)}` : '';
      const resp = await (request.get(`/redemptions/groups?page=${page}&page_size=${size}${queryParam}${typeParam}`) as unknown as Promise<{ data: RedemptionGroup[], total: number }>);
      setGroups(resp.data);
      setTotal(resp.total);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  const handleSearch = (keyword: string) => {
    setSearchKeyword(keyword);
    setCurrentPage(1);
    fetchGroups(1, pageSize, keyword, codeTypeFilterRef.current);
  };

  const fetchDrawerCodes = async (
    name: string,
    page = drawerCurrentPage,
    size = drawerPageSize,
    code = codeKeywordRef.current,
  ) => {
    setDrawerLoading(true);
    try {
      const codeParam = code.trim() ? `&code=${encodeURIComponent(code.trim())}` : '';
      const resp = await (request.get(`/redemptions?name=${encodeURIComponent(name)}&page=${page}&page_size=${size}${codeParam}`) as unknown as Promise<{ data: Redemption[], total: number }>);
      setDrawerCodes(resp.data);
      setDrawerTotal(resp.total);
      return resp.data;
    } catch (e) {
      console.error(e);
      return [];
    } finally {
      setDrawerLoading(false);
    }
  };

  const openDrawer = (group: RedemptionGroup) => {
    codeKeywordRef.current = '';
    setCodeKeyword('');
    setSelectedGroup(group.name);
    setSelectedGroupInfo(group);
    setDrawerVisible(true);
    setDrawerCurrentPage(1);
    fetchDrawerCodes(group.name, 1, drawerPageSize, '');
  };

  const closeDrawer = () => {
    codeKeywordRef.current = '';
    setCodeKeyword('');
    setDrawerVisible(false);
    setSelectedGroup(null);
    setSelectedGroupInfo(null);
    setDrawerCodes([]);
    setActiveCodeLogs(null);
    activeCodeLogsRef.current = null;
  };

  const loadFeatureFlag = async () => {
    try {
      const res = await (request.get('/settings/full') as any);
      const on = !!res?.marketing?.enable_redemption;
      setEnabled(on);
      if (res) {
        updateStoreSettings({
          ...(settings || {}),
          ...res,
        } as any);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleToggleRedemption = async (checked: boolean) => {
    setToggleLoading(true);
    try {
      const res = await (request.post('/settings', {
        marketing: { enable_redemption: checked },
      }) as any);
      setEnabled(checked);
      updateStoreSettings(res);
      await fetchSettings(true);
      msgApi.success(
        checked
          ? t('redemptions.enabled_msg')
          : t('redemptions.disabled_msg'),
      );
    } catch (e) {
      console.error(e);
    } finally {
      setToggleLoading(false);
    }
  };

  const copyToClipboard = async (text: string) => {
    const ok = await copyToClipboardUtil(text);
    if (ok) {
      msgApi.success(t('common.copied'));
    } else {
      msgApi.error(t('redemptions.copy_failed_manual'));
    }
  };

  const [editingRemarkGroup, setEditingRemarkGroup] = useState<string | null>(null);
  const [editingRemarkDraft, setEditingRemarkDraft] = useState('');
  const [savingRemarkGroup, setSavingRemarkGroup] = useState<string | null>(null);

  const startEditRemark = (groupName: string, currentRemark?: string) => {
    setEditingRemarkGroup(groupName);
    setEditingRemarkDraft(currentRemark || '');
  };

  const cancelEditRemark = () => {
    setEditingRemarkGroup(null);
    setEditingRemarkDraft('');
  };

  const handleSaveGroupRemark = async (groupName: string, rawRemark?: string) => {
    if (savingRemarkGroup === groupName) return;
    const nextRemark = (rawRemark ?? editingRemarkDraft).trim();
    const existingGroup = groups.find((g) => g.name === groupName) || (selectedGroupInfo?.name === groupName ? selectedGroupInfo : undefined);
    if (existingGroup && (existingGroup.remark || '').trim() === nextRemark) {
      setEditingRemarkGroup(null);
      return;
    }
    setSavingRemarkGroup(groupName);
    try {
      const resp = await (request.put('/redemptions/groups/remark', {
        name: groupName,
        remark: nextRemark,
      }) as unknown as Promise<{ success?: boolean; remark?: string }>);
      const saved = resp?.remark ?? nextRemark;
      setGroups((prev) => prev.map((g) => (g.name === groupName ? { ...g, remark: saved } : g)));
      setSelectedGroupInfo((prev) => (prev && prev.name === groupName ? { ...prev, remark: saved } : prev));
      setDrawerCodes((prev) => prev.map((c) => (c.name === groupName ? { ...c, remark: saved } : c)));
      setEditingRemarkGroup(null);
      msgApi.success(t('redemptions.remark_updated'));
    } catch (e) {
      console.error(e);
    } finally {
      setSavingRemarkGroup(null);
    }
  };

  const handleCopyPageCodes = async (withSlogan = false) => {
    if (!drawerCodes.length) {
      msgApi.warning(t('redemptions.no_codes_to_copy'));
      return;
    }
    const slogan = (selectedGroupInfo?.description || drawerCodes[0]?.description || '').trim();
    const codesText = drawerCodes.map((c) => c.code).join('\n');
    const text = withSlogan && slogan ? `${slogan}\n${codesText}` : codesText;
    const ok = await copyToClipboardUtil(text);
    if (ok) {
      msgApi.success(
        withSlogan && slogan
          ? t('redemptions.copied_page_with_slogan', { count: drawerCodes.length })
          : t('redemptions.copied_page_codes', { count: drawerCodes.length }),
      );
    } else {
      msgApi.error(t('redemptions.copy_failed_manual'));
    }
  };

  const handleDeleteGroup = async (name: string) => {
    try {
      await request.delete(`/redemptions/groups?name=${encodeURIComponent(name)}`);
      msgApi.success(t('common.success'));
      fetchGroups(currentPage, pageSize, searchKeyword);
    } catch (e) {
      console.error(e);
    }
  };

  const handleDeleteSingle = async (id: number) => {
    try {
      await request.delete(`/redemptions/${id}`);
      msgApi.success(t('common.success'));
      if (selectedGroup) {
        fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize);
        fetchGroups(currentPage, pageSize, searchKeyword); // Update group stats quietly
      }
      if (activeCodeLogsRef.current?.id === id) {
        setActiveCodeLogs(null);
        activeCodeLogsRef.current = null;
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleUpdateStatus = async (id: number, status: number) => {
    try {
      await request.put(`/redemptions/${id}/status`, { status });
      msgApi.success(t('common.success'));
      if (selectedGroup) {
        const fresh = await fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize);
        if (fresh && activeCodeLogsRef.current?.id === id) {
          const next = fresh.find((c) => c.id === id);
          if (next) {
            setActiveCodeLogs(next);
            activeCodeLogsRef.current = next;
          }
        }
        fetchGroups(currentPage, pageSize, searchKeyword);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleRefundBalance = async (
    id: number,
    scope?: { user_id?: string; log_id?: number },
    successText?: string,
  ) => {
    try {
      const body = scope?.log_id
        ? { log_id: scope.log_id }
        : scope?.user_id
          ? { user_id: scope.user_id }
          : undefined;
      await request.post(`/redemptions/${id}/refund-balance`, body);
      msgApi.success(successText || t('redemptions.refund_balance_success'));
      if (selectedGroup) {
        const fresh = await fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize);
        if (fresh && activeCodeLogsRef.current) {
          const next = fresh.find((c) => c.id === activeCodeLogsRef.current?.id);
          if (next) {
            setActiveCodeLogs(next);
            activeCodeLogsRef.current = next;
          }
        }
        fetchGroups(currentPage, pageSize, searchKeyword);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleRevokeSpace = async (
    id: number,
    scope?: { user_id?: string; log_id?: number },
    successText?: string,
  ) => {
    try {
      const body = scope?.log_id
        ? { log_id: scope.log_id }
        : scope?.user_id
          ? { user_id: scope.user_id }
          : undefined;
      await request.post(`/redemptions/${id}/revoke-space`, body);
      msgApi.success(successText || t('redemptions.revoke_space_success'));
      if (selectedGroup) {
        const fresh = await fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize);
        if (fresh && activeCodeLogsRef.current) {
          const next = fresh.find((c) => c.id === activeCodeLogsRef.current?.id);
          if (next) {
            setActiveCodeLogs(next);
            activeCodeLogsRef.current = next;
          }
        }
        fetchGroups(currentPage, pageSize, searchKeyword);
      }
    } catch (e) {
      console.error(e);
    }
  };

  const handleRevokeVoucher = async (
    id: number,
    scope?: { user_id?: string; log_id?: number },
    successText?: string,
  ) => {
    try {
      const body = scope?.log_id
        ? { log_id: scope.log_id }
        : scope?.user_id
          ? { user_id: scope.user_id }
          : undefined;
      await request.post(`/redemptions/${id}/revoke-voucher`, body);
      msgApi.success(successText || t('redemptions.revoke_voucher_success'));
      if (selectedGroup) {
        const fresh = await fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize);
        if (fresh && activeCodeLogsRef.current) {
          const next = fresh.find((c) => c.id === activeCodeLogsRef.current?.id);
          if (next) {
            setActiveCodeLogs(next);
            activeCodeLogsRef.current = next;
          }
        }
        fetchGroups(currentPage, pageSize, searchKeyword);
      }
    } catch (e) {
      console.error(e);
    }
  };


  const loadModels = async () => {
    try {
      const res = await (request.get('/models') as unknown as Promise<{ data?: ModelInfo[] }>);
      const map: Record<string, ModelInfo> = {};
      (res?.data || []).forEach((item) => {
        const mid = (item.mid || '').trim();
        const modelId = (item.model_id || '').trim();
        if (mid && !map[mid]) map[mid] = item;
        if (modelId && !map[modelId]) map[modelId] = item;
      });
      setModelMap(map);
    } catch (e) {
      console.error(e);
    }
  };

  useEffect(() => {
    fetchGroups(1, pageSize);
    loadFeatureFlag();
    loadModels();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const formatExpiryGroup = (expires_at?: string | null) => {
    if (!expires_at) {
      return <Tag color="blue">{t('redemptions.permanent')}</Tag>;
    }
    const expired = isRedemptionExpired(expires_at, quotaTz);
    const dateLabel = dayjs(expires_at).tz(quotaTz).format('YYYY-MM-DD HH:mm');
    return (
      <Tag color={expired ? 'error' : 'processing'}>
        {dateLabel}
        {expired ? t('redemptions.expired_suffix') : ''}
      </Tag>
    );
  };

  const formatValidity = (starts_at?: string | null, expires_at?: string | null) => {
    const expiry = formatExpiryGroup(expires_at);
    if (!starts_at) return expiry;
    const pending = isRedemptionNotStarted(starts_at, quotaTz);
    const label = dayjs(starts_at).tz(quotaTz).format('YYYY-MM-DD HH:mm');
    return (
      <Space vertical size={2}>
        <Tag color={pending ? 'warning' : 'default'}>
          {label}{t('redemptions.starts_from_suffix')}
          {pending ? t('redemptions.pending_suffix') : ''}
        </Tag>
        {expiry}
      </Space>
    );
  };

  const limitText = (value?: number) => {
    if (value === undefined || value === -1 || value === 0) return t('redemptions.unlimited');
    return String(value);
  };

  const parseModelIds = (raw?: string) => {
    if (!raw) return [] as string[];
    try {
      const parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed.map((item) => String(item)).filter(Boolean) : [];
    } catch {
      return [];
    }
  };

  const parseModelDiscountMap = (raw?: string): Record<string, number> => {
    if (!raw) return {};
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        const out: Record<string, number> = {};
        Object.entries(parsed).forEach(([k, v]) => {
          const num = Number(v);
          if (k && Number.isFinite(num) && num > 0 && num <= 1) {
            out[k] = num;
          }
        });
        return out;
      }
      return {};
    } catch {
      return {};
    }
  };

  const parseModelCountMap = (raw?: string): Record<string, number> => {
    if (!raw) return {};
    try {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
        const out: Record<string, number> = {};
        Object.entries(parsed).forEach(([k, v]) => {
          const num = Math.trunc(Number(v));
          if (k && Number.isFinite(num) && num >= 1) {
            out[k] = num;
          }
        });
        return out;
      }
      return {};
    } catch {
      return {};
    }
  };

  const formatVoucherDiscountLabel = (d?: number | null) => {
    const num = Number(d);
    if (!Number.isFinite(num) || num <= 0 || num >= 1) return '';
    const zhe = Number((num * 10).toFixed(2));
    return t('redemptions.zhe_unit', { val: zhe, pct: Number((num * 100).toFixed(1)) });
  };

  const renderModelTooltipContent = (
    modelKeys: string[],
    discMap: Record<string, number> = {},
    countMap: Record<string, number> = {},
    totalUnlimited?: number,
  ) => (
    <div style={{ maxHeight: 320, overflowY: 'auto', fontSize: 12, lineHeight: 1.5, minWidth: 260 }}>
      <div style={{ fontWeight: 600, marginBottom: 6, borderBottom: '1px solid rgba(255,255,255,0.16)', paddingBottom: 4 }}>
        {t('redemptions.allowed_models_count', { count: modelKeys.length })}
        {totalUnlimited === 1 ? ` · ${t('redemptions.total_unlimited_short', { defaultValue: '不限总次数（按模型独立限次）' })}` : ''}
      </div>
      {modelKeys.map((rawKey) => {
        const info = modelMap[rawKey];
        const mid = info?.mid || rawKey;
        const name = info?.name || '-';
        const modelId = info?.model_id || rawKey;
        const remark = info?.remark?.trim() || t('redemptions.no_remark');
        const mDisc = formatVoucherDiscountLabel(discMap[rawKey]);
        const mCount = countMap[rawKey];
        return (
          <div
            key={rawKey}
            style={{
              padding: '4px 0',
              borderBottom: '1px dashed rgba(255,255,255,0.12)',
            }}
          >
            <div>
              <span style={{ opacity: 0.72 }}>{t('redemptions.model_mid_label')}</span>
              <span style={{ fontFamily: 'monospace' }}>{mid}</span>
            </div>
            <div>
              <span style={{ opacity: 0.72 }}>{t('redemptions.model_name_label')}</span>
              <span>{name}</span>
            </div>
            <div>
              <span style={{ opacity: 0.72 }}>{t('redemptions.model_id_label')}</span>
              <span style={{ fontFamily: 'monospace' }}>{modelId}</span>
            </div>
            <div>
              <span style={{ opacity: 0.72 }}>{t('redemptions.model_remark_label')}</span>
              <span>{remark}</span>
            </div>
            {mDisc && (
              <div>
                <span style={{ opacity: 0.72 }}>{t('redemptions.exclusive_discount_label')}</span>
                <span>{mDisc}</span>
              </div>
            )}
            {mCount && mCount > 0 ? (
              <div>
                <span style={{ opacity: 0.72 }}>{t('redemptions.exclusive_count_label', { defaultValue: '独立次数上限：' })}</span>
                <span>{mCount} {t('redemptions.times_unit')}</span>
              </div>
            ) : null}
          </div>
        );
      })}
    </div>
  );

  const groupColumns = [
    {
      title: t('redemptions.col_activity_id'),
      dataIndex: 'activity_id',
      key: 'activity_id',
      width: 190,
      render: (id: string | undefined, record: RedemptionGroup) => {
        const isEditing = editingRemarkGroup === record.name;
        const isSaving = savingRemarkGroup === record.name;
        const remarkText = (record.remark || '').trim();
        return (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
            <div>
              {id ? <Text code>{id}</Text> : <Text type="secondary">-</Text>}
            </div>
            {isEditing ? (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
                <Input
                  size="small"
                  value={editingRemarkDraft}
                  maxLength={500}
                  disabled={isSaving}
                  autoFocus
                  placeholder={t('redemptions.remark_input_placeholder')}
                  onChange={(e) => setEditingRemarkDraft(e.target.value)}
                  onPressEnter={() => handleSaveGroupRemark(record.name)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      e.stopPropagation();
                      cancelEditRemark();
                    }
                  }}
                  style={{ width: 140, fontSize: 12 }}
                />
                <Tooltip title={t('redemptions.save_remark')}>
                  <Button
                    type="text"
                    size="small"
                    loading={isSaving}
                    icon={<CheckOutlined style={{ fontSize: 12, color: 'var(--ant-color-primary)' }} />}
                    onClick={() => handleSaveGroupRemark(record.name)}
                    style={{ width: 22, height: 22, padding: 0 }}
                  />
                </Tooltip>
                <Tooltip title={t('common.cancel')}>
                  <Button
                    type="text"
                    size="small"
                    disabled={isSaving}
                    icon={<CloseCircleOutlined style={{ fontSize: 12, color: 'var(--ant-color-text-tertiary)' }} />}
                    onClick={cancelEditRemark}
                    style={{ width: 22, height: 22, padding: 0 }}
                  />
                </Tooltip>
              </div>
            ) : (
              <Tooltip
                title={
                  remarkText
                    ? t('redemptions.admin_remark_click_edit', { remark: remarkText })
                    : t('redemptions.admin_remark_click_add')
                }
              >
                <div
                  role="button"
                  tabIndex={0}
                  onClick={() => startEditRemark(record.name, record.remark)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      startEditRemark(record.name, record.remark);
                    }
                  }}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: 4,
                    maxWidth: 175,
                    cursor: 'pointer',
                    fontSize: 12,
                    lineHeight: 1.35,
                    color: remarkText ? 'var(--ant-color-text-secondary)' : 'var(--ant-color-text-quaternary)',
                  }}
                >
                  <span
                    style={{
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {remarkText || t('redemptions.add_remark')}
                  </span>
                  <EditOutlined style={{ fontSize: 11, flexShrink: 0, opacity: 0.75 }} />
                </div>
              </Tooltip>
            )}
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_type'),
      dataIndex: 'code_type',
      key: 'code_type',
      width: 132,
      filters: [
        { text: t('redemptions.filter_all'), value: 'all' },
        { text: t('redemptions.type_balance'), value: 'balance' },
        { text: t('redemptions.type_model_voucher'), value: 'model_voucher' },
        { text: t('redemptions.type_model_voucher_count'), value: 'model_voucher_count' },
        { text: t('redemptions.type_creative_space'), value: 'playground_space' },
      ],
      filterMultiple: false,
      filteredValue: [codeTypeFilter || 'all'],
      filtered: !!codeTypeFilter,
      onFilter: (value: unknown, record: RedemptionGroup) => {
        if (value === 'all') return true;
        const ct = record.code_type || 'balance';
        return ct === value;
      },
      render: (type?: string) => isPlaygroundSpaceType(type)
        ? <Tag color="cyan">{t('redemptions.type_creative_space')}</Tag>
        : type === 'model_voucher_count'
          ? <Tag color="magenta">{t('redemptions.type_model_voucher_count')}</Tag>
          : type === 'model_voucher'
            ? <Tag color="purple">{t('redemptions.type_model_voucher')}</Tag>
            : <Tag color="blue">{t('redemptions.type_balance')}</Tag>,
    },
    {
      title: t('redemptions.col_activity_name'),
      dataIndex: 'name',
      key: 'name',
      render: (name: string, record: RedemptionGroup) => {
        const slogan = (record.description || '').trim();
        return (
          <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: 2 }}>
            <Button
              type="link"
              style={{ padding: 0, height: 'auto', fontWeight: 600 }}
              onClick={() => openDrawer(record)}
            >
              {name}
            </Button>
            {slogan ? (
              <Tooltip title={slogan}>
                <Text
                  type="secondary"
                  style={{
                    fontSize: 12,
                    maxWidth: 260,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {slogan}
                </Text>
              </Tooltip>
            ) : null}
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_total_codes'),
      key: 'total_count',
      render: (_: unknown, record: RedemptionGroup) => (
        <Space size={8} align="center" style={{ whiteSpace: 'nowrap' }}>
          <Tag color="geekblue">{record.total_count}</Tag>
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('redemptions.redeemed_label')}: <Text strong>{record.total_used_count ?? 0}</Text>
          </Text>
        </Space>
      ),
    },
    {
      title: t('redemptions.col_total_quota'),
      dataIndex: 'total_quota',
      key: 'total_quota',
      render: (q: number, record: RedemptionGroup) => {
        const isVoucher = isModelVoucherType(record.code_type);
        const isVoucherCount = isModelVoucherCountType(record.code_type);
        const isBalance = !isPlaygroundSpaceType(record.code_type) && !isVoucher;
        const sysQ = Number(q) || 0;
        const giftQ = isBalance ? (Number(record.total_gift_quota) || 0) : 0;
        const totalQ = sysQ + giftQ;
        const worthQ = isVoucher && !isVoucherCount ? (Number(record.total_worth_quota) || 0) : 0;
        const discLabel = isVoucher && !isVoucherCount ? formatVoucherDiscountLabel(record.voucher_discount) : '';
        const discMap = isVoucher && !isVoucherCount ? parseModelDiscountMap(record.model_discounts) : {};
        const overrideCount = isVoucher && !isVoucherCount ? Object.keys(discMap).length : 0;
        const countMap = isVoucherCount ? parseModelCountMap(record.model_counts) : {};
        const countLimitCount = isVoucherCount ? Object.keys(countMap).length : 0;
        const voucherModels = isVoucher ? parseModelIds(record.allowed_models) : [];
        return (
          <div style={{ lineHeight: 1.35 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
              <Text strong>{formatRedemptionAmount(totalQ, record.code_type, currencySymbol, t('redemptions.times_unit'))}</Text>
              {isVoucherCount && record.total_unlimited === 1 && (
                <Tag color="gold" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                  {t('redemptions.total_unlimited_tag', { defaultValue: '不限总次数' })}
                </Tag>
              )}
              {isVoucher && voucherModels.length > 0 && (
                <Tooltip title={renderModelTooltipContent(voucherModels, discMap, countMap, record.total_unlimited)}>
                  <Tag color="cyan" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px', cursor: 'help' }}>
                    {t('redemptions.limit_models_tag', { count: voucherModels.length })}
                  </Tag>
                </Tooltip>
              )}
              {isVoucherCount && voucherModels.length === 0 && (
                <Tag color="purple" style={{ margin: 0, fontSize: 10, lineHeight: '16px', padding: '0 4px' }}>
                  {t('redemptions.all_site_models_tag')}
                </Tag>
              )}
            </div>
            {giftQ > 0 && (
              <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)' }}>
                {sysQ > 0
                  ? t('redemptions.sys_gift_split', {
                    sys: formatRedemptionAmount(sysQ, record.code_type, currencySymbol),
                    gift: formatRedemptionAmount(giftQ, record.code_type, currencySymbol),
                  })
                  : t('redemptions.gift_balance_only')}
              </div>
            )}
            {isVoucher && (worthQ > 0 || discLabel || overrideCount > 0 || countLimitCount > 0) && (
              <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)' }}>
                {[
                  worthQ > 0 ? t('redemptions.worth_prefix', { amount: formatRedemptionAmount(worthQ, record.code_type, currencySymbol) }) : '',
                  discLabel ? t('redemptions.disc_prefix', { disc: discLabel }) : '',
                  overrideCount > 0 ? t('redemptions.custom_models_price', { count: overrideCount }) : '',
                  countLimitCount > 0 ? t('redemptions.custom_models_count_limit', { count: countLimitCount, defaultValue: `${countLimitCount} 个模型独立限次` }) : '',
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </div>
            )}
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_rule'),
      key: 'rule',
      render: (_: unknown, record: RedemptionGroup) => {
        const max = record.max_uses ?? 1;
        const activityLimit = record.per_user_activity_limit ?? -1;
        const maxText = max === -1 || max === 0
          ? t('redemptions.infinite_short')
          : max;
        const activityText = activityLimit === -1 || activityLimit === 0
          ? t('redemptions.unlimited')
          : activityLimit;
        return (
          <div style={{ fontSize: '12px', color: 'var(--ant-color-text-secondary)', lineHeight: '1.5' }}>
            <div>{t('redemptions.per_code_label')} <Text strong>{maxText}</Text></div>
            <div>{t('redemptions.per_user_label')} <Text strong>{activityText}</Text></div>
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_validity'),
      key: 'expires_at',
      render: (_: unknown, record: RedemptionGroup) => formatValidity(record.starts_at, record.expires_at),
    },
    {
      title: t('redemptions.created_at'),
      dataIndex: 'created_at',
      key: 'created_at',
      render: (dt: string) => dayjs(dt).format('YYYY-MM-DD HH:mm'),
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: unknown, record: RedemptionGroup) => (
        <Space>
          <Tooltip title={t('redemptions.view_details')}>
            <Button 
              icon={<EyeOutlined />} 
              size="small" 
              onClick={() => openDrawer(record)} 
            />
          </Tooltip>
          <Popconfirm title={t('redemptions.confirm_delete_group', { name: record.name })} onConfirm={() => handleDeleteGroup(record.name)}>
            <Button icon={<DeleteOutlined />} danger size="small" />
          </Popconfirm>
        </Space>
      ),
    },
  ];

  const drawerColumns = [
    {
      title: t('redemptions.code'),
      dataIndex: 'code',
      key: 'code',
      render: (code: string, record: Redemption) => {
        const slogan = (record.description || selectedGroupInfo?.description || '').trim();
        return (
          <Space size={6}>
            <Text
              style={{
                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                fontSize: 13,
                fontWeight: 500,
                padding: '2px 8px',
                borderRadius: 4,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
                letterSpacing: '0.04em',
              }}
            >
              {code}
            </Text>
            <Tooltip title={t('redemptions.copy_code')}>
              <Button
                type="text"
                icon={<CopyOutlined style={{ fontSize: 13 }} />}
                size="small"
                onClick={() => copyToClipboard(code)}
              />
            </Tooltip>
            {slogan ? (
              <Tooltip title={t('redemptions.copy_with_slogan')}>
                <Button
                  type="text"
                  size="small"
                  style={{ fontSize: 12, padding: '0 4px' }}
                  onClick={() => copyToClipboard(`${slogan}\n${t('redemptions.code_prefix')}${code}`)}
                >
                  {t('redemptions.with_slogan_short')}
                </Button>
              </Tooltip>
            ) : null}
          </Space>
        );
      },
    },
    {
      title: t('redemptions.quota'),
      dataIndex: 'quota',
      key: 'quota',
      render: (q: number, record: Redemption) => {
        const isVoucher = isModelVoucherType(record.code_type);
        const isVoucherCount = isModelVoucherCountType(record.code_type);
        const isBalance = !isPlaygroundSpaceType(record.code_type) && !isVoucher;
        const sysQ = Number(q) || 0;
        const giftQ = isBalance ? (Number(record.gift_quota) || 0) : 0;
        const totalQ = sysQ + giftQ;
        const worthQ = isVoucher && !isVoucherCount ? (Number(record.worth_quota) || 0) : 0;
        const discLabel = isVoucher && !isVoucherCount ? formatVoucherDiscountLabel(record.voucher_discount) : '';
        const countMap = isVoucherCount ? parseModelCountMap(record.model_counts) : {};
        const countLimitCount = isVoucherCount ? Object.keys(countMap).length : 0;
        return (
          <div style={{ lineHeight: 1.35 }}>
            <Text strong style={{ fontFamily: 'ui-monospace, monospace', fontSize: 13 }}>
              {formatRedemptionAmount(totalQ, record.code_type, currencySymbol, t('redemptions.times_unit'))}
            </Text>
            {giftQ > 0 && (
              <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)' }}>
                {sysQ > 0
                  ? t('redemptions.sys_gift_split', {
                      sys: formatRedemptionAmount(sysQ, record.code_type, currencySymbol),
                      gift: formatRedemptionAmount(giftQ, record.code_type, currencySymbol),
                    })
                  : t('redemptions.gift_balance_only')}
              </div>
            )}
            {isVoucher && (worthQ > 0 || discLabel || record.total_unlimited === 1 || countLimitCount > 0) && (
              <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)' }}>
                {[
                  worthQ > 0 ? t('redemptions.worth_prefix', { amount: formatRedemptionAmount(worthQ, record.code_type, currencySymbol) }) : '',
                  discLabel ? t('redemptions.disc_prefix', { disc: discLabel }) : '',
                  record.total_unlimited === 1 ? t('redemptions.total_unlimited_tag', { defaultValue: '不限总次数' }) : '',
                  countLimitCount > 0 ? t('redemptions.custom_models_count_limit', { count: countLimitCount, defaultValue: `${countLimitCount} 个模型独立限次` }) : '',
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </div>
            )}
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_allowed_uses'),
      key: 'max_uses',
      render: (_: unknown, record: Redemption) => {
        const max = record.max_uses;
        const isUnlimited = max === undefined || max === -1 || max === 0;
        const used = record.used_count ?? (record.is_used ? 1 : 0);
        const maxDisplay = isUnlimited ? t('redemptions.unlimited_short') : max;
        return (
          <Tooltip title={t('redemptions.allowed_uses_tooltip', { max: isUnlimited ? t('redemptions.unlimited') : t('redemptions.times_count', { count: max }), used })}>
            <Text
              strong
              style={{
                fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
                fontSize: 13,
                letterSpacing: '0.02em',
              }}
            >
              {maxDisplay}/{used}
            </Text>
          </Tooltip>
        );
      },
    },
    {
      title: t('redemptions.col_used_by'),
      key: 'used_by',
      render: (_: unknown, record: Redemption) => {
        const people = record.redeemers || [];
        if (!people.length) return <Text type="secondary">-</Text>;
        const closed = record.status === -2;

        const totalUses = people.reduce((acc, p) => acc + (p.uses?.length || p.times || 1), 0);
        const totalRefunded = people.reduce(
          (acc, p) => acc + (p.uses ? p.uses.filter((u) => (u.refunded ?? 0) !== 0).length : (closed ? 1 : 0)),
          0,
        );

        // 单人且核销笔数 <= 2：单元格展示精简微卡片，附带查看明细入口
        if (people.length === 1 && totalUses <= 2) {
          const person = people[0];
          const uses = person.uses || [];
          return (
            <div
              style={{
                padding: '6px 10px',
                borderRadius: 6,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
                minWidth: 240,
                maxWidth: 290,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                <Space size={6} style={{ minWidth: 0, overflow: 'hidden' }}>
                  <Text strong style={{ fontSize: 13, whiteSpace: 'nowrap' }}>
                    {person.username || '-'}
                  </Text>
                  <Tag
                    bordered={false}
                    style={{
                      fontSize: 11,
                      padding: '0 5px',
                      margin: 0,
                      lineHeight: '18px',
                      background: 'var(--ant-color-fill-secondary)',
                      color: 'var(--ant-color-text-secondary)',
                      fontFamily: 'ui-monospace, monospace',
                    }}
                  >
                    UID: {person.uid || '-'}
                  </Tag>
                </Space>
                <Tooltip title={t('redemptions.view_redemption_drawer')}>
                  <Button
                    size="small"
                    type="text"
                    icon={<EyeOutlined />}
                    style={{ height: 22, width: 22, color: 'var(--ant-color-text-secondary)' }}
                    onClick={() => {
                      setActiveCodeLogs(record);
                      activeCodeLogsRef.current = record;
                      setLogSearchText('');
                      setLogFilterStatus('all');
                      setLogDrawerPage(1);
                    }}
                  />
                </Tooltip>
              </div>

              {uses.map((use, index) => {
                const returned = closed || (use.refunded ?? 0) !== 0;
                const legacy = use.id <= 0;
                const space = isPlaygroundSpaceType(record.code_type);
                const voucher = isModelVoucherType(record.code_type);
                const balance = !space && !voucher;
                const useSys = Number(use.amount) || 0;
                const useGift = balance ? (Number(use.gift_amount) || 0) : 0;
                const useTotal = useSys + useGift;
                return (
                  <div
                    key={use.id > 0 ? use.id : `legacy-${index}`}
                    style={{
                      display: 'flex',
                      gap: 8,
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      marginTop: 4,
                      paddingTop: 3,
                      borderTop: '1px dashed var(--ant-color-border-secondary)',
                    }}
                  >
                    <Space size={6}>
                      <Text type="secondary" style={{ fontSize: 11, fontFamily: 'ui-monospace, monospace' }}>
                        {use.created_at ? dayjs(use.created_at).format('MM-DD HH:mm') : '-'}
                      </Text>
                      <Text style={{ fontSize: 12, fontFamily: 'ui-monospace, monospace', fontWeight: 500 }}>
                        {formatRedemptionAmount(useTotal, record.code_type, currencySymbol, t('redemptions.times_unit'))}
                      </Text>
                    </Space>
                    {returned ? (
                      <Tag bordered={false} style={{ margin: 0, fontSize: 10, padding: '0 4px', lineHeight: '18px', background: 'var(--ant-color-fill-secondary)' }}>
                        {space
                          ? t('redemptions.status_revoked')
                          : voucher
                            ? t('redemptions.status_voided')
                            : t('redemptions.status_returned')}
                      </Tag>
                    ) : (space || voucher || balance) ? (
                      <Popconfirm
                        placement="topRight"
                        title={space
                          ? (legacy
                            ? t('redemptions.pop_revoke_user_space')
                            : t('redemptions.pop_revoke_this_space'))
                          : voucher
                            ? t('redemptions.pop_void_this_voucher')
                            : (legacy
                              ? t('redemptions.pop_return_user_balance')
                              : t('redemptions.pop_return_this_balance'))}
                        description={(
                          <span style={{ display: 'block', width: 220, whiteSpace: 'normal' }}>
                            {space
                              ? t('redemptions.pop_desc_revoke_this_space')
                              : voucher
                                ? t('redemptions.pop_desc_void_this_voucher')
                                : legacy
                                  ? t('redemptions.pop_desc_return_legacy')
                                  : t('redemptions.pop_desc_return_this_balance')}
                          </span>
                        )}
                        okText={space ? t('redemptions.btn_revoke') : voucher ? t('redemptions.btn_void_voucher') : t('redemptions.btn_return')}
                        cancelText={t('common.cancel')}
                        okButtonProps={{ danger: true }}
                        onConfirm={() => (space ? handleRevokeSpace : voucher ? handleRevokeVoucher : handleRefundBalance)(
                          record.id,
                          legacy ? { user_id: person.user_id } : { log_id: use.id },
                          space
                            ? t('redemptions.msg_revoked_this_space')
                            : voucher
                              ? t('redemptions.msg_voided_this_voucher')
                              : legacy
                                ? t('redemptions.msg_returned_user_balance')
                                : t('redemptions.msg_returned_this_balance'),
                        )}
                      >
                        <Button danger size="small" type="link" style={{ padding: 0, height: 'auto', fontSize: 11 }}>
                          {space
                            ? t('redemptions.btn_revoke_this')
                            : voucher
                              ? t('redemptions.btn_void_voucher')
                              : legacy ? t('redemptions.btn_return_user') : t('redemptions.btn_return_this')}
                        </Button>
                      </Popconfirm>
                    ) : null}
                  </div>
                );
              })}
            </div>
          );
        }

        // 多位用户（>1 人）或单人多次核销（>2 次）：固定紧凑高度胶囊，提供侧边抽屉呼出
        return (
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '6px 12px',
              borderRadius: 6,
              background: 'var(--ant-color-fill-quaternary)',
              border: '1px solid var(--ant-color-border-secondary)',
              minWidth: 260,
              maxWidth: 320,
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0, flex: 1 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'nowrap' }}>
                <TeamOutlined style={{ fontSize: 13, color: 'var(--ant-color-text-secondary)', flexShrink: 0 }} />
                <Text strong style={{ fontSize: 13, whiteSpace: 'nowrap' }}>
                  {t('redemptions.total_users_count', { count: people.length })}
                </Text>
                <Tag
                  bordered={false}
                  style={{
                    margin: 0,
                    padding: '0 5px',
                    fontSize: 11,
                    lineHeight: '18px',
                    background: 'var(--ant-color-fill-secondary)',
                    color: 'var(--ant-color-text-secondary)',
                    fontFamily: 'ui-monospace, monospace',
                  }}
                >
                  {t('redemptions.times_count', { count: totalUses })}
                </Tag>
                {totalRefunded > 0 && (
                  <Tag
                    bordered={false}
                    style={{
                      margin: 0,
                      padding: '0 4px',
                      fontSize: 10,
                      lineHeight: '18px',
                      background: 'var(--ant-color-fill-secondary)',
                      color: 'var(--ant-color-text-tertiary)',
                    }}
                  >
                    {isPlaygroundSpaceType(record.code_type)
                      ? t('redemptions.revoked_short', { count: totalRefunded })
                      : isModelVoucherType(record.code_type)
                        ? t('redemptions.voided_short', { count: totalRefunded })
                        : t('redemptions.returned_short', { count: totalRefunded })}
                  </Tag>
                )}
              </div>
              <div style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                <Text type="secondary" style={{ fontSize: 11 }}>
                  {people.slice(0, 2).map((p) => p.username || p.uid).join(', ')}
                  {people.length > 2 ? t('redemptions.more_users_suffix') : ''}
                </Text>
              </div>
            </div>
            <Button
              size="small"
              type="primary"
              ghost
              style={{
                fontSize: 12,
                height: 26,
                padding: '0 8px',
                borderRadius: 4,
                flexShrink: 0,
              }}
              onClick={() => {
                setActiveCodeLogs(record);
                activeCodeLogsRef.current = record;
                setLogSearchText('');
                setLogFilterStatus('all');
                setLogDrawerPage(1);
              }}
            >
              {t('redemptions.btn_redemption_details')}
            </Button>
          </div>
        );
      },
    },
    {
      title: t('redemptions.col_used_at'),
      key: 'used_at',
      render: (_: unknown, record: Redemption) => {
        let latestTime = record.used_at;
        const people = record.redeemers || [];
        let count = 0;
        for (const p of people) {
          for (const u of (p.uses || [])) {
            count++;
            if (u.created_at) {
              if (!latestTime || dayjs(u.created_at).isAfter(dayjs(latestTime))) {
                latestTime = u.created_at;
              }
            }
          }
        }
        if (!latestTime) return <Text type="secondary">-</Text>;
        return (
          <Space vertical size={0}>
            <Text style={{ fontFamily: 'ui-monospace, monospace', fontSize: 12 }}>
              {dayjs(latestTime).format('YYYY-MM-DD HH:mm')}
            </Text>
            {count > 1 && (
              <Text type="secondary" style={{ fontSize: 11 }}>
                {t('redemptions.latest_redeemed')}
              </Text>
            )}
          </Space>
        );
      },
    },
    {
      title: t('common.status'),
      key: 'status',
      render: (_: unknown, record: Redemption) => {
        if (record.status === -2) {
          return <Tag bordered={false} style={{ background: 'var(--ant-color-fill-secondary)', color: 'var(--ant-color-text-secondary)', fontSize: 12 }}>{t('redemptions.status_returned')}</Tag>;
        }
        if (record.status === -1) {
          return <Tag bordered={false} style={{ background: 'var(--ant-color-fill-secondary)', color: 'var(--ant-color-text-tertiary)', fontSize: 12 }}>{t('redemptions.status_voided')}</Tag>;
        }
        if (record.status === 0) {
          return <Tag bordered={false} style={{ background: 'var(--ant-color-fill-secondary)', color: 'var(--ant-color-text-secondary)', fontSize: 12 }}>{t('redemptions.status_disabled')}</Tag>;
        }
        const pending = isRedemptionNotStarted(record.starts_at, quotaTz);
        const expired = isRedemptionExpired(record.expires_at, quotaTz);
        const max = record.max_uses ?? 1;
        const used = record.used_count ?? (record.is_used ? 1 : 0);
        const exhausted = (max > 0 && used >= max) || (!!record.is_used && max === 1);
        if (pending) {
          return (
            <Tag
              bordered={false}
              style={{
                background: 'var(--ant-color-fill-quaternary)',
                color: 'var(--ant-color-text-secondary)',
                border: '1px solid var(--ant-color-border-secondary)',
                fontSize: 12,
              }}
            >
              {t('redemptions.status_pending')}
            </Tag>
          );
        }
        if (expired) {
          return (
            <Tag
              bordered={false}
              style={{
                background: 'var(--ant-color-fill-secondary)',
                color: 'var(--ant-color-text-tertiary)',
                fontSize: 12,
              }}
            >
              {t('redemptions.status_expired')}
            </Tag>
          );
        }
        if (exhausted) {
          return (
            <Tag
              bordered={false}
              style={{
                background: 'var(--ant-color-fill-secondary)',
                color: 'var(--ant-color-text-secondary)',
                fontSize: 12,
              }}
            >
              {t('redemptions.status_exhausted')}
            </Tag>
          );
        }
        return (
          <Tag
            bordered={false}
            style={{
              background: 'var(--ant-color-text)',
              color: 'var(--ant-color-bg-container)',
              fontWeight: 500,
              fontSize: 12,
              padding: '1px 8px',
              borderRadius: 4,
            }}
          >
            {t('redemptions.status_active')}
          </Tag>
        );
      },
    },
    {
      title: t('common.actions'),
      key: 'actions',
      render: (_: unknown, record: Redemption) => {
        const isClosed = record.status === -2;
        const isVoided = record.status === -1;
        const isDisabled = record.status === 0;
        const isAnyRedeemed = isRedeemedCode(record);
        const isRedeemed = isRedeemedBalanceCode(record);
        const isSpace = isRedeemedSpaceCode(record);
        const isVoucher = isRedeemedVoucherCode(record);
        const openUsesExist = hasOpenUses(record);

        return (
          <Space size={6}>
            {/* 1. 暂停 / 恢复兑换（可逆低风险操作） */}
            {!isVoided && !isClosed && (
              isAnyRedeemed && !isDisabled ? (
                <Popconfirm
                  placement="topRight"
                  title={t('redemptions.pop_pause_redemption')}
                  description={(
                    <span style={{ display: 'block', width: 230, whiteSpace: 'normal' }}>
                      {isSpace
                        ? t('redemptions.pop_desc_pause_space')
                        : isVoucher
                          ? t('redemptions.pop_desc_pause_voucher')
                          : t('redemptions.pop_desc_pause_balance')}
                    </span>
                  )}
                  okText={t('redemptions.btn_pause')}
                  cancelText={t('common.cancel')}
                  onConfirm={() => handleUpdateStatus(record.id, 0)}
                >
                  <Tooltip title={t('redemptions.tooltip_pause_redemption')}>
                    <Button icon={<StopOutlined />} size="small" />
                  </Tooltip>
                </Popconfirm>
              ) : (
                <Tooltip title={isDisabled ? t('redemptions.tooltip_resume_redemption') : t('redemptions.tooltip_pause_redemption')}>
                  <Button
                    icon={isDisabled ? <CheckCircleOutlined /> : <StopOutlined />}
                    size="small"
                    onClick={() => handleUpdateStatus(record.id, isDisabled ? 1 : 0)}
                  />
                </Tooltip>
              )
            )}

            {/* 2. 已核销码：退还所有人余额 / 收回所有人空间 / 作废所有已兑卡券并关闭 */}
            {isRedeemed && !isClosed && openUsesExist && (
              <Popconfirm
                placement="topRight"
                title={t('redemptions.pop_return_all_balance')}
                description={(
                  <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                    {t('redemptions.pop_desc_return_all_balance')}
                  </span>
                )}
                okText={t('redemptions.btn_return')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleRefundBalance(record.id, undefined, t('redemptions.msg_returned_all_balance'))}
              >
                <Tooltip title={t('redemptions.tooltip_return_all_close')}>
                  <Button icon={<RollbackOutlined />} danger size="small" />
                </Tooltip>
              </Popconfirm>
            )}

            {isSpace && !isClosed && openUsesExist && (
              <Popconfirm
                placement="topRight"
                title={t('redemptions.pop_revoke_all_space')}
                description={(
                  <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                    {t('redemptions.pop_desc_revoke_all_space')}
                  </span>
                )}
                okText={t('redemptions.btn_revoke')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleRevokeSpace(record.id, undefined, t('redemptions.msg_revoked_all_space'))}
              >
                <Tooltip title={t('redemptions.tooltip_revoke_all_close')}>
                  <Button icon={<RollbackOutlined />} danger size="small" />
                </Tooltip>
              </Popconfirm>
            )}

            {isVoucher && !isClosed && openUsesExist && (
              <Popconfirm
                placement="topRight"
                title={t('redemptions.pop_void_all_vouchers')}
                description={(
                  <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                    {t('redemptions.pop_desc_void_all_vouchers')}
                  </span>
                )}
                okText={t('redemptions.btn_void_vouchers')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleRevokeVoucher(record.id, undefined, t('redemptions.msg_voided_all_vouchers'))}
              >
                <Tooltip title={t('redemptions.tooltip_void_all_close')}>
                  <Button icon={<RollbackOutlined />} danger size="small" />
                </Tooltip>
              </Popconfirm>
            )}

            {/* 3. 作废（永久失效）：未作废且未完全关闭的码均可作废 */}
            {!isVoided && !isClosed && (
              <Popconfirm
                placement="topRight"
                title={t('redemptions.pop_void_code')}
                description={(
                  <span style={{ display: 'block', width: 230, whiteSpace: 'normal' }}>
                    {isSpace
                      ? t('redemptions.pop_desc_void_code_space')
                      : isVoucher
                        ? t('redemptions.pop_desc_void_code_voucher')
                        : isRedeemed
                          ? t('redemptions.pop_desc_void_code_balance')
                          : t('redemptions.pop_desc_void_code_unused')}
                  </span>
                )}
                okText={t('redemptions.btn_void')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleUpdateStatus(record.id, -1)}
              >
                <Tooltip title={t('redemptions.tooltip_void_permanent')}>
                  <Button icon={<CloseCircleOutlined />} danger size="small" />
                </Tooltip>
              </Popconfirm>
            )}

            {/* 4. 未核销码：物理删除 */}
            {!isAnyRedeemed && (
              <Popconfirm
                placement="topRight"
                title={t('redemptions.pop_delete_code')}
                description={(
                  <span style={{ display: 'block', width: 200, whiteSpace: 'normal' }}>
                    {t('redemptions.pop_desc_delete_code')}
                  </span>
                )}
                okText={t('common.delete')}
                cancelText={t('common.cancel')}
                okButtonProps={{ danger: true }}
                onConfirm={() => handleDeleteSingle(record.id)}
              >
                <Tooltip title={t('redemptions.tooltip_delete_code')}>
                  <Button icon={<DeleteOutlined />} danger size="small" />
                </Tooltip>
              </Popconfirm>
            )}
          </Space>
        );
      },
    },
  ];

  if (selectedGroup) {
    const isBalanceGroup = !isPlaygroundSpaceType(selectedGroupInfo?.code_type) && !isModelVoucherType(selectedGroupInfo?.code_type);
    const totalSysQuota = Number(selectedGroupInfo?.total_quota) || 0;
    const totalGiftQuota = isBalanceGroup ? (Number(selectedGroupInfo?.total_gift_quota) || 0) : 0;
    const totalCombinedQuota = totalSysQuota + totalGiftQuota;
    const singleQuota = selectedGroupInfo && selectedGroupInfo.total_count > 0
      ? totalCombinedQuota / selectedGroupInfo.total_count
      : 0;
    const singleSysQuota = selectedGroupInfo && selectedGroupInfo.total_count > 0
      ? totalSysQuota / selectedGroupInfo.total_count
      : 0;
    const singleGiftQuota = selectedGroupInfo && selectedGroupInfo.total_count > 0
      ? totalGiftQuota / selectedGroupInfo.total_count
      : 0;

    return (
      <Card
        variant="borderless"
        styles={{ body: { padding: '20px 24px' } }}
      >
        {/* Header navigation & actions */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginBottom: 20,
            flexWrap: 'wrap',
            gap: 16,
            paddingBottom: 16,
            borderBottom: '1px solid var(--ant-color-border-secondary)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
            <Button
              icon={<ArrowLeftOutlined />}
              onClick={closeDrawer}
              style={{
                borderRadius: 6,
                fontWeight: 500,
              }}
            >
              {t('redemptions.back_to_list')}
            </Button>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap', minWidth: 0 }}>
              <Title
                level={4}
                style={{
                  margin: 0,
                  fontWeight: 700,
                  letterSpacing: '-0.02em',
                  fontSize: 18,
                }}
              >
                {selectedGroup}
              </Title>
              {selectedGroupInfo && (
                <>
                  <Tag
                    bordered={false}
                    style={{
                      background: 'var(--ant-color-text)',
                      color: 'var(--ant-color-bg-container)',
                      fontWeight: 600,
                      fontSize: 12,
                      padding: '2px 8px',
                      borderRadius: 4,
                      margin: 0,
                    }}
                  >
                    {isPlaygroundSpaceType(selectedGroupInfo.code_type)
                      ? t('redemptions.type_creative_space')
                      : selectedGroupInfo.code_type === 'model_voucher_count'
                        ? t('redemptions.type_model_voucher_count')
                        : selectedGroupInfo.code_type === 'model_voucher'
                          ? t('redemptions.type_model_voucher')
                          : t('redemptions.type_balance_redeem')}
                  </Tag>
                  {selectedGroupInfo.activity_id ? (
                    <Tag
                      bordered={false}
                      style={{
                        background: 'var(--ant-color-fill-secondary)',
                        color: 'var(--ant-color-text-secondary)',
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        fontSize: 11,
                        padding: '1px 6px',
                        margin: 0,
                        borderRadius: 4,
                      }}
                    >
                      ID: {selectedGroupInfo.activity_id}
                    </Tag>
                  ) : null}
                </>
              )}
            </div>
          </div>

          <Space size={10} wrap>
            <Input.Search
              placeholder={t('redemptions.search_code_placeholder')}
              allowClear
              value={codeKeyword}
              onChange={(e) => {
                const next = e.target.value;
                codeKeywordRef.current = next;
                setCodeKeyword(next);
                if (!next) {
                  setDrawerCurrentPage(1);
                  fetchDrawerCodes(selectedGroup, 1, drawerPageSize, '');
                }
              }}
              onSearch={(value) => {
                codeKeywordRef.current = value;
                setCodeKeyword(value);
                setDrawerCurrentPage(1);
                fetchDrawerCodes(selectedGroup, 1, drawerPageSize, value);
              }}
              style={{ width: 220 }}
            />
            <Button
              icon={<CopyOutlined />}
              onClick={() => handleCopyPageCodes(false)}
            >
              {t('redemptions.copy_page_codes')}
            </Button>
            {(selectedGroupInfo?.description || drawerCodes[0]?.description)?.trim() && (
              <Button
                icon={<CopyOutlined />}
                onClick={() => handleCopyPageCodes(true)}
              >
                {t('redemptions.copy_page_with_slogan')}
              </Button>
            )}
            <Button
              icon={<SyncOutlined />}
              onClick={() => fetchDrawerCodes(selectedGroup, drawerCurrentPage, drawerPageSize)}
            >
              {t('common.refresh')}
            </Button>
          </Space>
        </div>

        {/* 4 Metric Cards */}
        {selectedGroupInfo && (
          <>
            <Row gutter={[16, 16]} style={{ marginBottom: 16 }}>
              {/* Card 1: Value & Total */}
              <Col xs={24} sm={12} lg={6}>
                <div
                  style={{
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    borderRadius: 10,
                    padding: '16px 18px',
                    height: '100%',
                    display: 'flex',
                    flexDirection: 'column',
                    justifyContent: 'space-between',
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                      <Text type="secondary" style={{ fontSize: 13, fontWeight: 500 }}>
                        {isPlaygroundSpaceType(selectedGroupInfo.code_type)
                          ? t('redemptions.card_single_space')
                          : isModelVoucherCountType(selectedGroupInfo.code_type)
                            ? t('redemptions.card_single_voucher_count')
                            : t('redemptions.card_single_quota')}
                      </Text>
                      <WalletOutlined style={{ color: 'var(--ant-color-text-tertiary)', fontSize: 15 }} />
                    </div>
                    <div
                      style={{
                        fontSize: 24,
                        fontWeight: 700,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        letterSpacing: '-0.03em',
                        color: 'var(--ant-color-text)',
                      }}
                    >
                      {formatRedemptionAmount(Number(singleQuota), selectedGroupInfo.code_type, currencySymbol, t('redemptions.times_unit'))}
                    </div>
                    {isModelVoucherType(selectedGroupInfo.code_type) && !isModelVoucherCountType(selectedGroupInfo.code_type) && (Number(selectedGroupInfo.total_worth_quota) || 0) > 0 && selectedGroupInfo.total_count > 0 && (
                      <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)', marginTop: 2 }}>
                        {t('redemptions.worth_label', {
                          amount: formatRedemptionAmount(
                            (Number(selectedGroupInfo.total_worth_quota) || 0) / selectedGroupInfo.total_count,
                            selectedGroupInfo.code_type,
                            currencySymbol,
                            t('redemptions.times_unit'),
                          ),
                        })}
                      </div>
                    )}
                    {isBalanceGroup && singleGiftQuota > 0 && (
                      <div style={{ fontSize: 11, color: 'var(--ant-color-text-secondary)', marginTop: 2 }}>
                        {singleSysQuota > 0
                          ? t('redemptions.sys_gift_split', {
                            sys: formatRedemptionAmount(singleSysQuota, selectedGroupInfo.code_type, currencySymbol, t('redemptions.times_unit')),
                            gift: formatRedemptionAmount(singleGiftQuota, selectedGroupInfo.code_type, currencySymbol, t('redemptions.times_unit')),
                          })
                          : t('redemptions.gift_balance_only')}
                      </div>
                    )}
                  </div>
                  <div
                    style={{
                      fontSize: 12,
                      color: 'var(--ant-color-text-secondary)',
                      marginTop: 10,
                      paddingTop: 8,
                      borderTop: '1px solid var(--ant-color-border-secondary)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                    }}
                  >
                    <span>{isPlaygroundSpaceType(selectedGroupInfo.code_type) ? t('redemptions.card_total_space') : isModelVoucherCountType(selectedGroupInfo.code_type) ? t('redemptions.card_total_voucher_count') : t('redemptions.card_total_quota')}: <strong style={{ fontFamily: 'ui-monospace, monospace', color: 'var(--ant-color-text)' }}>{formatRedemptionAmount(Number(totalCombinedQuota), selectedGroupInfo.code_type, currencySymbol, t('redemptions.times_unit'))}</strong></span>
                    <span>{t('redemptions.card_codes_prefix')} <strong style={{ color: 'var(--ant-color-text)' }}>{selectedGroupInfo.total_count}</strong> {t('redemptions.card_codes_suffix')}</span>
                  </div>
                </div>
              </Col>

              {/* Card 2: Redemptions & Uses */}
              <Col xs={24} sm={12} lg={6}>
                <div
                  style={{
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    borderRadius: 10,
                    padding: '16px 18px',
                    height: '100%',
                    display: 'flex',
                    flexDirection: 'column',
                    justifyContent: 'space-between',
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                      <Text type="secondary" style={{ fontSize: 13, fontWeight: 500 }}>
                        {t('redemptions.card_redeemed_uses')}
                      </Text>
                      <CheckCircleOutlined style={{ color: 'var(--ant-color-text-tertiary)', fontSize: 15 }} />
                    </div>
                    <div
                      style={{
                        fontSize: 24,
                        fontWeight: 700,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        letterSpacing: '-0.03em',
                        color: 'var(--ant-color-text)',
                      }}
                    >
                      {selectedGroupInfo.total_used_count}
                      <span style={{ fontSize: 13, fontWeight: 400, marginLeft: 4, color: 'var(--ant-color-text-tertiary)' }}>
                        {t('redemptions.times_unit')}
                      </span>
                    </div>
                  </div>
                  <div
                    style={{
                      fontSize: 12,
                      color: 'var(--ant-color-text-secondary)',
                      marginTop: 10,
                      paddingTop: 8,
                      borderTop: '1px solid var(--ant-color-border-secondary)',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                    }}
                  >
                    <span>{t('redemptions.card_max_per_code')}: <strong style={{ color: 'var(--ant-color-text)' }}>{limitText(selectedGroupInfo.max_uses)}</strong></span>
                    <span>{t('redemptions.card_per_user_per_code')}: <strong style={{ color: 'var(--ant-color-text)' }}>{limitText(selectedGroupInfo.per_user_limit)}</strong></span>
                  </div>
                </div>
              </Col>

              {/* Card 3: Activity Risk Limit */}
              <Col xs={24} sm={12} lg={6}>
                <div
                  style={{
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    borderRadius: 10,
                    padding: '16px 18px',
                    height: '100%',
                    display: 'flex',
                    flexDirection: 'column',
                    justifyContent: 'space-between',
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                      <Text type="secondary" style={{ fontSize: 13, fontWeight: 500 }}>
                        {t('redemptions.card_per_user_activity_limit')}
                      </Text>
                      <SafetyCertificateOutlined style={{ color: 'var(--ant-color-text-tertiary)', fontSize: 15 }} />
                    </div>
                    <div
                      style={{
                        fontSize: 24,
                        fontWeight: 700,
                        fontFamily: 'ui-monospace, SFMono-Regular, monospace',
                        letterSpacing: '-0.03em',
                        color: 'var(--ant-color-text)',
                      }}
                    >
                      {limitText(selectedGroupInfo.per_user_activity_limit)}
                    </div>
                  </div>
                  <div
                    style={{
                      fontSize: 12,
                      color: 'var(--ant-color-text-secondary)',
                      marginTop: 10,
                      paddingTop: 8,
                      borderTop: '1px solid var(--ant-color-border-secondary)',
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                    }}
                  >
                    {selectedGroupInfo.per_user_activity_limit && selectedGroupInfo.per_user_activity_limit > 0
                      ? t('redemptions.activity_limit_times', { count: selectedGroupInfo.per_user_activity_limit })
                      : t('redemptions.activity_limit_unlimited')}
                  </div>
                </div>
              </Col>

              {/* Card 4: Validity & Starts */}
              <Col xs={24} sm={12} lg={6}>
                <div
                  style={{
                    background: 'var(--ant-color-fill-quaternary)',
                    border: '1px solid var(--ant-color-border-secondary)',
                    borderRadius: 10,
                    padding: '16px 18px',
                    height: '100%',
                    display: 'flex',
                    flexDirection: 'column',
                    justifyContent: 'space-between',
                  }}
                >
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
                      <Text type="secondary" style={{ fontSize: 13, fontWeight: 500 }}>
                        {t('redemptions.card_validity')}
                      </Text>
                      <ClockCircleOutlined style={{ color: 'var(--ant-color-text-tertiary)', fontSize: 15 }} />
                    </div>
                    {selectedGroupInfo.expires_at ? (
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                        <span
                          style={{
                            fontSize: 15,
                            fontWeight: 600,
                            fontFamily: 'ui-monospace, monospace',
                            letterSpacing: '-0.01em',
                            color: 'var(--ant-color-text)',
                          }}
                        >
                          {dayjs(selectedGroupInfo.expires_at).tz(quotaTz).format('YYYY-MM-DD HH:mm')}
                        </span>
                        {isRedemptionExpired(selectedGroupInfo.expires_at, quotaTz) ? (
                          <Tag bordered={false} style={{ background: 'var(--ant-color-error-bg)', color: 'var(--ant-color-error-text)', fontSize: 11, margin: 0, padding: '0 5px' }}>
                            {t('redemptions.status_expired')}
                          </Tag>
                        ) : (
                          <Tag bordered={false} style={{ background: 'var(--ant-color-fill-secondary)', color: 'var(--ant-color-text-secondary)', fontSize: 11, margin: 0, padding: '0 5px' }}>
                            {t('redemptions.status_valid')}
                          </Tag>
                        )}
                      </div>
                    ) : (
                      <div style={{ fontSize: 18, fontWeight: 700, color: 'var(--ant-color-text)' }}>
                        {t('redemptions.permanent')}
                      </div>
                    )}
                  </div>
                  <div
                    style={{
                      fontSize: 12,
                      color: 'var(--ant-color-text-secondary)',
                      marginTop: 10,
                      paddingTop: 8,
                      borderTop: '1px solid var(--ant-color-border-secondary)',
                      display: 'flex',
                      alignItems: 'center',
                      gap: 4,
                      whiteSpace: 'nowrap',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                    }}
                  >
                    <span>{t('redemptions.starts_label')}:</span>
                    <span style={{ color: 'var(--ant-color-text)' }}>
                      {selectedGroupInfo.starts_at
                        ? dayjs(selectedGroupInfo.starts_at).tz(quotaTz).format('YYYY-MM-DD HH:mm')
                        : t('redemptions.immediate_effective')}
                    </span>
                    {selectedGroupInfo.starts_at && isRedemptionNotStarted(selectedGroupInfo.starts_at, quotaTz) ? (
                      <Tag bordered={false} style={{ background: 'var(--ant-color-warning-bg)', color: 'var(--ant-color-warning-text)', fontSize: 10, margin: 0, padding: '0 4px', lineHeight: '16px' }}>
                        {t('redemptions.status_pending')}
                      </Tag>
                    ) : null}
                  </div>
                </div>
              </Col>
            </Row>

            {/* Secondary Meta Strip */}
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 12,
                padding: '10px 16px',
                marginBottom: 20,
                borderRadius: 8,
                background: 'var(--ant-color-fill-quaternary)',
                border: '1px solid var(--ant-color-border-secondary)',
                fontSize: 12,
              }}
            >
              <Space size={16} wrap>
                <Text type="secondary" style={{ fontSize: 12 }}>
                  {t('redemptions.created_at')}:{' '}
                  <span style={{ color: 'var(--ant-color-text)', fontFamily: 'ui-monospace, monospace' }}>
                    {dayjs(selectedGroupInfo.created_at).format('YYYY-MM-DD HH:mm:ss')}
                  </span>
                </Text>
                {(selectedGroupInfo.description || drawerCodes[0]?.description)?.trim() && (
                  <>
                    <span style={{ color: 'var(--ant-color-border)' }}>|</span>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('redemptions.activity_slogan_label')}:{' '}
                      <span style={{ color: 'var(--ant-color-text)', fontWeight: 500 }}>
                        {(selectedGroupInfo.description || drawerCodes[0]?.description || '').trim()}
                      </span>
                    </Text>
                  </>
                )}
                <span style={{ color: 'var(--ant-color-border)' }}>|</span>
                <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                  <Text type="secondary" style={{ fontSize: 12 }}>
                    {t('redemptions.admin_remark_label')}:
                  </Text>
                  {editingRemarkGroup === selectedGroupInfo.name ? (
                    <Space size={4}>
                      <Input
                        size="small"
                        value={editingRemarkDraft}
                        maxLength={500}
                        disabled={savingRemarkGroup === selectedGroupInfo.name}
                        autoFocus
                        placeholder={t('redemptions.remark_input_placeholder')}
                        onChange={(e) => setEditingRemarkDraft(e.target.value)}
                        onPressEnter={() => handleSaveGroupRemark(selectedGroupInfo.name)}
                        onKeyDown={(e) => {
                          if (e.key === 'Escape') {
                            e.stopPropagation();
                            cancelEditRemark();
                          }
                        }}
                        style={{ width: 200, fontSize: 12 }}
                      />
                      <Button
                        type="text"
                        size="small"
                        loading={savingRemarkGroup === selectedGroupInfo.name}
                        icon={<CheckOutlined style={{ fontSize: 12, color: 'var(--ant-color-primary)' }} />}
                        onClick={() => handleSaveGroupRemark(selectedGroupInfo.name)}
                        style={{ width: 22, height: 22, padding: 0 }}
                      />
                      <Button
                        type="text"
                        size="small"
                        disabled={savingRemarkGroup === selectedGroupInfo.name}
                        icon={<CloseCircleOutlined style={{ fontSize: 12, color: 'var(--ant-color-text-tertiary)' }} />}
                        onClick={cancelEditRemark}
                        style={{ width: 22, height: 22, padding: 0 }}
                      />
                    </Space>
                  ) : (
                    <span
                      role="button"
                      tabIndex={0}
                      onClick={() => startEditRemark(selectedGroupInfo.name, selectedGroupInfo.remark)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter' || e.key === ' ') {
                          e.preventDefault();
                          startEditRemark(selectedGroupInfo.name, selectedGroupInfo.remark);
                        }
                      }}
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 4,
                        cursor: 'pointer',
                        color: selectedGroupInfo.remark?.trim() ? 'var(--ant-color-text)' : 'var(--ant-color-text-tertiary)',
                        fontWeight: selectedGroupInfo.remark?.trim() ? 500 : 400,
                      }}
                    >
                      <span>{selectedGroupInfo.remark?.trim() || t('redemptions.click_add_remark')}</span>
                      <EditOutlined style={{ fontSize: 11, opacity: 0.75 }} />
                    </span>
                  )}
                </div>
                {eligibilitySummary(selectedGroupInfo, currencySymbol, t) && (
                  <>
                    <span style={{ color: 'var(--ant-color-border)' }}>|</span>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {t('redemptions.eligibility_label')}:{' '}
                      <span style={{ color: 'var(--ant-color-text)', fontWeight: 500 }}>
                        {eligibilitySummary(selectedGroupInfo, currencySymbol, t)}
                      </span>
                    </Text>
                  </>
                )}
                {(isModelVoucherType(selectedGroupInfo.code_type) || isPlaygroundSpaceType(selectedGroupInfo.code_type)) && (
                  <>
                    <span style={{ color: 'var(--ant-color-border)' }}>|</span>
                    <Text type="secondary" style={{ fontSize: 12 }}>
                      {isPlaygroundSpaceType(selectedGroupInfo.code_type)
                        ? t('redemptions.storage_validity_after_redeem')
                        : t('redemptions.voucher_validity_after_redeem')}:{' '}
                      <span style={{ color: 'var(--ant-color-text)', fontWeight: 500 }}>
                        {(selectedGroupInfo.valid_days ?? 0) > 0
                          ? t('redemptions.valid_days_count', { days: selectedGroupInfo.valid_days })
                          : t('redemptions.permanent')}
                      </span>
                    </Text>
                  </>
                )}
                {isModelVoucherType(selectedGroupInfo.code_type) && (
                  <>
                    <span style={{ color: 'var(--ant-color-border)' }}>|</span>
                    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                      <Text type="secondary" style={{ fontSize: 12 }}>{t('redemptions.allowed_models_label')}:</Text>
                      {!isModelVoucherCountType(selectedGroupInfo.code_type) && formatVoucherDiscountLabel(selectedGroupInfo.voucher_discount) && (
                        <Tag color="green" style={{ margin: 0, fontSize: 11, padding: '0 6px' }}>
                          {t('redemptions.coupon_unified_discount', { disc: formatVoucherDiscountLabel(selectedGroupInfo.voucher_discount) })}
                        </Tag>
                      )}
                      {isModelVoucherCountType(selectedGroupInfo.code_type) && selectedGroupInfo.total_unlimited === 1 && (
                        <Tag color="gold" style={{ margin: 0, fontSize: 11, padding: '0 6px' }}>
                          {t('redemptions.total_unlimited_short', { defaultValue: '不限总次数（按模型独立限次）' })}
                        </Tag>
                      )}
                      {(() => {
                        const models = Array.from(new Set([
                          ...parseModelIds(selectedGroupInfo.allowed_models),
                          ...drawerCodes.flatMap((code) => parseModelIds(code.allowed_models)),
                        ]));
                        const discMap = isModelVoucherCountType(selectedGroupInfo.code_type) ? {} : {
                          ...parseModelDiscountMap(drawerCodes[0]?.model_discounts),
                          ...parseModelDiscountMap(selectedGroupInfo.model_discounts),
                        };
                        const countMap = isModelVoucherCountType(selectedGroupInfo.code_type) ? {
                          ...parseModelCountMap(drawerCodes[0]?.model_counts),
                          ...parseModelCountMap(selectedGroupInfo.model_counts),
                        } : {};
                        if (!models.length) {
                          return isModelVoucherCountType(selectedGroupInfo.code_type) ? (
                            <Tag color="purple" style={{ margin: 0, fontSize: 11, padding: '0 6px' }}>
                              {t('redemptions.all_site_models_tag')}
                            </Tag>
                          ) : (
                            <Text type="secondary" style={{ fontSize: 12 }}>-</Text>
                          );
                        }
                        return (
                          <Space size={4} wrap>
                            {models.map((m) => {
                              const info = modelMap[m];
                              const mid = info?.mid || m;
                              const name = info?.name || '-';
                              const modelId = info?.model_id || m;
                              const remark = info?.remark?.trim() || t('redemptions.no_remark');
                              const mDisc = formatVoucherDiscountLabel(discMap[m]);
                              const mCount = countMap[m];
                              return (
                                <Tooltip key={m} title={renderModelTooltipContent([m], discMap, countMap, selectedGroupInfo.total_unlimited)}>
                                  <Tag
                                    bordered={false}
                                    style={{
                                      margin: 0,
                                      fontSize: 11,
                                      padding: '2px 8px',
                                      background: 'var(--ant-color-fill-secondary)',
                                      color: 'var(--ant-color-text)',
                                      borderRadius: 4,
                                      cursor: 'help',
                                    }}
                                  >
                                    <span style={{ fontFamily: 'ui-monospace, monospace' }}>
                                      {t('redemptions.tag_mid')}: {mid}
                                    </span>
                                    {' · '}
                                    <span>
                                      {t('redemptions.tag_name')}: {name}
                                    </span>
                                    {' · '}
                                    <span style={{ fontFamily: 'ui-monospace, monospace' }}>
                                      {t('redemptions.tag_id')}: {modelId}
                                    </span>
                                    {' · '}
                                    <span>
                                      {t('redemptions.tag_remark')}: {remark}
                                    </span>
                                    {mDisc ? ` · ${mDisc}` : ''}
                                    {mCount && mCount > 0 ? ` · ${t('redemptions.model_count_tag_suffix', { count: mCount, defaultValue: `限 ${mCount} 次` })}` : ''}
                                  </Tag>
                                </Tooltip>
                              );
                            })}
                          </Space>
                        );
                      })()}
                    </div>
                  </>
                )}
              </Space>
              <Text type="secondary" style={{ fontSize: 12 }}>
                {t('redemptions.showing_total_codes', { shown: drawerCodes.length, total: drawerTotal })}
              </Text>
            </div>
          </>
        )}

        <Table
          dataSource={drawerCodes}
          columns={drawerColumns}
          rowKey="id"
          loading={drawerLoading}
          scroll={{ x: 'max-content' }}
          pagination={listPagination({
            current: drawerCurrentPage,
            pageSize: drawerPageSize,
            total: drawerTotal,
            onChange: (page, size) => {
              setDrawerCurrentPage(page);
              setDrawerPageSize(size);
              fetchDrawerCodes(selectedGroup, page, size);
            },
          })}
        />

        {/* 多次兑换码核销明细侧边抽屉 */}
        <Drawer
          title={
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingRight: 24, flexWrap: 'wrap', gap: 8 }}>
              <Space size={8} wrap>
                <Text strong style={{ fontSize: 16 }}>{t('redemptions.drawer_redemption_details')}</Text>
                {activeCodeLogs && (
                  <>
                    <Tag
                      bordered={false}
                      style={{
                        margin: 0,
                        fontFamily: 'ui-monospace, monospace',
                        fontSize: 12,
                        background: 'var(--ant-color-fill-secondary)',
                        color: 'var(--ant-color-text)',
                        fontWeight: 500,
                      }}
                    >
                      {activeCodeLogs.code}
                    </Tag>
                    <Tooltip title={t('redemptions.copy_code')}>
                      <Button
                        type="text"
                        size="small"
                        icon={<CopyOutlined />}
                        onClick={() => copyToClipboard(activeCodeLogs.code)}
                        style={{ width: 24, height: 24 }}
                      />
                    </Tooltip>
                  </>
                )}
              </Space>
            </div>
          }
          placement="right"
          width={720}
          open={!!activeCodeLogs}
          onClose={() => {
            setActiveCodeLogs(null);
            activeCodeLogsRef.current = null;
          }}
          styles={{
            body: {
              padding: '16px 20px',
              background: 'var(--ant-color-bg-layout)',
              display: 'flex',
              flexDirection: 'column',
              gap: 16,
            },
          }}
        >
          {(() => {
            if (!activeCodeLogs) return null;
            const allPeople = activeCodeLogs.redeemers || [];
            const isClosed = activeCodeLogs.status === -2;
            const spaceLog = isPlaygroundSpaceType(activeCodeLogs.code_type);
            const voucherLog = isModelVoucherType(activeCodeLogs.code_type);
            const balanceLog = !spaceLog && !voucherLog;

            let totalUses = 0;
            let totalRefundedUses = 0;
            let totalCreditedAmount = 0;

            allPeople.forEach((p) => {
              const uses = p.uses || [];
              if (uses.length > 0) {
                uses.forEach((u) => {
                  totalUses++;
                  if (isClosed || (u.refunded ?? 0) !== 0) {
                    totalRefundedUses++;
                  } else {
                    totalCreditedAmount += (Number(u.amount) || 0) + (balanceLog ? (Number(u.gift_amount) || 0) : 0);
                  }
                });
              } else {
                const ut = p.times || 1;
                totalUses += ut;
                if (isClosed) {
                  totalRefundedUses += ut;
                } else {
                  totalCreditedAmount += (Number(p.amount) || 0) + (balanceLog ? (Number(p.gift_amount) || 0) : 0);
                }
              }
            });

            const activeUses = totalUses - totalRefundedUses;

            // 过滤
            const q = logSearchText.trim().toLowerCase();
            const filteredPeople = allPeople.filter((person) => {
              if (q) {
                const matchName = (person.username || '').toLowerCase().includes(q);
                const matchUid = (person.uid || '').toLowerCase().includes(q);
                const matchRemark = (person.remark || '').toLowerCase().includes(q);
                const matchRefName = (person.referrer_username || '').toLowerCase().includes(q);
                const matchRefUid = (person.referrer_uid || '').toLowerCase().includes(q);
                if (!matchName && !matchUid && !matchRemark && !matchRefName && !matchRefUid) {
                  return false;
                }
              }
              const uses = person.uses || [];
              const allRefunded = isClosed || (uses.length > 0 && uses.every((u) => (u.refunded ?? 0) !== 0));
              if (logFilterStatus === 'open' && allRefunded) return false;
              if (logFilterStatus === 'refunded' && !allRefunded) return false;
              return true;
            });

            const PAGE_SIZE = 10;
            const startIndex = (logDrawerPage - 1) * PAGE_SIZE;
            const pagePeople = filteredPeople.slice(startIndex, startIndex + PAGE_SIZE);

            return (
              <>
                {/* 顶部指标卡片 */}
                <Row gutter={[10, 10]}>
                  <Col span={6}>
                    <div
                      style={{
                        padding: '10px 14px',
                        borderRadius: 8,
                        background: 'var(--ant-color-bg-container)',
                        border: '1px solid var(--ant-color-border-secondary)',
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 11, display: 'block', marginBottom: 2 }}>
                        {t('redemptions.stat_total_redeemers')}
                      </Text>
                      <div style={{ display: 'flex', alignItems: 'baseline', gap: 4 }}>
                        <Text strong style={{ fontSize: 18, fontFamily: 'ui-monospace, monospace' }}>
                          {allPeople.length}
                        </Text>
                        <Text type="secondary" style={{ fontSize: 12 }}>{t('redemptions.people_unit')}</Text>
                      </div>
                    </div>
                  </Col>
                  <Col span={6}>
                    <div
                      style={{
                        padding: '10px 14px',
                        borderRadius: 8,
                        background: 'var(--ant-color-bg-container)',
                        border: '1px solid var(--ant-color-border-secondary)',
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 11, display: 'block', marginBottom: 2 }}>
                        {t('redemptions.stat_total_uses')}
                      </Text>
                      <div style={{ display: 'flex', alignItems: 'baseline', gap: 4 }}>
                        <Text strong style={{ fontSize: 18, fontFamily: 'ui-monospace, monospace' }}>
                          {totalUses}
                        </Text>
                        <Text type="secondary" style={{ fontSize: 12 }}>{t('redemptions.times_unit')}</Text>
                      </div>
                    </div>
                  </Col>
                  <Col span={6}>
                    <div
                      style={{
                        padding: '10px 14px',
                        borderRadius: 8,
                        background: 'var(--ant-color-bg-container)',
                        border: '1px solid var(--ant-color-border-secondary)',
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 11, display: 'block', marginBottom: 2 }}>
                        {spaceLog
                          ? t('redemptions.stat_active_space')
                          : isModelVoucherCountType(activeCodeLogs.code_type)
                            ? t('redemptions.stat_active_voucher_count')
                            : voucherLog
                              ? t('redemptions.stat_active_voucher_value')
                              : t('redemptions.stat_credited_balance')}
                      </Text>
                      <div style={{ display: 'flex', alignItems: 'baseline', gap: 2 }}>
                        <Text strong style={{ fontSize: 18, fontFamily: 'ui-monospace, monospace' }}>
                          {formatRedemptionAmount(totalCreditedAmount, activeCodeLogs.code_type, currencySymbol, t('redemptions.times_unit'))}
                        </Text>
                      </div>
                    </div>
                  </Col>
                  <Col span={6}>
                    <div
                      style={{
                        padding: '10px 14px',
                        borderRadius: 8,
                        background: 'var(--ant-color-bg-container)',
                        border: '1px solid var(--ant-color-border-secondary)',
                      }}
                    >
                      <Text type="secondary" style={{ fontSize: 11, display: 'block', marginBottom: 2 }}>
                        {spaceLog
                          ? t('redemptions.stat_revoked_uses')
                          : voucherLog
                            ? t('redemptions.stat_voided_vouchers')
                            : t('redemptions.stat_refunded_uses')}
                      </Text>
                      <div style={{ display: 'flex', alignItems: 'baseline', gap: 4 }}>
                        <Text strong style={{ fontSize: 18, fontFamily: 'ui-monospace, monospace', color: totalRefundedUses > 0 ? 'var(--ant-color-text-tertiary)' : undefined }}>
                          {totalRefundedUses}
                        </Text>
                        <Text type="secondary" style={{ fontSize: 12 }}>{t('redemptions.records_unit')}</Text>
                      </div>
                    </div>
                  </Col>
                </Row>

                {/* 搜索与过滤工具栏 */}
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 12,
                    flexWrap: 'wrap',
                    background: 'var(--ant-color-bg-container)',
                    padding: '10px 14px',
                    borderRadius: 8,
                    border: '1px solid var(--ant-color-border-secondary)',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: 10, flex: 1, minWidth: 260 }}>
                    <Input
                      placeholder={t('redemptions.search_redeemer_placeholder')}
                      allowClear
                      value={logSearchText}
                      onChange={(e) => {
                        setLogSearchText(e.target.value);
                        setLogDrawerPage(1);
                      }}
                      style={{ maxWidth: 280 }}
                      size="middle"
                    />
                    <Radio.Group
                      value={logFilterStatus}
                      onChange={(e) => {
                        setLogFilterStatus(e.target.value);
                        setLogDrawerPage(1);
                      }}
                      size="middle"
                    >
                      <Radio.Button value="all">{t('redemptions.filter_all')}</Radio.Button>
                      <Radio.Button value="open">
                        {spaceLog ? t('redemptions.filter_active_space') : voucherLog ? t('redemptions.filter_active_voucher') : t('redemptions.filter_active_balance')}
                      </Radio.Button>
                      <Radio.Button value="refunded">
                        {spaceLog ? t('redemptions.status_revoked') : voucherLog ? t('redemptions.status_voided') : t('redemptions.status_returned')}
                      </Radio.Button>
                    </Radio.Group>
                  </div>

                  {/* 批量退还 / 收回 / 作废所有人按钮 */}
                  {activeUses > 0 && !isClosed && balanceLog && (
                    <Popconfirm
                      placement="bottomRight"
                      title={t('redemptions.pop_return_all_balance')}
                      description={(
                        <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                          {t('redemptions.pop_desc_return_all_balance')}
                        </span>
                      )}
                      okText={t('redemptions.btn_return')}
                      cancelText={t('common.cancel')}
                      okButtonProps={{ danger: true }}
                      onConfirm={() => handleRefundBalance(activeCodeLogs.id, undefined, t('redemptions.msg_returned_all_balance'))}
                    >
                      <Button danger size="middle">
                        {t('redemptions.btn_return_all')}
                      </Button>
                    </Popconfirm>
                  )}
                  {activeUses > 0 && !isClosed && spaceLog && (
                    <Popconfirm
                      placement="bottomRight"
                      title={t('redemptions.pop_revoke_all_space')}
                      description={(
                        <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                          {t('redemptions.pop_desc_revoke_all_space')}
                        </span>
                      )}
                      okText={t('redemptions.btn_revoke')}
                      cancelText={t('common.cancel')}
                      okButtonProps={{ danger: true }}
                      onConfirm={() => handleRevokeSpace(activeCodeLogs.id, undefined, t('redemptions.msg_revoked_all_space'))}
                    >
                      <Button danger size="middle">
                        {t('redemptions.btn_revoke_all')}
                      </Button>
                    </Popconfirm>
                  )}
                  {activeUses > 0 && !isClosed && voucherLog && (
                    <Popconfirm
                      placement="bottomRight"
                      title={t('redemptions.pop_void_all_vouchers')}
                      description={(
                        <span style={{ display: 'block', width: 240, whiteSpace: 'normal' }}>
                          {t('redemptions.pop_desc_void_all_vouchers')}
                        </span>
                      )}
                      okText={t('redemptions.btn_void_vouchers')}
                      cancelText={t('common.cancel')}
                      okButtonProps={{ danger: true }}
                      onConfirm={() => handleRevokeVoucher(activeCodeLogs.id, undefined, t('redemptions.msg_voided_all_vouchers'))}
                    >
                      <Button danger size="middle">
                        {t('redemptions.btn_void_all_vouchers')}
                      </Button>
                    </Popconfirm>
                  )}
                </div>

                {/* 列表渲染与分页 */}
                {pagePeople.length === 0 ? (
                  <div
                    style={{
                      padding: '40px 0',
                      textAlign: 'center',
                      background: 'var(--ant-color-bg-container)',
                      borderRadius: 8,
                      border: '1px solid var(--ant-color-border-secondary)',
                    }}
                  >
                    <Text type="secondary">{t('redemptions.no_redemption_logs')}</Text>
                  </div>
                ) : (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                    {pagePeople.map((person) => {
                      const uses = person.uses || [];
                      const openUses = uses.filter((u) => !isClosed && (u.refunded ?? 0) === 0);
                      const personOpenAmount = openUses.reduce(
                        (acc, u) => acc + (Number(u.amount) || 0) + (balanceLog ? (Number(u.gift_amount) || 0) : 0),
                        0,
                      );

                      return (
                        <div
                          key={person.user_id || `${person.uid}-${person.username}`}
                          style={{
                            padding: '12px 16px',
                            borderRadius: 8,
                            background: 'var(--ant-color-bg-container)',
                            border: '1px solid var(--ant-color-border-secondary)',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8, marginBottom: 8 }}>
                            <Space size={8} wrap>
                              <Text strong style={{ fontSize: 14 }}>{person.username || '-'}</Text>
                              <Tag
                                bordered={false}
                                style={{
                                  fontSize: 11,
                                  padding: '0 6px',
                                  margin: 0,
                                  lineHeight: '20px',
                                  background: 'var(--ant-color-fill-secondary)',
                                  color: 'var(--ant-color-text-secondary)',
                                  fontFamily: 'ui-monospace, monospace',
                                }}
                              >
                                UID: {person.uid || '-'}
                              </Tag>
                              {(person.referrer_username || person.referrer_uid) && (
                                <Tag bordered={false} style={{ margin: 0, fontSize: 11, padding: '0 6px', lineHeight: '20px', background: 'var(--ant-color-fill-quaternary)' }}>
                                  {t('redemptions.referrer_label')}: {person.referrer_username || '-'} / {person.referrer_uid || '-'}
                                </Tag>
                              )}
                              {person.remark?.trim() && (
                                <Text type="secondary" style={{ fontSize: 12 }}>({person.remark.trim()})</Text>
                              )}
                            </Space>

                            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                              <Space size={6}>
                                <Text type="secondary" style={{ fontSize: 12 }}>
                                  {t('redemptions.redeemed_times_count', { count: uses.length || 1 })}
                                </Text>
                                <Text type="secondary" style={{ fontSize: 12 }}>·</Text>
                                <Text strong style={{ fontSize: 13, fontFamily: 'ui-monospace, monospace' }}>
                                  {t('redemptions.active_amount_label')}: {formatRedemptionAmount(personOpenAmount, activeCodeLogs.code_type, currencySymbol, t('redemptions.times_unit'))}
                                </Text>
                              </Space>

                              {openUses.length > 1 && person.user_id && (balanceLog || spaceLog || voucherLog) && (
                                <Popconfirm
                                  placement="topRight"
                                  title={spaceLog
                                    ? t('redemptions.pop_revoke_user_space')
                                    : voucherLog
                                      ? t('redemptions.pop_void_user_vouchers')
                                      : t('redemptions.pop_return_user_balance')}
                                  description={(
                                    <span style={{ display: 'block', width: 220, whiteSpace: 'normal' }}>
                                      {spaceLog
                                        ? t('redemptions.pop_desc_revoke_user_space')
                                        : voucherLog
                                          ? t('redemptions.pop_desc_void_user_vouchers')
                                          : t('redemptions.pop_desc_return_user_balance')}
                                    </span>
                                  )}
                                  okText={spaceLog ? t('redemptions.btn_revoke') : voucherLog ? t('redemptions.btn_void_vouchers') : t('redemptions.btn_return')}
                                  cancelText={t('common.cancel')}
                                  okButtonProps={{ danger: true }}
                                  onConfirm={() => (spaceLog ? handleRevokeSpace : voucherLog ? handleRevokeVoucher : handleRefundBalance)(
                                    activeCodeLogs.id,
                                    { user_id: person.user_id },
                                    spaceLog
                                      ? t('redemptions.msg_revoked_user_space')
                                      : voucherLog
                                        ? t('redemptions.msg_voided_user_vouchers')
                                        : t('redemptions.msg_returned_user_balance'),
                                  )}
                                >
                                  <Button danger size="small" type="link" style={{ padding: '0 4px', height: 'auto', fontSize: 12 }}>
                                    {spaceLog
                                      ? t('redemptions.btn_revoke_user')
                                      : voucherLog
                                        ? t('redemptions.btn_void_user_vouchers')
                                        : t('redemptions.btn_return_user')}
                                  </Button>
                                </Popconfirm>
                              )}
                            </div>
                          </div>

                          {/* 逐笔明细 */}
                          <div style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingTop: 4 }}>
                            {uses.map((use, index) => {
                              const returned = isClosed || (use.refunded ?? 0) !== 0;
                              const legacy = use.id <= 0;
                              const useSysAmt = Number(use.amount) || 0;
                              const useGiftAmt = balanceLog ? (Number(use.gift_amount) || 0) : 0;
                              const useTotalAmt = useSysAmt + useGiftAmt;
                              return (
                                <div
                                  key={use.id > 0 ? use.id : `legacy-${index}`}
                                  style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    justifyContent: 'space-between',
                                    padding: '6px 12px',
                                    borderRadius: 6,
                                    background: 'var(--ant-color-fill-quaternary)',
                                    border: '1px solid var(--ant-color-border-secondary)',
                                  }}
                                >
                                  <Space size={12}>
                                    <Text type="secondary" style={{ fontSize: 12, fontFamily: 'ui-monospace, monospace' }}>
                                      {use.created_at ? dayjs(use.created_at).format('YYYY-MM-DD HH:mm:ss') : '-'}
                                    </Text>
                                    <Text style={{ fontSize: 13, fontFamily: 'ui-monospace, monospace', fontWeight: 600 }}>
                                      +{formatRedemptionAmount(useTotalAmt, activeCodeLogs.code_type, currencySymbol, t('redemptions.times_unit'))}
                                    </Text>
                                    {useGiftAmt > 0 && (
                                      <Text type="secondary" style={{ fontSize: 11 }}>
                                        {useSysAmt > 0
                                          ? t('redemptions.sys_gift_paren', {
                                            sys: formatRedemptionAmount(useSysAmt, activeCodeLogs.code_type, currencySymbol),
                                            gift: formatRedemptionAmount(useGiftAmt, activeCodeLogs.code_type, currencySymbol),
                                          })
                                          : t('redemptions.gift_paren')}
                                      </Text>
                                    )}
                                  </Space>

                                  {returned ? (
                                    <Tag bordered={false} style={{ margin: 0, fontSize: 11, background: 'var(--ant-color-fill-secondary)' }}>
                                      {spaceLog
                                        ? t('redemptions.status_revoked')
                                        : voucherLog
                                          ? t('redemptions.status_voided')
                                          : t('redemptions.status_returned')}
                                    </Tag>
                                  ) : (spaceLog || voucherLog || balanceLog) ? (
                                    <Popconfirm
                                      placement="topRight"
                                      title={spaceLog
                                        ? t('redemptions.pop_revoke_this_space')
                                        : voucherLog
                                          ? t('redemptions.pop_void_this_voucher')
                                          : legacy
                                            ? t('redemptions.pop_return_user_balance')
                                            : t('redemptions.pop_return_this_balance')}
                                      description={(
                                        <span style={{ display: 'block', width: 220, whiteSpace: 'normal' }}>
                                          {spaceLog
                                            ? t('redemptions.pop_desc_revoke_this_space')
                                            : voucherLog
                                              ? t('redemptions.pop_desc_void_this_voucher')
                                              : legacy
                                                ? t('redemptions.pop_desc_return_legacy')
                                                : t('redemptions.pop_desc_return_this_balance')}
                                        </span>
                                      )}
                                      okText={spaceLog ? t('redemptions.btn_revoke') : voucherLog ? t('redemptions.btn_void_voucher') : t('redemptions.btn_return')}
                                      cancelText={t('common.cancel')}
                                      okButtonProps={{ danger: true }}
                                      onConfirm={() => (spaceLog ? handleRevokeSpace : voucherLog ? handleRevokeVoucher : handleRefundBalance)(
                                        activeCodeLogs.id,
                                        legacy ? { user_id: person.user_id } : { log_id: use.id },
                                        spaceLog
                                          ? t('redemptions.msg_revoked_this_space')
                                          : voucherLog
                                            ? t('redemptions.msg_voided_this_voucher')
                                            : legacy
                                              ? t('redemptions.msg_returned_user_balance')
                                              : t('redemptions.msg_returned_this_balance'),
                                      )}
                                    >
                                      <Button danger size="small" type="link" style={{ padding: 0, height: 'auto', fontSize: 12 }}>
                                        {spaceLog
                                          ? t('redemptions.btn_revoke_this')
                                          : voucherLog
                                            ? t('redemptions.btn_void_voucher')
                                            : legacy ? t('redemptions.btn_return_user') : t('redemptions.btn_return_this')}
                                      </Button>
                                    </Popconfirm>
                                  ) : null}
                                </div>
                              );
                            })}
                          </div>
                        </div>
                      );
                    })}

                    {/* 分页器 */}
                    <div style={{ display: 'flex', justifyContent: 'flex-end', paddingTop: 8, paddingBottom: 8 }}>
                      <Pagination
                        size="small"
                        current={logDrawerPage}
                        pageSize={PAGE_SIZE}
                        total={filteredPeople.length}
                        showSizeChanger={false}
                        onChange={(page) => setLogDrawerPage(page)}
                        showTotal={(tot) => t('redemptions.total_users_count', { count: tot })}
                      />
                    </div>
                  </div>
                )}
              </>
            );
          })()}
        </Drawer>
      </Card>
    );
  }

  return (
    <Card variant="borderless">
      <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 16, flexWrap: 'wrap', gap: 12 }}>
        <Title level={2} style={{ margin: 0 }}>{t('redemptions.title')}</Title>
        <Space wrap>
          <Input.Search
            placeholder={t('redemptions.search_placeholder')}
            allowClear
            value={searchKeyword}
            onChange={(e) => {
              setSearchKeyword(e.target.value);
              if (!e.target.value) {
                handleSearch('');
              }
            }}
            onSearch={handleSearch}
            style={{ width: 260 }}
          />
          <Button type="primary" icon={<PlusOutlined />} onClick={() => navigate(`${location.pathname.replace(/\/$/, '')}/new`)}>
            {t('redemptions.add')}
          </Button>
        </Space>
      </div>

      <div
        style={{
          marginBottom: 24,
          padding: '12px 16px',
          borderRadius: 8,
          border: '1px solid var(--ant-color-border)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 16,
          flexWrap: 'wrap',
        }}
      >
        <div>
          <Text strong>{t('redemptions.feature_title')}</Text>
          <div>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('redemptions.feature_desc')}
            </Text>
          </div>
        </div>
        <Switch
          checked={enabled}
          loading={toggleLoading}
          onChange={handleToggleRedemption}
          checkedChildren={t('redemptions.switch_on')}
          unCheckedChildren={t('redemptions.switch_off')}
        />
      </div>

      <Table
        dataSource={groups}
        columns={groupColumns}
        rowKey="name"
        loading={loading}
        scroll={{ x: 'max-content' }}
        onChange={(_pagination, filters, _sorter, extra) => {
          if (extra.action === 'filter') {
            const raw = filters.code_type;
            const selected = raw && raw.length > 0 ? (raw[0] as string) : null;
            const newFilter = (selected === 'all' || !selected) ? null : selected;
            setCodeTypeFilter(newFilter);
            codeTypeFilterRef.current = newFilter;
            setCurrentPage(1);
            fetchGroups(1, pageSize, searchKeyword, newFilter);
          }
        }}
        pagination={listPagination({
          current: currentPage,
          pageSize,
          total,
          onChange: (page, size) => {
            setCurrentPage(page);
            setPageSize(size);
            fetchGroups(page, size, searchKeyword, codeTypeFilterRef.current);
          },
        })}
      />

    </Card>
  );
};

export default Redemptions;
