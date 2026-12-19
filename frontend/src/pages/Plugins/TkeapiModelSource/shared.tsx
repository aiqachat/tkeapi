/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Popover, Typography } from 'antd';
import type { ParsedDiscountScheduleSlot, ParsedPriceEntry } from './billingPricing';

const { Text } = Typography;

export interface TkeapiModelSource {
  id: number;
  source_code?: string;
  name: string;
  base_url: string;
  backup_base_urls?: string[];
  key_masked: string;
  has_key: boolean;
  has_llm_key: boolean;
  llm_key_masked: string;
  llm_key_verified: number;
  llm_token_id: number | null;
  llm_token_kid?: string;
  llm_token_name: string;
  llm_token_allowed_models: string[];
  llm_token_expires_at: string | null;
  managed_channel_config_id: number | null;
  managed_channel_id: number | null;
  currency_rate: number;
  currency_rate_mode: string;
  site_currency: string;
  site_currency_symbol?: string;
  currency_same: boolean;
  fx_live_rate: number | null;
  effective_currency_rate: number;
  auto_sync_interval_minutes: number;
  price_guard_mode: string;
  auto_price_sync?: number;
  min_balance_pause: number | null;
  paused_by_balance: number;
  default_access_mode?: number;
  default_user_groups?: string[];
  default_exclude_user_groups?: string[];
  mirror_enabled?: number;
  mirror_pricing_mode?: string;
  mirror_markup_value?: number;
  mirror_sync_metadata?: number;
  mirror_excluded_mids?: string[];
  mirror_empty_strike?: number;
  has_mirror_backup?: boolean;
  locked_by_mirror?: boolean;
  bound_count?: number;
  published_count: number;
  price_sync_count?: number;
  inverted_count: number;
  missing_count: number;
  remark: string;
  is_enabled: number;
  sort_order: number;
  remote_site_name: string;
  remote_user_id: string;
  remote_uid: string;
  remote_username: string;
  remote_level_name: string;
  remote_level_discount: number | null;
  remote_balance: number | null;
  remote_gift_balance: number | null;
  remote_credit_limit: number | null;
  remote_available_funds: number | null;
  remote_cash_in_arrears: number;
  remote_used_quota: number | null;
  remote_currency: string;
  remote_currency_symbol: string;
  remote_currency_unit: string;
  account_api_supported: number;
  model_count: number;
  last_sync_status: string;
  last_sync_error: string;
  last_synced_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface RemotePriceHistoryItem {
  id?: number;
  model_id?: number;
  mid?: string;
  model_key?: string;
  model_name?: string;
  provider_name?: string;
  type_name?: string;
  change_type?: string;
  change_summary?: string;
  previous_discount?: number | null;
  current_discount?: number | null;
  created_at?: string;
}

export interface LlmVerificationResult {
  supported: boolean;
  exists: boolean;
  same_account: boolean;
  usable: boolean;
  reason: string;
  token?: {
    id?: number;
    kid?: string | null;
    name: string;
    expires_at?: string | null;
    allowed_models?: string[];
    key_masked?: string;
  } | null;
}

export interface RemoteLlmTokenDetail {
  id?: number;
  kid?: string | null;
  name: string;
  key_masked: string;
  is_active: number;
  is_system_locked: boolean;
  quota_limit: number;
  quota_used: number;
  daily_quota_limit: number;
  daily_quota_used: number;
  weekly_quota_limit: number;
  weekly_quota_used: number;
  monthly_quota_limit: number;
  monthly_quota_used: number;
  usage_limit: number;
  usage_used: number;
  rpm_limit: number;
  rps_limit: number;
  expires_at?: string | null;
  allowed_models: string[];
  allowed_ips: string;
  last_used_at?: string | null;
  unavailable_reason?: string | null;
  supports_manage: boolean;
}

export interface RemoteLlmTokenDraft {
  name: string;
  is_active: boolean;
  quota_limit: number | null;
  daily_quota_limit: number | null;
  weekly_quota_limit: number | null;
  monthly_quota_limit: number | null;
  usage_limit: number | null;
  rpm_limit: number | null;
  rps_limit: number | null;
  expires_at: string;
  allowed_ips: string;
}

export interface CurrencyFxContext {
  site_currency: string;
  site_currency_symbol: string;
  remote_currency: string;
  currency_same: boolean;
  currency_rate_mode: string;
  fx_live_rate: number | null;
  effective_currency_rate: number;
}

export interface DomainTestResult {
  origin: string;
  is_primary: boolean;
  ok: boolean;
  latency_ms: number;
  model_count: number;
  account_uid?: string;
  account_match?: boolean;
  error?: string;
}

export interface TestConnectionResult {
  ok: boolean;
  origin: string;
  latency_ms: number;
  model_count: number;
  account_supported: boolean;
  warning: string;
  account: {
    site_name?: string;
    user_id?: string;
    uid?: string;
    username?: string;
    level_name?: string;
    level_discount?: number | null;
    balance?: number | null;
    gift_balance?: number | null;
    credit_limit?: number | null;
    available_funds?: number | null;
    cash_in_arrears?: boolean;
    currency?: string;
    currency_symbol?: string;
    currency_unit?: string;
  } | null;
  currency_fx?: CurrencyFxContext | null;
  llm_verification?: LlmVerificationResult | null;
  domain_results?: DomainTestResult[];
}

export interface UserLevelOption {
  id: number;
  name: string;
  group_key: string;
  is_default?: number;
  sort_order?: number;
}

export type BindingAccessMode = 1 | 2 | 3;

export interface SourceFormValues {
  name: string;
  base_url: string;
  backup_base_urls?: string[];
  account_api_key?: string;
  currency_rate?: number;
  currency_rate_mode: 'auto' | 'manual';
  auto_sync_interval_minutes: number;
  price_guard_mode: string;
  auto_price_sync: boolean;
  min_balance_pause?: number | null;
  remark?: string;
  sort_order: number;
  is_enabled: boolean;
}

export type DetailTab = 'models' | 'history';
export type SaleFilter = 'all' | 'published' | 'unpublished' | 'issues' | 'excluded';

export interface ActiveMirrorInfo {
  source_id: number;
  source_name: string;
  source_code: string;
}

export interface MirrorBackupSummary {
  unlisted_local_models: number;
  disabled_other_sources: number;
  disabled_manual_channels: number;
}

export interface MirrorPreviewResponse {
  active_mirror: ActiveMirrorInfo | null;
  local_listed_models_to_unlist: number;
  other_enabled_sources_count: number;
  other_enabled_source_names: string[];
  active_manual_channels_count: number;
  wildcard_manual_channels_count: number;
  has_backup_snapshot: boolean;
  backup_summary: MirrorBackupSummary;
}

export interface MirrorJobView {
  id: number;
  source_id: number;
  action: string;
  trigger_type: string;
  status: string;
  phase: string;
  total_items: number;
  processed_items: number;
  created_count: number;
  relisted_count: number;
  updated_count: number;
  delisted_count: number;
  excluded_count: number;
  skipped_count: number;
  cleared_local_models: number;
  disabled_other_sources: number;
  disabled_manual_channels: number;
  guard_triggered: number;
  error_message: string;
  warnings: string[];
  started_at: string | null;
  heartbeat_at: string | null;
  finished_at: string | null;
  created_at: string;
}

export interface MirrorStatusResponse {
  source_id: number;
  mirror_enabled: number;
  mirror_pricing_mode: string;
  mirror_markup_value: number;
  mirror_sync_metadata: number;
  mirror_excluded_mids: string[];
  mirror_empty_strike: number;
  auto_sync_interval_minutes: number;
  has_backup_snapshot: boolean;
  backup_summary: MirrorBackupSummary;
  active_mirror: ActiveMirrorInfo | null;
  active_job: MirrorJobView | null;
  recent_jobs: MirrorJobView[];
}

export function formatMirrorPhase(phase: string): string {
  switch (phase) {
    case 'queued':
      return '任务已入队，准备开始';
    case 'fetching':
      return '正在拉取源站账户与全量模型列表';
    case 'clearing_site':
      return '正在批量下架原有模型并停用其他模型源';
    case 'syncing_models':
      return '正在分批同步源站模型与定价';
    case 'delisting_removed':
      return '正在批量下架源站已移除模型';
    case 'restoring_backup':
      return '正在分批还原镜像前的站点状态';
    case 'refreshing_cache':
      return '正在刷新受管渠道与全局路由缓存';
    case 'aborted_guard':
      return '已触发防误杀熔断（暂停批量下架）';
    case 'done':
      return '同步完成';
    default:
      return phase || '处理中';
  }
}

export function formatMirrorAction(action: string): string {
  switch (action) {
    case 'enable_mirror':
      return '开启源站镜像';
    case 'switch_mirror':
      return '切换源站镜像';
    case 'disable_mirror':
      return '关闭镜像并还原';
    case 'sync_mirror':
      return '源站镜像同步';
    default:
      return action || '镜像任务';
  }
}

export const MIRROR_SYNC_INTERVAL_OPTIONS = [
  { label: '每 5 分钟', value: 5 },
  { label: '每 10 分钟', value: 10 },
  { label: '每 15 分钟', value: 15 },
  { label: '每 30 分钟（推荐）', value: 30 },
  { label: '每 60 分钟', value: 60 },
  { label: '每 4 小时', value: 240 },
  { label: '每 8 小时', value: 480 },
  { label: '每 12 小时', value: 720 },
  { label: '每 24 小时', value: 1440 },
];

export const PRICE_GUARD_LABELS: Record<string, string> = {
  warn: '仅预警',
  auto_raise: '自动提底价',
  auto_raise_both: '自动提底价和销售价',
  auto_pause: '自动暂停',
};

const AUTO_SYNC_INTERVAL_PRESETS = [30, 60, 240, 480, 720, 1440] as const;

export function formatAutoSyncInterval(minutes: number | null | undefined): string {
  const m = typeof minutes === 'number' && Number.isFinite(minutes) ? Math.floor(minutes) : 0;
  if (m <= 0) return '关闭（仅手动）';
  if (m > 60 && m % 60 === 0) return `每 ${m / 60} 小时`;
  return `每 ${m} 分钟`;
}

export type ModelAutoSyncValue = number | 'keep';

export function normalizeModelAutoSyncMinutes(raw: number | null | undefined): number {
  if (typeof raw !== 'number' || !Number.isFinite(raw)) return -1;
  const clean = Math.floor(raw);
  if (clean < 0) return -1;
  if (clean === 0) return 0;
  return Math.min(clean, 1440);
}

export function buildModelAutoSyncOptions(
  sourceSyncMinutes: number | null | undefined,
  savedModelMinutes?: number | null,
  includeKeep = false,
): Array<{ label: string; value: ModelAutoSyncValue }> {
  const srcMin =
    typeof sourceSyncMinutes === 'number' && Number.isFinite(sourceSyncMinutes)
      ? Math.floor(sourceSyncMinutes)
      : 0;
  const followLabel =
    srcMin > 0
      ? `跟随源站（${formatAutoSyncInterval(srcMin)}）`
      : '跟随源站（源站未开启）';
  const presetItems: Array<{ label: string; value: ModelAutoSyncValue }> =
    AUTO_SYNC_INTERVAL_PRESETS.map((val) => ({
      label: formatAutoSyncInterval(val),
      value: val,
    }));
  const saved = normalizeModelAutoSyncMinutes(savedModelMinutes);
  if (saved > 0 && !AUTO_SYNC_INTERVAL_PRESETS.includes(saved as (typeof AUTO_SYNC_INTERVAL_PRESETS)[number])) {
    presetItems.unshift({
      label: `${formatAutoSyncInterval(saved)}（当前配置）`,
      value: saved,
    });
  }
  return [
    ...(includeKeep ? [{ label: '保持各模型原设置', value: 'keep' as const }] : []),
    { label: followLabel, value: -1 },
    { label: '关闭（此模型不自动同步）', value: 0 },
    ...presetItems,
  ];
}

export function buildAutoSyncIntervalOptions(
  savedMinutes: number | null | undefined,
  patrolRequired: boolean,
): Array<{ label: string; value: number; disabled?: boolean }> {
  const base: Array<{ label: string; value: number; disabled?: boolean }> = [
    {
      label: patrolRequired ? '关闭（开启自动同步/护栏时不可关）' : '关闭（仅手动）',
      value: 0,
      disabled: patrolRequired,
    },
    ...AUTO_SYNC_INTERVAL_PRESETS.map((val) => ({
      label: formatAutoSyncInterval(val),
      value: val,
    })),
  ];
  const saved =
    typeof savedMinutes === 'number' && Number.isFinite(savedMinutes)
      ? Math.floor(savedMinutes)
      : 0;
  if (saved > 0 && !base.some((o) => o.value === saved)) {
    return [
      base[0],
      { label: `${formatAutoSyncInterval(saved)}（旧配置）`, value: saved },
      ...base.slice(1),
    ];
  }
  return base;
}

export type AutoRaiseBothMode = 0 | 1 | 2;

export function isPriceSyncMarkupMode(markupMode: string | undefined | null): boolean {
  return markupMode === 'sync';
}

export function isFormulaMarkupMode(markupMode: string | undefined | null): boolean {
  return markupMode === 'add' || markupMode === 'mul';
}

export function isAutoRaiseBothEffective(
  sourceGuardMode: string | undefined | null,
  markupMode: string | undefined | null,
  overrideMode: number | undefined | null,
): boolean {
  if (!isFormulaMarkupMode(markupMode)) return false;
  if (overrideMode === 1) return true;
  if (overrideMode === 2) return false;
  return sourceGuardMode === 'auto_raise_both';
}

export function normalizeSelectedUserGroupIds(
  rawIds: string[] | undefined | null,
  levels: UserLevelOption[],
): string[] {
  if (!Array.isArray(rawIds) || rawIds.length === 0) return [];
  if (levels.length === 0) {
    return Array.from(
      new Set(rawIds.map((v) => String(v ?? '').trim()).filter(Boolean)),
    );
  }
  const validByKey = new Map<string, string>();
  for (const lv of levels) {
    const idStr = String(lv.id);
    validByKey.set(idStr, idStr);
    if (lv.group_key) validByKey.set(lv.group_key, idStr);
  }
  const out: string[] = [];
  for (const raw of rawIds) {
    const trimmed = String(raw ?? '').trim();
    if (!trimmed) continue;
    const numeric = /^\d+$/.test(trimmed) ? String(Number(trimmed)) : trimmed;
    const hit = validByKey.get(trimmed) ?? validByKey.get(numeric);
    if (hit && !out.includes(hit)) {
      out.push(hit);
    }
  }
  return out;
}

export function formatUserGroupNames(
  ids: string[] | undefined | null,
  levels: UserLevelOption[],
  maxInline = 2,
): { shortText: string; fullText: string } {
  if (!Array.isArray(ids) || ids.length === 0) {
    return { shortText: '', fullText: '' };
  }
  const nameMap = new Map<string, string>();
  for (const lv of levels) {
    nameMap.set(String(lv.id), lv.name);
    if (lv.group_key) nameMap.set(lv.group_key, lv.name);
  }
  const names = ids.map((id) => nameMap.get(String(id)) || `组#${id}`);
  const fullText = names.join('、');
  const shortText =
    names.length <= maxInline
      ? names.join('/')
      : `${names.slice(0, maxInline).join('/')}等${names.length}组`;
  return { shortText, fullText };
}

export const BINDING_ACCESS_SEGMENT_OPTIONS: Array<{ label: string; value: BindingAccessMode }> = [
  { label: '全用户等级可用', value: 3 },
  { label: '指定用户等级', value: 1 },
  { label: '排除用户等级', value: 2 },
];

export function resolveBindingDirectAccessState(
  b:
    | {
        access_scope_mode?: number;
        user_groups?: string[];
        exclude_user_groups?: string[];
        effective_access_mode?: number;
        effective_user_groups?: string[];
        effective_exclude_user_groups?: string[];
      }
    | undefined,
  levels: UserLevelOption[],
): { mode: BindingAccessMode; groupIds: string[] } {
  if (!b) return { mode: 3, groupIds: [] };
  if (b.access_scope_mode === 1) {
    return { mode: 1, groupIds: normalizeSelectedUserGroupIds(b.user_groups, levels) };
  }
  if (b.access_scope_mode === 2) {
    return { mode: 2, groupIds: normalizeSelectedUserGroupIds(b.exclude_user_groups, levels) };
  }
  if (b.access_scope_mode === 3) {
    return { mode: 3, groupIds: [] };
  }
  if (b.effective_access_mode === 1 || b.effective_access_mode === -1) {
    return { mode: 1, groupIds: normalizeSelectedUserGroupIds(b.effective_user_groups, levels) };
  }
  if (b.effective_access_mode === 2) {
    return {
      mode: 2,
      groupIds: normalizeSelectedUserGroupIds(b.effective_exclude_user_groups, levels),
    };
  }
  return { mode: 3, groupIds: [] };
}

export function buildUserLevelSelectOptions(levels: UserLevelOption[]) {
  return levels.map((lv) => ({
    value: String(lv.id),
    label: lv.is_default === 1 ? `${lv.name}（默认）` : lv.name,
  }));
}

export function getAccessGroupsEmptyWarning(mode: number, ids: string[]): string | null {
  if ((mode !== 1 && mode !== 2) || ids.length > 0) return null;
  return mode === 1 ? '请选择至少一个允许使用的用户等级' : '请选择至少一个要排除的用户等级';
}

export function accessGroupNames(
  mode: number | undefined,
  allow: string[] | undefined | null,
  exclude: string[] | undefined | null,
  levels: UserLevelOption[],
  maxInline = 2,
): { shortText: string; fullText: string } {
  return formatUserGroupNames(mode === 1 ? allow : mode === 2 ? exclude : [], levels, maxInline);
}

export const WRONG_ACCOUNT_KEY_TYPE_MSG = '请使用站点设置用户账户高级接口密钥';

export function looksLikeApiRequestToken(raw: string): boolean {
  const stripped = raw.trim().replace(/^bearer\s+/i, '').trim();
  if (!stripped || stripped.startsWith('tb_acct_')) return false;
  if (/^(sk|pk|ak|rk|tk)[-_]/i.test(stripped)) return true;
  if (!/^[A-Za-z0-9_-]+$/.test(stripped)) return false;
  if (stripped.includes('-') || stripped.includes('_')) return true;
  return stripped.length >= 40 && stripped.length < 44;
}

export function isModelAllowedByToken(allowed: string[] | undefined, remoteModelId: string): boolean {
  if (!allowed || allowed.length === 0) return true;
  const cleaned = allowed.map((s) => s.trim()).filter(Boolean);
  if (cleaned.length === 0) return true;
  return cleaned.includes('*') || cleaned.includes(remoteModelId.trim());
}

export function extractApiError(err: unknown, fallback: string): string {
  if (err && typeof err === 'object') {
    const data = (
      err as {
        response?: {
          data?: {
            error?: string | { message?: unknown };
            message?: unknown;
          };
        };
      }
    ).response?.data;
    if (data) {
      if (typeof data.error === 'string' && data.error.trim()) return data.error;
      if (
        data.error &&
        typeof data.error === 'object' &&
        typeof data.error.message === 'string' &&
        data.error.message.trim()
      ) {
        return data.error.message;
      }
      if (typeof data.message === 'string' && data.message.trim()) return data.message;
    }
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === 'string' && msg.trim()) return msg;
  }
  return fallback;
}

export function formatMoney(v: number | null | undefined, symbol = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '--';
  const rounded = Math.round(v * 1000000) / 1000000;
  const text =
    Math.abs(rounded) >= 100
      ? rounded.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 4 })
      : Number(rounded.toFixed(6)).toString();
  return `${symbol}${text}`;
}

export function hasPositiveCreditLimit(v: number | null | undefined): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v > 0;
}

export function formatRate(v: number | null | undefined, symbol = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '--';
  const clean = Number(v.toFixed(6)).toString();
  return `${symbol}${clean}`;
}

export function formatDiscount(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '--';
  return `${Number(v.toFixed(4))}x`;
}

const WEEKDAY_LABELS: Record<number, string> = {
  0: '周日',
  1: '周一',
  2: '周二',
  3: '周三',
  4: '周四',
  5: '周五',
  6: '周六',
  7: '周日',
};

function formatScheduleDays(days: number[]): string {
  if (!days.length) return '每日';
  const uniq = Array.from(new Set(days)).sort((a, b) => a - b);
  if (uniq.length >= 7) return '每日';
  return uniq.map((d) => WEEKDAY_LABELS[d] || `周${d}`).join('、');
}

export interface PriceCurrencyFormatOptions {
  /** 跨币种换算倍率（本站货币模式下为有效汇率，源站货币或同币种为 1） */
  scale?: number;
  /** 是否处于跨币种折算为本站货币展示态 */
  converted?: boolean;
  /** 汇率说明文案（如 1 USD = 6.8 CNY），仅 converted 时在明细弹窗展示 */
  fxNote?: string;
}

function resolvePriceScale(scale?: number): number {
  return typeof scale === 'number' && Number.isFinite(scale) && scale > 0 ? scale : 1;
}

export function renderDiscountSchedulePopover(
  slots: ParsedDiscountScheduleSlot[],
  isLight: boolean,
): React.ReactNode {
  const borderColor = isLight ? 'rgba(0,0,0,0.08)' : 'rgba(255,255,255,0.1)';
  const muted = isLight ? 'rgba(0,0,0,0.52)' : 'rgba(255,255,255,0.58)';
  return (
    <div style={{ maxWidth: 'min(400px, calc(100vw - 48px))', overflowX: 'auto', fontSize: 12 }}>
      <table style={{ width: '100%', minWidth: 240, borderCollapse: 'collapse', fontVariantNumeric: 'tabular-nums' }}>
        <thead>
          <tr style={{ borderBottom: `1px solid ${borderColor}`, color: muted, textAlign: 'left' }}>
            <th style={{ padding: '4px 8px 6px 0', fontWeight: 500 }}>周期</th>
            <th style={{ padding: '4px 8px 6px', fontWeight: 500 }}>时段</th>
            <th style={{ padding: '4px 0 6px 8px', fontWeight: 600 }}>折扣</th>
          </tr>
        </thead>
        <tbody>
          {slots.map((slot, idx) => (
            <tr key={idx} style={{ borderBottom: `1px solid ${borderColor}` }}>
              <td style={{ padding: '5px 8px 5px 0' }}>{formatScheduleDays(slot.days)}</td>
              <td style={{ padding: '5px 8px', whiteSpace: 'nowrap' }}>
                {slot.all_day ? '全天' : `${slot.start || '--'} ~ ${slot.end || '--'}`}
              </td>
              <td style={{ padding: '5px 0 5px 8px', fontWeight: 600, whiteSpace: 'nowrap' }}>
                {formatDiscount(slot.global_discount)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const INLINE_MAX_PRICE_LINES = 3;

export function renderPriceEntriesPopover(
  entries: ParsedPriceEntry[],
  symbol: string,
  isLight: boolean,
  options?: PriceCurrencyFormatOptions,
): React.ReactNode {
  const scale = resolvePriceScale(options?.scale);
  const converted = Boolean(options?.converted);
  const borderColor = isLight ? '#e4e4e7' : '#27272a';
  const muted = isLight ? '#71717a' : '#a1a1aa';
  return (
    <div style={{ maxHeight: 340, overflow: 'auto', maxWidth: 'calc(100vw - 48px)' }}>
      {converted && options?.fxNote ? (
        <div style={{ fontSize: 11, color: muted, marginBottom: 6 }}>
          已按汇率 {options.fxNote} 折算为本站货币
        </div>
      ) : null}
      <table
        style={{
          width: '100%',
          minWidth: 300,
          borderCollapse: 'collapse',
          fontSize: 12,
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        <thead>
          <tr style={{ borderBottom: `1px solid ${borderColor}`, color: muted, textAlign: 'left' }}>
            <th style={{ padding: '4px 8px 6px 0', fontWeight: 500 }}>计费项 / 规格</th>
            <th style={{ padding: '4px 8px 6px', fontWeight: 500 }}>
              {converted ? '折算原价' : '上游原价'}
            </th>
            <th style={{ padding: '4px 8px 6px', fontWeight: 500 }}>折扣</th>
            <th style={{ padding: '4px 0 6px 8px', fontWeight: 600 }}>实际拿货价</th>
          </tr>
        </thead>
        <tbody>
          {entries.map((entry, idx) => {
            const rawScaled = entry.rawPrice * scale;
            const effVal = rawScaled * entry.effectiveDiscount;
            return (
              <tr key={`${entry.label}-${idx}`} style={{ borderBottom: `1px solid ${borderColor}` }}>
                <td style={{ padding: '5px 8px 5px 0' }}>{entry.label}</td>
                <td style={{ padding: '5px 8px', whiteSpace: 'nowrap' }}>
                  {formatRate(rawScaled, symbol)}
                  <span style={{ color: muted, fontSize: 11 }}>{entry.unit}</span>
                </td>
                <td style={{ padding: '5px 8px', whiteSpace: 'nowrap', color: muted }}>
                  {formatDiscount(entry.effectiveDiscount)}
                </td>
                <td style={{ padding: '5px 0 5px 8px', whiteSpace: 'nowrap', fontWeight: 600 }}>
                  {formatRate(effVal, symbol)}
                  <span style={{ color: muted, fontSize: 11, fontWeight: 400 }}>{entry.unit}</span>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/** 紧凑合并展示「实际拿货价 + 划线原价」，最多内联 3 行，超出通过 Popover 展开完整对照表 */
export function renderCompactPriceList(
  entries: ParsedPriceEntry[],
  symbol: string,
  isLight: boolean,
  options?: PriceCurrencyFormatOptions,
): React.ReactNode {
  if (entries.length === 0) {
    return (
      <Text type="secondary" style={{ fontSize: 12 }}>
        未配置计费
      </Text>
    );
  }
  const scale = resolvePriceScale(options?.scale);
  const muted = isLight ? '#71717a' : '#a1a1aa';
  const visible = entries.slice(0, INLINE_MAX_PRICE_LINES);
  const restCount = entries.length - visible.length;
  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'flex-start',
        gap: 1,
        fontVariantNumeric: 'tabular-nums',
        fontSize: 11.5,
        lineHeight: 1.3,
      }}
    >
      <div
        style={{
          display: 'inline-grid',
          gridTemplateColumns: 'minmax(44px, auto) auto',
          columnGap: 12,
          rowGap: 1,
          alignItems: 'baseline',
        }}
      >
        {visible.map((entry, idx) => {
          const rawScaled = entry.rawPrice * scale;
          const effVal = rawScaled * entry.effectiveDiscount;
          const discounted = Math.abs(entry.effectiveDiscount - 1) > 1e-6;
          return (
            <React.Fragment key={`${entry.label}-${idx}`}>
              <span
                style={{
                  color: muted,
                  fontSize: 11.5,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  maxWidth: 130,
                }}
                title={entry.label}
              >
                {entry.label}
              </span>
              <span style={{ display: 'inline-flex', alignItems: 'baseline', gap: 5, whiteSpace: 'nowrap' }}>
                <span style={{ color: muted }}>
                  {formatRate(effVal, symbol)}
                  <span style={{ fontSize: 10.5 }}>{entry.unit}</span>
                </span>
                {discounted ? (
                  <span
                    style={{
                      color: muted,
                      fontSize: 10.5,
                      textDecoration: 'line-through',
                      opacity: 0.75,
                    }}
                  >
                    {formatRate(rawScaled, symbol)}
                  </span>
                ) : null}
              </span>
            </React.Fragment>
          );
        })}
      </div>
      {restCount > 0 ? (
        <Popover
          trigger="click"
          title={`完整价格明细（共 ${entries.length} 项）`}
          content={renderPriceEntriesPopover(entries, symbol, isLight, options)}
        >
          <button
            type="button"
            style={{
              background: 'transparent',
              border: 'none',
              padding: 0,
              marginTop: 1,
              cursor: 'pointer',
              fontSize: 11,
              color: muted,
              textDecoration: 'underline',
              textUnderlineOffset: 2,
              width: 'fit-content',
            }}
          >
            +{restCount} 项明细
          </button>
        </Popover>
      ) : null}
    </div>
  );
}

export function statusDotColor(source: TkeapiModelSource): string {
  if (source.is_enabled === 0) return '#9ca3af';
  if (source.last_sync_status === 'ok') return '#22c55e';
  if (source.last_sync_status === 'partial') return '#f59e0b';
  if (source.last_sync_status === 'error') return '#ef4444';
  return '#9ca3af';
}



const UNAVAILABLE_TOKEN_REASONS = new Set([
  'expired',
  'disabled',
  'arrears',
  'no_funds',
  'quota_exceeded',
  'quota_total',
  'quota_daily',
  'quota_weekly',
  'quota_monthly',
  'quota_count',
  'usage_limit',
  'inactive_30d',
]);

/** 与后端 `is_remote_token_detail_usable` 同源：统一判定插件专用调用密钥是否处于可用态 */
export function isRemoteLlmTokenUsable(detail: RemoteLlmTokenDetail): boolean {
  if (detail.is_active !== 1) return false;
  if (detail.unavailable_reason && UNAVAILABLE_TOKEN_REASONS.has(detail.unavailable_reason.trim())) {
    return false;
  }
  if (detail.quota_limit >= 0 && detail.quota_used >= detail.quota_limit - 1e-9) {
    return false;
  }
  if (detail.daily_quota_limit >= 0 && detail.daily_quota_used >= detail.daily_quota_limit - 1e-9) {
    return false;
  }
  if (detail.weekly_quota_limit >= 0 && detail.weekly_quota_used >= detail.weekly_quota_limit - 1e-9) {
    return false;
  }
  if (detail.monthly_quota_limit >= 0 && detail.monthly_quota_used >= detail.monthly_quota_limit - 1e-9) {
    return false;
  }
  if (detail.usage_limit >= 0 && detail.usage_used >= detail.usage_limit) {
    return false;
  }
  if (detail.expires_at) {
    const normalized = detail.expires_at
      .trim()
      .replace(
        /\s*\((?:UTC|GMT)([+-]\d{1,2})(?::?(\d{2}))?\)\s*$/i,
        (_, h: string, m?: string) => `${h[0]}${h.slice(1).padStart(2, '0')}:${m || '00'}`,
      )
      .replace(/\s*\((?:UTC|GMT)\)\s*$/i, 'Z');
    const expMs = Date.parse(normalized);
    if (Number.isFinite(expMs) && expMs < Date.now()) {
      return false;
    }
  }
  return true;
}

export function createShadcnUiTokens(isLight: boolean) {
  // shadcn / zinc 黑白灰语义令牌（与全站 frontend/src/theme/tokens.ts 保持一致）
  const ui = isLight
    ? {
        surface: '#ffffff',
        surfaceSubtle: '#fafafa',
        surfaceMuted: '#f4f4f5',
        surfaceHover: '#f4f4f5',
        border: '#e4e4e7',
        borderStrong: '#d4d4d8',
        text: '#09090b',
        textSecondary: '#52525b',
        textMuted: '#71717a',
        activeBg: '#18181b',
        activeText: '#fafafa',
        activeSub: 'rgba(250, 250, 250, 0.72)',
        badgeBg: '#f4f4f5',
        badgeBorder: '#e4e4e7',
        badgeText: '#18181b',
        okBg: 'rgba(16, 185, 129, 0.08)',
        okBorder: 'rgba(16, 185, 129, 0.24)',
        okText: '#059669',
        okDot: '#10b981',
        warnBg: 'rgba(245, 158, 11, 0.08)',
        warnBorder: 'rgba(245, 158, 11, 0.26)',
        warnText: '#b45309',
        warnDot: '#f59e0b',
        errBg: 'rgba(239, 68, 68, 0.08)',
        errBorder: 'rgba(239, 68, 68, 0.24)',
        errText: '#dc2626',
        errDot: '#ef4444',
        infoBg: 'rgba(37, 99, 235, 0.08)',
        infoBorder: 'rgba(37, 99, 235, 0.24)',
        infoText: '#1d4ed8',
      }
    : {
        surface: '#141414',
        surfaceSubtle: '#18181b',
        surfaceMuted: '#1f1f23',
        surfaceHover: 'rgba(255, 255, 255, 0.03)',
        border: '#27272a',
        borderStrong: '#3f3f46',
        text: '#fafafa',
        textSecondary: '#a1a1aa',
        textMuted: '#71717a',
        activeBg: '#fafafa',
        activeText: '#09090b',
        activeSub: 'rgba(9, 9, 11, 0.65)',
        badgeBg: '#1c1c20',
        badgeBorder: '#27272a',
        badgeText: '#e4e4e7',
        okBg: 'rgba(16, 185, 129, 0.12)',
        okBorder: 'rgba(16, 185, 129, 0.28)',
        okText: '#34d399',
        okDot: '#10b981',
        warnBg: 'rgba(245, 158, 11, 0.12)',
        warnBorder: 'rgba(245, 158, 11, 0.28)',
        warnText: '#fbbf24',
        warnDot: '#f59e0b',
        errBg: 'rgba(239, 68, 68, 0.12)',
        errBorder: 'rgba(239, 68, 68, 0.28)',
        errText: '#f87171',
        errDot: '#ef4444',
        infoBg: 'rgba(59, 130, 246, 0.14)',
        infoBorder: 'rgba(59, 130, 246, 0.30)',
        infoText: '#60a5fa',
      };

  return {
    ...ui,
    mono: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
  };
}

export type ShadcnUiTokens = ReturnType<typeof createShadcnUiTokens>;
