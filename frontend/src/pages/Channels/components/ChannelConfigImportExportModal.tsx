/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import i18n from '../../../i18n';
import {
  Alert,
  Button,
  Modal,
  Radio,
  Segmented,
  Space,
  Switch,
  Table,
  Tag,
  Tooltip,
  Typography,
  Upload,
  message,
} from 'antd';
import type { ColumnsType } from 'antd/es/table';
import {
  CheckCircleOutlined,
  DeleteOutlined,
  DownloadOutlined,
  ExclamationCircleOutlined,
  FileTextOutlined,
  InboxOutlined,
  LockOutlined,
  SafetyCertificateOutlined,
  UnlockOutlined,
} from '@ant-design/icons';
import dayjs from 'dayjs';
import { adminRequest as request } from '../../../utils/request';
import { usePlainTokenAction } from '../../../components/usePlainTokenAction';
import { buildSensitiveGuardHeaders } from '../../../utils/tokenSecret';
import useSettingsStore from '../../../store/settings';
import { validateQuotaHierarchy } from '../../../utils/quotaPeriod';
import type { ChannelCategory, ChannelConfig } from '../../../types';

const { Text } = Typography;

type ImportMode = 'upsert' | 'create_only';
type ExportScope = 'selected' | 'filtered' | 'all';
type FieldPreset = 'common' | 'full';

const COLUMN_SPECS = [
  { key: 'yid', headerKey: 'channels.csv_col_yid', header: '预设YID', common: true, aliases: ['yid', '预设yid', '渠道yid'] },
  { key: 'name', headerKey: 'channels.csv_col_name', header: '配置名称*', common: true, aliases: ['name', '配置名称', '渠道名称', '名称'] },
  { key: 'base_url', headerKey: 'channels.csv_col_base_url', header: '端点地址*', common: true, aliases: ['base_url', 'baseurl', '端点地址', '端点基础地址', '接口地址', '地址'] },
  { key: 'backup_base_urls', headerKey: 'channels.csv_col_backup_base_urls', header: '备用地址', common: false, aliases: ['backup_base_urls', 'backup_urls', '备用地址', '备用域名', '多域名'] },
  { key: 'api_key', headerKey: 'channels.csv_col_api_key', header: '鉴权密钥', common: true, aliases: ['api_key', 'apikey', 'key', '鉴权密钥', '请求鉴权密钥', '密钥'] },
  { key: 'provider_type', headerKey: 'channels.csv_col_provider_type', header: '服务商', common: true, aliases: ['provider_type', 'provider', '服务商', '服务商类型', '服务商类型(模型广场展示)'] },
  { key: 'categories', headerKey: 'channels.csv_col_categories', header: '上游分类', common: true, aliases: ['categories', 'category', 'category_names', '上游分类', '分类'] },
  { key: 'upstream_system', headerKey: 'channels.csv_col_upstream_system', header: '上游系统', common: true, aliases: ['upstream_system', '上游系统', '系统类型'] },
  { key: 'rate', headerKey: 'channels.csv_col_rate', header: '渠道倍率', common: true, aliases: ['rate', '渠道倍率', '倍率'] },
  { key: 'priority', headerKey: 'channels.csv_col_priority', header: '默认优先级', common: true, aliases: ['priority', '默认优先级', '优先级'] },
  { key: 'weight', headerKey: 'channels.csv_col_weight', header: '默认权重', common: true, aliases: ['weight', '默认权重', '权重'] },
  { key: 'status', headerKey: 'common.status', header: '状态', common: true, aliases: ['status', '状态', '启用状态'] },
  { key: 'remark', headerKey: 'upstreams.remark', header: '备注', common: true, aliases: ['remark', '备注', '备注说明'] },
  { key: 'sort_order', headerKey: 'channels.col_sort_order', header: '页面排序', common: false, aliases: ['sort_order', '页面排序', '排序'] },
  { key: 'quota_limit', headerKey: 'channels.csv_col_quota_limit', header: '总额度', common: false, aliases: ['quota_limit', '总额度', '总额度限额'] },
  { key: 'monthly_quota_limit', headerKey: 'channels.csv_col_monthly_quota', header: '月额度', common: false, aliases: ['monthly_quota_limit', '月额度', '月额度限额'] },
  { key: 'weekly_quota_limit', headerKey: 'channels.csv_col_weekly_quota', header: '周额度', common: false, aliases: ['weekly_quota_limit', '周额度', '周额度限额'] },
  { key: 'daily_quota_limit', headerKey: 'channels.csv_col_daily_quota', header: '日额度', common: false, aliases: ['daily_quota_limit', '日额度', '日额度限额'] },
  { key: 'quota_billing_mode', headerKey: 'channels.csv_col_quota_billing_mode', header: '额度统计方式', common: false, aliases: ['quota_billing_mode', '额度统计方式', '统计方式'] },
  { key: 'upstream_group', headerKey: 'channels.csv_col_upstream_group', header: '同步分组', common: false, aliases: ['upstream_group', '同步分组', '同步分组倍率', '上游分组'] },
  { key: 'upstream_currency', headerKey: 'channels.csv_col_upstream_currency', header: '上游货币', common: false, aliases: ['upstream_currency', '上游货币', '上游计价货币'] },
  { key: 'site_currency', headerKey: 'channels.csv_col_site_currency', header: '本站货币', common: false, aliases: ['site_currency', '本站货币', '本站计价货币'] },
  { key: 'upstream_currency_rate', headerKey: 'channels.csv_col_currency_rate', header: '换算汇率', common: false, aliases: ['upstream_currency_rate', '换算汇率', '汇率'] },
  { key: 'upstream_sync_interval_minutes', headerKey: 'channels.csv_col_sync_interval', header: '同步间隔分钟', common: false, aliases: ['upstream_sync_interval_minutes', '同步间隔分钟', '同步间隔', '同步间隔(分钟)', '同步间隔（分钟）'] },
  { key: 'upstream_sync_rate_add', headerKey: 'channels.csv_col_rate_add', header: '倍率增量', common: false, aliases: ['upstream_sync_rate_add', '倍率增量', '同步后叠加增量'] },
  { key: 'upstream_sync_mode', headerKey: 'channels.csv_col_sync_mode', header: '倍率同步模式', common: false, aliases: ['upstream_sync_mode', '倍率同步模式', '同步模式'] },
  { key: 'upstream_user_id', headerKey: 'channels.csv_col_upstream_user_id', header: '上游用户ID', common: false, aliases: ['upstream_user_id', '上游用户id'] },
  { key: 'upstream_access_token', headerKey: 'channels.csv_col_access_token', header: '系统访问令牌', common: false, aliases: ['upstream_access_token', '系统访问令牌', '访问令牌'] },
  { key: 'volc_ak', headerKey: 'channels.csv_col_volc_ak', header: '火山AK', common: false, aliases: ['volc_ak', '火山ak', 'accesskeyid'] },
  { key: 'volc_sk', headerKey: 'channels.csv_col_volc_sk', header: '火山SK', common: false, aliases: ['volc_sk', '火山sk', 'secretaccesskey'] },
] as const;

type ColumnFieldKey = (typeof COLUMN_SPECS)[number]['key'];

const KNOWN_UPSTREAM_SYSTEMS = ['兼容', '官方', 'newapi', 'Tkeapi', 'akeapi', '火山引擎', '阿里云'];

const PASSTHROUGH_STRING_COLS = [
  'provider_type',
  'remark',
  'upstream_group',
  'upstream_currency',
  'site_currency',
  'upstream_user_id',
  'upstream_access_token',
  'volc_ak',
  'volc_sk',
] as const;

function normalizeHeaderToken(raw: string): string {
  return raw
    .replace(/^\uFEFF/, '')
    .trim()
    .replace(/\*+$/g, '')
    .replace(/\s+/g, '')
    .toLowerCase();
}

const HEADER_ALIAS_MAP: Map<string, ColumnFieldKey> = (() => {
  const map = new Map<string, ColumnFieldKey>();
  for (const spec of COLUMN_SPECS) {
    map.set(normalizeHeaderToken(spec.header), spec.key);
    for (const alias of spec.aliases) {
      map.set(normalizeHeaderToken(alias), spec.key);
    }
  }
  return map;
})();

function resolveHeaderAlias(raw: string): ColumnFieldKey | undefined {
  const token = normalizeHeaderToken(raw);
  const direct = HEADER_ALIAS_MAP.get(token);
  if (direct) return direct;
  const matched = COLUMN_SPECS.find((s) => normalizeHeaderToken(i18n.t(s.headerKey, s.header)) === token);
  return matched?.key;
}

function csvEscape(val: string | number | null | undefined): string {
  const s = val == null ? '' : String(val);
  if (s === '') return '';
  return /["\n\r,]/.test(s) || s.trim() !== s ? `"${s.replace(/"/g, '""')}"` : s;
}

function buildCsvContent(headers: string[], rows: (string | number | null | undefined)[][]): string {
  const lines = [headers.map(csvEscape).join(','), ...rows.map((r) => r.map(csvEscape).join(','))];
  return `\uFEFF${lines.join('\r\n')}`;
}

function triggerCsvDownload(filename: string, content: string) {
  const blob = new Blob([content], { type: 'text/csv;charset=utf-8;' });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  URL.revokeObjectURL(url);
}

/** 标准 RFC 4180 CSV 状态机解析（支持字段内逗号、双引号转义与跨行文本） */
function parseCsvMatrix(rawText: string): { rows: string[][]; rowLineNumbers: number[] } {
  const text = rawText.replace(/^\uFEFF/, '');
  const rows: string[][] = [];
  const rowLineNumbers: number[] = [];
  let currentRow: string[] = [];
  let currentCell = '';
  let inQuotes = false;
  let lineNo = 1;
  let rowStartLine = 1;

  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          currentCell += '"';
          i += 1;
        } else {
          inQuotes = false;
        }
      } else {
        if (ch === '\n' || (ch === '\r' && text[i + 1] !== '\n')) lineNo += 1;
        currentCell += ch;
      }
      continue;
    }

    if (ch === '"' && currentCell === '') {
      inQuotes = true;
    } else if (ch === ',') {
      currentRow.push(currentCell);
      currentCell = '';
    } else if (ch === '\r' || ch === '\n') {
      if (ch === '\r' && text[i + 1] === '\n') i += 1;
      currentRow.push(currentCell);
      currentCell = '';
      if (currentRow.some((cell) => cell.trim() !== '')) {
        rows.push(currentRow);
        rowLineNumbers.push(rowStartLine);
      }
      currentRow = [];
      lineNo += 1;
      rowStartLine = lineNo;
    } else {
      currentCell += ch;
    }
  }

  if (currentCell !== '' || currentRow.length > 0) {
    currentRow.push(currentCell);
    if (currentRow.some((cell) => cell.trim() !== '')) {
      rows.push(currentRow);
      rowLineNumbers.push(rowStartLine);
    }
  }

  return { rows, rowLineNumbers };
}

/** 优先按 UTF-8 严格解码，失败时自动回退 GB18030 以兼容 Windows Excel / WPS 导出的中文 CSV */
async function decodeCsvFileBuffer(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(buffer);
  } catch {
    return new TextDecoder('gb18030').decode(buffer);
  }
}

/** 密钥安全脱敏输出（含 ****** 掩码导回时后端会自动保留线上原密钥，避免误覆盖） */
function maskSecret(raw?: string | null): string {
  const s = (raw || '').trim();
  if (!s || s.includes('******')) return s;
  const chars = Array.from(s);
  return chars.length > 8 ? `${chars.slice(0, 4).join('')}******${chars.slice(-4).join('')}` : '******';
}

function normalizeUpstreamSystemInput(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) return '';
  return KNOWN_UPSTREAM_SYSTEMS.find((item) => item.toLowerCase() === trimmed.toLowerCase()) ?? null;
}

function parseStatusCell(raw: string): { value?: number; error?: string } {
  const trimmed = raw.trim();
  if (!trimmed) return {};
  const lower = trimmed.toLowerCase();
  if (['1', '启用', '激活', '开启', '正常', '是', 'true', 'active', 'enabled'].includes(lower)) {
    return { value: 1 };
  }
  if (['0', '禁用', '停用', '关闭', '否', 'false', 'disabled'].includes(lower)) {
    return { value: 0 };
  }
  return { error: i18n.t('channels.csv_err_invalid_status', '状态「{{value}}」无效（请填 1/启用 或 0/禁用）', { value: trimmed }) };
}

function parseQuotaCell(label: string, raw: string): { value?: number; error?: string } {
  const trimmed = raw.trim();
  if (!trimmed || ['-1', '无限', '无限额', '不限', '不限制'].includes(trimmed)) {
    return { value: -1 };
  }
  const num = Number(trimmed);
  if (!Number.isFinite(num) || (num < 0 && num !== -1)) {
    return { error: i18n.t('channels.csv_err_invalid_quota', '{{label}}「{{value}}」无效（请填非负数字，不限额留空或填 -1）', { label, value: trimmed }) };
  }
  return { value: num };
}

function parseNumberCell(
  label: string,
  raw: string,
  opts: { integer?: boolean; min?: number; max?: number; gtZero?: boolean },
): { value?: number; error?: string } {
  const trimmed = raw.trim();
  if (!trimmed) return {};
  const num = Number(trimmed);
  if (!Number.isFinite(num)) return { error: i18n.t('channels.csv_err_not_number', '{{label}}「{{value}}」不是有效数字', { label, value: trimmed }) };
  if (opts.integer && !Number.isInteger(num)) return { error: i18n.t('channels.csv_err_must_integer', '{{label}}「{{value}}」必须为整数', { label, value: trimmed }) };
  if (opts.gtZero && num <= 0) return { error: i18n.t('channels.csv_err_gt_zero', '{{label}}必须大于 0', { label }) };
  if (opts.min !== undefined && num < opts.min) return { error: i18n.t('channels.csv_err_min', '{{label}}不能小于 {{min}}', { label, min: opts.min }) };
  if (opts.max !== undefined && num > opts.max) return { error: i18n.t('channels.csv_err_max', '{{label}}不能大于 {{max}}', { label, max: opts.max }) };
  return { value: num };
}

interface RawParsedRow {
  uid: string;
  rowNumber: number;
  cells: Partial<Record<ColumnFieldKey, string>>;
}

type ImportApiItemPayload = {
  row_number: number;
  name: string;
  base_url: string;
  backup_base_urls?: string[];
  category_names?: string[];
} & Partial<Record<Exclude<ColumnFieldKey, 'name' | 'base_url' | 'backup_base_urls' | 'categories'>, string | number>>;

interface EvaluatedImportRow {
  uid: string;
  rowNumber: number;
  action: 'create' | 'update';
  yid: string;
  name: string;
  baseUrl: string;
  providerType: string;
  categories: string[];
  keyState: 'provided' | 'preserve' | 'empty';
  rateDisplay: number;
  priorityDisplay: number;
  weightDisplay: number;
  statusDisplay: number;
  errors: string[];
  payload: ImportApiItemPayload;
}

function getSpecsByPreset(preset: FieldPreset) {
  return preset === 'common' ? COLUMN_SPECS.filter((s) => s.common) : COLUMN_SPECS;
}

function downloadTemplateCsv(preset: FieldPreset) {
  const specs = getSpecsByPreset(preset);
  const sample1: Partial<Record<ColumnFieldKey, string | number>> = {
    name: i18n.t('channels.csv_sample1_name', 'OpenAI 主力池-01'),
    base_url: 'https://api.openai.com',
    api_key: 'sk-your-real-api-key-1',
    provider_type: 'OpenAI',
    categories: i18n.t('channels.csv_sample1_categories', '主力渠道|海外节点'),
    upstream_system: 'newapi',
    rate: 1,
    priority: 10,
    weight: 1,
    status: i18n.t('channels.status_enabled', '启用'),
    remark: i18n.t('channels.csv_sample1_remark', '示例：YID留空为新增，多分类用 | 分隔'),
    sort_order: 0,
    quota_limit: -1,
    monthly_quota_limit: -1,
    weekly_quota_limit: -1,
    daily_quota_limit: -1,
    quota_billing_mode: 'discounted',
    upstream_group: 'default',
    upstream_currency: 'CNY',
    site_currency: 'USD',
    upstream_currency_rate: 7.2,
    upstream_sync_interval_minutes: 0,
    upstream_sync_rate_add: 0,
    upstream_sync_mode: 'apply',
  };
  const sample2: Partial<Record<ColumnFieldKey, string | number>> = {
    name: i18n.t('channels.csv_sample2_name', '火山方舟主账号'),
    base_url: 'https://ark.cn-beijing.volces.com',
    api_key: 'your-ark-api-key',
    provider_type: '火山引擎',
    categories: i18n.t('channels.csv_sample2_categories', '国内节点'),
    upstream_system: '火山引擎',
    rate: 1,
    priority: 5,
    weight: 1,
    status: i18n.t('channels.status_enabled', '启用'),
    remark: i18n.t('channels.csv_sample2_remark', '示例：上传前可删除示例行'),
    sort_order: 0,
    quota_limit: -1,
    monthly_quota_limit: -1,
    weekly_quota_limit: -1,
    daily_quota_limit: -1,
    quota_billing_mode: 'discounted',
    upstream_currency_rate: 1,
    upstream_sync_interval_minutes: 0,
    upstream_sync_rate_add: 0,
    upstream_sync_mode: 'apply',
  };

  const rows = [sample1, sample2].map((sample) => specs.map((s) => sample[s.key] ?? ''));
  const filename =
    preset === 'common'
      ? i18n.t('channels.csv_template_common_filename', '上游渠道配置预设-常用导入模板.csv')
      : i18n.t('channels.csv_template_full_filename', '上游渠道配置预设-完整字段模板.csv');
  triggerCsvDownload(
    filename,
    buildCsvContent(
      specs.map((s) => i18n.t(s.headerKey, s.header)),
      rows,
    ),
  );
}

interface ExportModalProps {
  open: boolean;
  onClose: () => void;
  configs: ChannelConfig[];
  filteredConfigs: ChannelConfig[];
  selectedRowKeys: React.Key[];
  categories: ChannelCategory[];
  canExportPlainSecrets: boolean;
  isLight: boolean;
}

export const ChannelConfigExportModal: React.FC<ExportModalProps> = ({
  open,
  onClose,
  configs,
  filteredConfigs,
  selectedRowKeys,
  categories,
  canExportPlainSecrets,
  isLight,
}) => {
  const { t } = useTranslation();
  const settings = useSettingsStore((s) => s.settings);
  const { runWithTotpRetry, fetchingPlain, totpModal } = usePlainTokenAction();
  const sudoMinutes = settings?.login?.totp_sudo_minutes ?? 15;
  const [customScope, setCustomScope] = useState<ExportScope | null>(null);
  const [fieldPreset, setFieldPreset] = useState<FieldPreset>('common');
  const [includeSecrets, setIncludeSecrets] = useState(false);

  const selectedConfigs = useMemo(() => {
    const selectedSet = new Set(selectedRowKeys.map((k) => Number(k)));
    return configs.filter((c) => selectedSet.has(c.id));
  }, [configs, selectedRowKeys]);

  const defaultScope: ExportScope =
    selectedConfigs.length > 0
      ? 'selected'
      : filteredConfigs.length < configs.length && filteredConfigs.length > 0
        ? 'filtered'
        : 'all';

  const scope: ExportScope =
    customScope === 'selected' && selectedConfigs.length === 0
      ? defaultScope
      : customScope ?? defaultScope;

  const handleClose = () => {
    setCustomScope(null);
    setIncludeSecrets(false);
    onClose();
  };

  const categoryNameMap = useMemo(
    () => new Map(categories.map((c) => [c.id, c.name])),
    [categories],
  );

  const targetList =
    scope === 'selected' ? selectedConfigs : scope === 'filtered' ? filteredConfigs : configs;

  const handleExport = async () => {
    if (targetList.length === 0 || fetchingPlain) {
      if (targetList.length === 0) {
        message.warning(t('channels.export_empty_scope', '当前范围无可导出数据'));
      }
      return;
    }

    const specs = getSpecsByPreset(fieldPreset);
    const plain = canExportPlainSecrets && includeSecrets;
    type PlainSecretsEntry = {
      api_key?: string;
      upstream_access_token?: string;
      volc_ak?: string;
      volc_sk?: string;
    };

    const emitCsv = (secretMap?: Record<string, PlainSecretsEntry>) => {
      const fmtSecret = (val?: string | null, plainOverride?: string) =>
        plain ? (plainOverride ?? val ?? '') : maskSecret(val);
      const fmtQuota = (v?: number | null) => (v == null || v < 0 ? '' : v);

      const rows = targetList.map((cfg) => {
        const plainRow = secretMap?.[String(cfg.id)];
        const catIds =
          Array.isArray(cfg.category_ids) && cfg.category_ids.length > 0
            ? cfg.category_ids
            : cfg.category_id && cfg.category_id > 0
              ? [cfg.category_id]
              : [];
        const catNames = catIds
          .map((id) => categoryNameMap.get(id))
          .filter((n): n is string => Boolean(n))
          .join('|');

        const valueByCol: Record<ColumnFieldKey, string | number> = {
          yid: cfg.yid || '',
          name: cfg.name || '',
          base_url: cfg.base_url || '',
          backup_base_urls: Array.isArray(cfg.backup_base_urls) ? cfg.backup_base_urls.join('|') : '',
          api_key: fmtSecret(cfg.api_key, plainRow?.api_key),
          provider_type: cfg.provider_type || '',
          categories: catNames,
          upstream_system: cfg.upstream_system || '',
          rate: cfg.rate ?? 1,
          priority: cfg.priority ?? 0,
          weight: cfg.weight ?? 1,
          status: (cfg.status ?? 1) === 0 ? t('channels.status_disabled', '禁用') : t('channels.status_enabled', '启用'),
          remark: cfg.remark || '',
          sort_order: cfg.sort_order ?? 0,
          quota_limit: fmtQuota(cfg.quota_limit),
          monthly_quota_limit: fmtQuota(cfg.monthly_quota_limit),
          weekly_quota_limit: fmtQuota(cfg.weekly_quota_limit),
          daily_quota_limit: fmtQuota(cfg.daily_quota_limit),
          quota_billing_mode: cfg.quota_billing_mode === 1 ? 'original' : 'discounted',
          upstream_group: cfg.upstream_group || '',
          upstream_currency: cfg.upstream_currency || '',
          site_currency: cfg.site_currency || '',
          upstream_currency_rate: cfg.upstream_currency_rate ?? 1,
          upstream_sync_interval_minutes: cfg.upstream_sync_interval_minutes ?? 0,
          upstream_sync_rate_add: cfg.upstream_sync_rate_add ?? 0,
          upstream_sync_mode: cfg.upstream_sync_mode === 'display' ? 'display' : 'apply',
          upstream_user_id: cfg.upstream_user_id || '',
          upstream_access_token: fmtSecret(cfg.upstream_access_token, plainRow?.upstream_access_token),
          volc_ak: fmtSecret(cfg.volc_ak, plainRow?.volc_ak),
          volc_sk: fmtSecret(cfg.volc_sk, plainRow?.volc_sk),
        };
        return specs.map((s) => valueByCol[s.key]);
      });

      triggerCsvDownload(
        `channel-configs-${dayjs().format('YYYYMMDD-HHmmss')}.csv`,
        buildCsvContent(
          specs.map((s) => t(s.headerKey, s.header)),
          rows,
        ),
      );
      message.success(t('channels.export_configs_success', '已导出 {{count}} 条渠道配置', { count: targetList.length }));
      handleClose();
    };

    if (!plain) {
      emitCsv();
      return;
    }

    await runWithTotpRetry(async (_totpCode, cred) => {
      const mergedSecrets: Record<string, PlainSecretsEntry> = {};
      const ids = targetList.map((cfg) => cfg.id);
      for (let i = 0; i < ids.length; i += 500) {
        const resp = (await request.post(
          '/channel-configs/export-secrets',
          { ids: ids.slice(i, i + 500) },
          {
            headers: buildSensitiveGuardHeaders(cred),
            skipErrorHandler: true,
          } as Record<string, unknown>,
        )) as unknown as { secrets?: Record<string, PlainSecretsEntry> };
        Object.assign(mergedSecrets, resp?.secrets || {});
      }
      emitCsv(mergedSecrets);
    });
  };

  return (
    <>
      <Modal
        title={t('channels.export_modal_title', '导出渠道配置')}
        open={open}
        onCancel={handleClose}
        onOk={() => void handleExport()}
        confirmLoading={fetchingPlain}
        okText={t('channels.export_csv_count', '导出 CSV ({{count}} 条)', { count: targetList.length })}
        cancelText={t('common.cancel', '取消')}
        okButtonProps={{ icon: <DownloadOutlined />, disabled: targetList.length === 0 }}
        width={480}
        destroyOnHidden
        styles={{ body: { paddingTop: 12, paddingBottom: 8 } }}
      >
      <Space vertical size={14} style={{ width: '100%' }}>
        <div>
          <Text strong style={{ fontSize: 13, display: 'block', marginBottom: 8 }}>
            {t('channels.export_scope_label', '导出范围')}
          </Text>
          <Radio.Group
            value={scope}
            onChange={(e) => setCustomScope(e.target.value)}
            style={{ display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <Radio value="selected" disabled={selectedConfigs.length === 0}>
              {t('channels.export_scope_selected', '已勾选（{{count}} 条）', { count: selectedConfigs.length })}
            </Radio>
            <Radio value="filtered" disabled={filteredConfigs.length === 0}>
              {t('channels.export_scope_filtered', '当前筛选（{{count}} 条）', { count: filteredConfigs.length })}
            </Radio>
            <Radio value="all" disabled={configs.length === 0}>
              {t('channels.export_scope_all', '全部配置（{{count}} 条）', { count: configs.length })}
            </Radio>
          </Radio.Group>
        </div>

        <div>
          <Text strong style={{ fontSize: 13, display: 'block', marginBottom: 8 }}>
            {t('channels.export_fields_label', '导出字段')}
          </Text>
          <Radio.Group
            value={fieldPreset}
            onChange={(e) => setFieldPreset(e.target.value)}
            style={{ display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <Radio value="common">
              {t('channels.export_fields_common', '常用字段（12 列：名称 / 地址 / 密钥 / 分类 / 倍率 / 调度）')}
            </Radio>
            <Radio value="full">
              {t('channels.export_fields_full', '全部字段（27 列：含周期限额、倍率同步、火山凭证）')}
            </Radio>
          </Radio.Group>
        </div>

        <div
          style={{
            padding: '10px 12px',
            borderRadius: 8,
            background: isLight ? '#f8fafc' : 'rgba(255,255,255,0.04)',
            border: isLight ? '1px solid #e2e8f0' : '1px solid rgba(255,255,255,0.08)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
            <Space size={6}>
              {includeSecrets && canExportPlainSecrets ? (
                <UnlockOutlined style={{ color: '#fa8c16' }} />
              ) : (
                <LockOutlined style={{ color: '#52c41a' }} />
              )}
              <Text strong style={{ fontSize: 13 }}>
                {t('channels.export_plain_secrets', '导出明文密钥')}
              </Text>
            </Space>
            <Switch
              size="small"
              checked={canExportPlainSecrets && includeSecrets}
              disabled={!canExportPlainSecrets}
              onChange={setIncludeSecrets}
            />
          </div>
          <Text type="secondary" style={{ fontSize: 12, display: 'block', marginTop: 6 }}>
            {includeSecrets && canExportPlainSecrets
              ? (sudoMinutes > 0
                ? t(
                    'channels.export_plain_secrets_guard_desc',
                    '含 API Key、访问令牌及火山 SK 明文，需通过 2FA 动态码（未绑则验证管理员密码）核验后导出；验证后 {{minutes}} 分钟内免重复输入。',
                    { minutes: sudoMinutes },
                  )
                : t(
                    'channels.export_plain_secrets_guard_strict_desc',
                    '含 API Key、访问令牌及火山 SK 明文，需实时通过 2FA 动态码（未绑则验证管理员密码）核验后导出。',
                  ))
              : t('channels.export_masked_secrets_desc', '默认脱敏为 ******；改表导回时自动保留线上原密钥，不会误覆盖。')}
          </Text>
        </div>
      </Space>
    </Modal>
    {totpModal}
    </>
  );
};

interface ImportModalProps {
  open: boolean;
  onClose: () => void;
  configs: ChannelConfig[];
  onSuccess: () => void;
  isLight: boolean;
}

export const ChannelConfigImportModal: React.FC<ImportModalProps> = ({
  open,
  onClose,
  configs,
  onSuccess,
  isLight,
}) => {
  const { t } = useTranslation();
  const [mode, setMode] = useState<ImportMode>('upsert');
  const [fileName, setFileName] = useState('');
  const [presentColumns, setPresentColumns] = useState<Set<ColumnFieldKey>>(new Set());
  const [rawRows, setRawRows] = useState<RawParsedRow[]>([]);
  const [parseFatalError, setParseFatalError] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);

  const resetFileState = () => {
    setFileName('');
    setPresentColumns(new Set());
    setRawRows([]);
    setParseFatalError(null);
  };

  const handleClose = () => {
    if (importing) return;
    resetFileState();
    setMode('upsert');
    onClose();
  };

  const existingByYid = useMemo(() => {
    const map = new Map<string, ChannelConfig>();
    for (const c of configs) {
      const yid = (c.yid || '').trim();
      if (yid) map.set(yid, c);
    }
    return map;
  }, [configs]);

  const handleSelectCsvFile = async (file: File) => {
    setParseFatalError(null);
    try {
      const text = await decodeCsvFileBuffer(file);
      const { rows, rowLineNumbers } = parseCsvMatrix(text);
      if (rows.length === 0) {
        setRawRows([]);
        setParseFatalError(t('channels.csv_err_empty_file', 'CSV 文件为空，请填写数据后上传'));
        return;
      }

      const colIndexToKey = new Map<number, ColumnFieldKey>();
      const detectedCols = new Set<ColumnFieldKey>();
      rows[0].forEach((headerCell, idx) => {
        const mapped = resolveHeaderAlias(headerCell);
        if (mapped && !detectedCols.has(mapped)) {
          colIndexToKey.set(idx, mapped);
          detectedCols.add(mapped);
        }
      });

      const failWith = (err: string) => {
        setFileName(file.name);
        setPresentColumns(detectedCols);
        setRawRows([]);
        setParseFatalError(err);
      };

      const missingRequired = [
        !detectedCols.has('name') ? t('channels.csv_col_name', '配置名称*') : '',
        !detectedCols.has('base_url') ? t('channels.csv_col_base_url', '端点地址*') : '',
      ].filter(Boolean);
      if (missingRequired.length > 0) {
        return failWith(t('channels.csv_err_missing_required', '缺少必填列：{{cols}}（请使用标准模板表头）', { cols: missingRequired.join('、') }));
      }

      const dataRows = rows.slice(1);
      if (dataRows.length === 0) {
        return failWith(t('channels.csv_err_no_data_rows', '未检测到数据行，请至少填写 1 条配置'));
      }
      if (dataRows.length > 2000) {
        return failWith(t('channels.csv_err_too_many_rows', '单次最多导入 2000 条（当前 {{count}} 条），请分批上传', { count: dataRows.length }));
      }

      const parsed: RawParsedRow[] = dataRows.map((cellsArr, idx) => {
        const rowObj: Partial<Record<ColumnFieldKey, string>> = {};
        colIndexToKey.forEach((fieldKey, colIdx) => {
          rowObj[fieldKey] = cellsArr[colIdx] ?? '';
        });
        const lineNo = rowLineNumbers[idx + 1] ?? idx + 2;
        return { uid: `${lineNo}-${idx}`, rowNumber: lineNo, cells: rowObj };
      });

      setFileName(file.name);
      setPresentColumns(detectedCols);
      setRawRows(parsed);
    } catch (e) {
      console.error(e);
      setRawRows([]);
      setParseFatalError(t('channels.csv_err_read_failed', '读取 CSV 文件失败，请检查文件是否损坏'));
    }
  };

  const evaluatedRows: EvaluatedImportRow[] = useMemo(() => {
    const seenYids = new Set<string>();

    return rawRows.map((row) => {
      const errors: string[] = [];
      const hasCol = (k: ColumnFieldKey) => presentColumns.has(k);
      const cell = (k: ColumnFieldKey) => (row.cells[k] ?? '').trim();

      const rawYid = hasCol('yid') && mode === 'upsert' ? cell('yid') : '';
      const existing = rawYid ? existingByYid.get(rawYid) : undefined;
      const isUpdate = Boolean(rawYid && existing);

      if (rawYid) {
        if (seenYids.has(rawYid)) errors.push(t('channels.csv_err_dup_yid', 'YID「{{yid}}」文件内重复', { yid: rawYid }));
        else seenYids.add(rawYid);
        if (!existing) {
          errors.push(t('channels.csv_err_missing_yid', 'YID「{{yid}}」不存在（新增请清空 YID，或切为「全部作为新增」）', { yid: rawYid }));
        }
      }

      const name = cell('name');
      if (!name) errors.push(t('channels.csv_err_name_empty', '配置名称不能为空'));

      const baseUrl = cell('base_url');
      if (!baseUrl) errors.push(t('channels.csv_err_base_url_empty', '端点地址不能为空'));
      else if (!/^https?:\/\//i.test(baseUrl)) {
        errors.push(t('channels.csv_err_base_url_scheme', '端点地址必须以 http:// 或 https:// 开头'));
      }

      const providerType = hasCol('provider_type')
        ? cell('provider_type')
        : existing?.provider_type || '';
      if (providerType === 'high_availability_group') {
        errors.push(t('channels.csv_err_reserved_provider', '服务商不可使用系统保留字 high_availability_group'));
      }

      const categoryList = hasCol('categories')
        ? cell('categories')
            .split(/[|｜]/)
            .map((s) => s.trim())
            .filter(Boolean)
        : [];

      const backupUrlList = hasCol('backup_base_urls')
        ? cell('backup_base_urls')
            .split(/[|｜,，;\n]+/)
            .map((s) => s.trim())
            .filter(Boolean)
        : undefined;
      if (backupUrlList) {
        const badBackup = backupUrlList.find((u) => !/^https?:\/\//i.test(u));
        if (badBackup) {
          errors.push(
            t('channels.csv_err_backup_url_scheme', '备用地址必须以 http:// 或 https:// 开头：{{url}}', { url: badBackup }),
          );
        }
      }

      const payload: ImportApiItemPayload = {
        row_number: row.rowNumber,
        name,
        base_url: baseUrl,
      };
      if (rawYid) payload.yid = rawYid;
      if (backupUrlList !== undefined) payload.backup_base_urls = backupUrlList;
      if (hasCol('categories')) payload.category_names = categoryList;

      if (hasCol('upstream_system')) {
        const checkSys = normalizeUpstreamSystemInput(cell('upstream_system'));
        if (checkSys === null) {
          errors.push(
            t('channels.csv_err_unsupported_system', '不支持的上游系统「{{sys}}」（可选：兼容、官方、newapi、Tkeapi、火山引擎、阿里云）', { sys: cell('upstream_system') }),
          );
        } else {
          payload.upstream_system = checkSys;
        }
      }

      const readNum = (
        col: Exclude<ColumnFieldKey, 'name' | 'base_url' | 'backup_base_urls' | 'categories'>,
        label: string,
        opts: { integer?: boolean; min?: number; max?: number; gtZero?: boolean },
        round4 = false,
      ): number | undefined => {
        if (!hasCol(col)) return undefined;
        const res = parseNumberCell(label, cell(col), opts);
        if (res.error) errors.push(res.error);
        if (res.value !== undefined) {
          const v = round4 ? Number(res.value.toFixed(4)) : res.value;
          payload[col] = v;
          return v;
        }
        return undefined;
      };

      const rateVal = readNum('rate', t('channels.csv_col_rate', '渠道倍率'), { min: 0 }, true);
      const prioVal = readNum('priority', t('channels.csv_col_priority', '默认优先级'), { integer: true, min: 0 });
      const weightVal = readNum('weight', t('channels.csv_col_weight', '默认权重'), { integer: true, min: 1 });
      readNum('sort_order', t('channels.col_sort_order', '页面排序'), { integer: true });
      readNum('upstream_currency_rate', t('channels.csv_col_currency_rate', '换算汇率'), { gtZero: true }, true);
      readNum('upstream_sync_interval_minutes', t('channels.csv_col_sync_interval', '同步间隔分钟'), { integer: true, min: 0, max: 10080 });
      readNum('upstream_sync_rate_add', t('channels.csv_col_rate_add', '倍率增量'), { min: 0 }, true);
      if (hasCol('upstream_sync_mode')) {
        const rawMode = cell('upstream_sync_mode').trim().toLowerCase();
        if (rawMode) {
          if (rawMode === 'display' || rawMode === '展示上游倍率' || rawMode === '仅展示') {
            payload.upstream_sync_mode = 'display';
          } else if (rawMode === 'apply' || rawMode === '应用上游倍率') {
            payload.upstream_sync_mode = 'apply';
          } else {
            errors.push(t('channels.csv_err_invalid_sync_mode', '倍率同步模式仅支持 apply(应用上游倍率) 或 display(展示上游倍率)'));
          }
        }
      }

      let statusVal: number | undefined;
      if (hasCol('status')) {
        const statusRes = parseStatusCell(cell('status'));
        if (statusRes.error) errors.push(statusRes.error);
        if (statusRes.value !== undefined) {
          statusVal = statusRes.value;
          payload.status = statusVal;
        }
      }

      let hasQuotaErr = false;
      const readQuota = (
        col: 'quota_limit' | 'monthly_quota_limit' | 'weekly_quota_limit' | 'daily_quota_limit',
        label: string,
        fallback?: number | null,
      ): number => {
        if (hasCol(col)) {
          const res = parseQuotaCell(label, cell(col));
          if (res.error) {
            hasQuotaErr = true;
            errors.push(res.error);
          } else if (res.value !== undefined) {
            payload[col] = res.value;
            return res.value;
          }
        }
        return isUpdate ? (fallback ?? -1) : -1;
      };

      const effectiveTotal = readQuota('quota_limit', t('channels.csv_col_quota_limit', '总额度'), existing?.quota_limit);
      const effectiveMonth = readQuota('monthly_quota_limit', t('channels.csv_col_monthly_quota', '月额度'), existing?.monthly_quota_limit);
      const effectiveWeek = readQuota('weekly_quota_limit', t('channels.csv_col_weekly_quota', '周额度'), existing?.weekly_quota_limit);
      const effectiveDay = readQuota('daily_quota_limit', t('channels.csv_col_daily_quota', '日额度'), existing?.daily_quota_limit);

      if (!hasQuotaErr) {
        const hierarchyErr = validateQuotaHierarchy({
          quota_limit: effectiveTotal,
          monthly_quota_limit: effectiveMonth,
          weekly_quota_limit: effectiveWeek,
          daily_quota_limit: effectiveDay,
        });
        if (hierarchyErr) errors.push(hierarchyErr);
      }

      if (hasCol('quota_billing_mode')) {
        const rawMode = cell('quota_billing_mode').trim().toLowerCase();
        if (rawMode !== '') {
          if (rawMode === '1' || rawMode === 'original' || rawMode === '原价' || rawMode === '模型原价') {
            payload.quota_billing_mode = 1;
          } else if (rawMode === '0' || rawMode === 'discounted' || rawMode === '折后' || rawMode === '折后价' || rawMode === '折后实付价') {
            payload.quota_billing_mode = 0;
          } else {
            errors.push(
              t(
                'channels.csv_err_invalid_quota_billing_mode',
                '额度统计方式「{{value}}」无效（请填 discounted/0/折后价 或 original/1/原价）',
                { value: cell('quota_billing_mode').trim() },
              ),
            );
          }
        }
      }

      const rawKey = hasCol('api_key') ? cell('api_key') : '';
      if (hasCol('api_key')) payload.api_key = rawKey;
      for (const k of PASSTHROUGH_STRING_COLS) {
        if (hasCol(k)) payload[k] = cell(k);
      }

      const keyState: EvaluatedImportRow['keyState'] =
        rawKey && !rawKey.includes('******')
          ? 'provided'
          : isUpdate && existing?.has_api_key
            ? 'preserve'
            : 'empty';

      return {
        uid: row.uid,
        rowNumber: row.rowNumber,
        action: isUpdate ? 'update' : 'create',
        yid: rawYid,
        name,
        baseUrl,
        providerType,
        categories: categoryList,
        keyState,
        rateDisplay: rateVal ?? (isUpdate ? (existing?.rate ?? 1) : 1),
        priorityDisplay: prioVal ?? (isUpdate ? (existing?.priority ?? 0) : 0),
        weightDisplay: weightVal ?? (isUpdate ? (existing?.weight ?? 1) : 1),
        statusDisplay: statusVal ?? (isUpdate ? (existing?.status ?? 1) : 1),
        errors,
        payload,
      };
    });
  }, [rawRows, presentColumns, mode, existingByYid, t]);

  const stats = useMemo(() => {
    let toCreate = 0;
    let toUpdate = 0;
    let invalid = 0;
    for (const r of evaluatedRows) {
      if (r.errors.length > 0) invalid += 1;
      else if (r.action === 'update') toUpdate += 1;
      else toCreate += 1;
    }
    return { total: evaluatedRows.length, toCreate, toUpdate, invalid };
  }, [evaluatedRows]);

  const errorSummaries = useMemo(
    () =>
      evaluatedRows
        .filter((r) => r.errors.length > 0)
        .map((r) => t('channels.csv_row_error_summary', '第 {{row}} 行{{namePart}}：{{errors}}', {
          row: r.rowNumber,
          namePart: r.name ? `（${r.name}）` : '',
          errors: r.errors.join('；'),
        })),
    [evaluatedRows, t],
  );

  const handleConfirmImport = async () => {
    if (evaluatedRows.length === 0 || stats.invalid > 0 || importing) return;
    setImporting(true);
    try {
      const resp = await (request.post('/channel-configs/batch-import', {
        mode,
        items: evaluatedRows.map((r) => r.payload),
      }) as unknown as Promise<{
        created?: number;
        updated?: number;
        created_categories?: number;
        created_providers?: number;
      }>);

      const parts = [
        t('channels.csv_import_created', '导入成功：新增 {{count}} 条', { count: resp.created ?? 0 }),
        (resp.updated ?? 0) > 0 ? t('channels.csv_import_updated', '更新 {{count}} 条', { count: resp.updated }) : '',
        (resp.created_categories ?? 0) > 0 ? t('channels.csv_import_created_cats', '自动新建分类 {{count}} 个', { count: resp.created_categories }) : '',
        (resp.created_providers ?? 0) > 0 ? t('channels.csv_import_created_providers', '自动新建服务商 {{count}} 个', { count: resp.created_providers }) : '',
      ].filter(Boolean);

      message.success(parts.join('，'));
      resetFileState();
      setMode('upsert');
      onSuccess();
      onClose();
    } catch (e) {
      console.error(e);
    } finally {
      setImporting(false);
    }
  };

  const csvUploadProps = {
    accept: '.csv,text/csv',
    multiple: false,
    showUploadList: false,
    beforeUpload: (file: File) => {
      void handleSelectCsvFile(file);
      return false;
    },
  };

  const previewColumns: ColumnsType<EvaluatedImportRow> = [
    {
      title: t('channels.csv_preview_row', '行号'),
      dataIndex: 'rowNumber',
      width: 62,
      render: (val: number) => (
        <Text type="secondary" style={{ fontFamily: 'monospace', fontSize: 12 }}>
          #{val}
        </Text>
      ),
    },
    {
      title: t('channels.csv_preview_action', '动作'),
      key: 'action',
      width: 96,
      render: (_, record) =>
        record.errors.length > 0 ? (
          <Tooltip title={record.errors.join('；')}>
            <Tag color="error" icon={<ExclamationCircleOutlined />} style={{ margin: 0 }}>
              {t('channels.csv_action_error', '异常')}
            </Tag>
          </Tooltip>
        ) : record.action === 'update' ? (
          <Tag color="processing" style={{ margin: 0 }}>
            {t('channels.csv_action_update', '更新')} {record.yid}
          </Tag>
        ) : (
          <Tag color="success" icon={<CheckCircleOutlined />} style={{ margin: 0 }}>
            {t('channels.csv_action_create', '新增')}
          </Tag>
        ),
    },
    {
      title: t('channels.csv_preview_name', '配置名称'),
      dataIndex: 'name',
      width: 160,
      ellipsis: true,
      render: (val: string) =>
        val ? <Text strong style={{ fontSize: 12 }}>{val}</Text> : <Text type="danger">{t('channels.csv_empty_cell', '未填')}</Text>,
    },
    {
      title: t('channels.csv_preview_base_url', '端点地址'),
      dataIndex: 'baseUrl',
      width: 210,
      ellipsis: true,
      render: (val: string) =>
        val ? <Text code style={{ fontSize: 11 }}>{val}</Text> : <Text type="danger">{t('channels.csv_empty_cell', '未填')}</Text>,
    },
    {
      title: t('channels.csv_preview_key', '密钥'),
      key: 'keyState',
      width: 92,
      render: (_, record) =>
        record.keyState === 'provided' ? (
          <Tag color="green" style={{ margin: 0, fontSize: 11 }}>{t('channels.csv_key_provided', '已填新值')}</Tag>
        ) : record.keyState === 'preserve' ? (
          <Tag style={{ margin: 0, fontSize: 11 }}>{t('channels.csv_key_preserve', '保留原值')}</Tag>
        ) : (
          <Text type="secondary" style={{ fontSize: 11 }}>{t('channels.csv_empty_cell', '未填')}</Text>
        ),
    },
    {
      title: t('channels.csv_preview_meta', '服务商 / 分类'),
      key: 'meta',
      width: 150,
      ellipsis: true,
      render: (_, record) => (
        <Space size={4} wrap>
          {record.providerType ? (
            <Tag color="blue" style={{ margin: 0, fontSize: 11 }}>{record.providerType}</Tag>
          ) : null}
          {record.categories.map((c) => (
            <Tag key={c} style={{ margin: 0, fontSize: 11 }}>{c}</Tag>
          ))}
          {!record.providerType && record.categories.length === 0 ? (
            <Text type="secondary" style={{ fontSize: 11 }}>-</Text>
          ) : null}
        </Space>
      ),
    },
    {
      title: t('channels.csv_preview_schedule', '倍率 / 优先 / 权重'),
      key: 'schedule',
      width: 132,
      render: (_, record) => (
        <Text style={{ fontFamily: 'monospace', fontSize: 11 }}>
          {record.rateDisplay}x · P{record.priorityDisplay} · W{record.weightDisplay}
        </Text>
      ),
    },
    {
      title: t('common.status', '状态'),
      dataIndex: 'statusDisplay',
      width: 68,
      render: (val: number) => (
        <Tag color={val === 0 ? 'default' : 'success'} style={{ margin: 0, fontSize: 11 }}>
          {val === 0 ? t('channels.status_disabled', '禁用') : t('channels.status_enabled', '启用')}
        </Tag>
      ),
    },
    {
      title: t('common.actions', '操作'),
      key: 'remove',
      width: 54,
      align: 'center',
      render: (_, record) => (
        <Tooltip title={t('channels.csv_remove_row', '移除此行')}>
          <Button
            type="text"
            size="small"
            danger
            icon={<DeleteOutlined />}
            onClick={() => setRawRows((prev) => prev.filter((r) => r.uid !== record.uid))}
          />
        </Tooltip>
      ),
    },
  ];

  return (
    <Modal
      title={t('channels.import_modal_title', '批量导入渠道配置')}
      open={open}
      onCancel={handleClose}
      onOk={handleConfirmImport}
      confirmLoading={importing}
      okText={
        evaluatedRows.length > 0 && stats.invalid === 0
          ? t('channels.import_confirm_count', '确认导入 ({{count}} 条)', { count: evaluatedRows.length })
          : t('channels.import_confirm', '确认导入')
      }
      cancelText={t('common.cancel', '取消')}
      okButtonProps={{
        disabled: evaluatedRows.length === 0 || stats.invalid > 0 || Boolean(parseFatalError),
      }}
      width={880}
      destroyOnHidden
      styles={{ body: { paddingTop: 10, paddingBottom: 8 } }}
    >
      <Space vertical size={12} style={{ width: '100%' }}>
        {/* 顶部模板下载与填表规则 */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 10,
            padding: '10px 14px',
            borderRadius: 8,
            background: isLight ? '#f0f5ff' : 'rgba(22, 119, 255, 0.1)',
            border: isLight ? '1px solid #d6e4ff' : '1px solid rgba(22, 119, 255, 0.28)',
          }}
        >
          <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
            <Space size={6}>
              <SafetyCertificateOutlined style={{ color: '#1677ff' }} />
              <Text strong style={{ fontSize: 13 }}>
                {t('channels.csv_template_banner_title', '下载 CSV 模板填写后上传（兼容 Excel / WPS，支持导出原表改后导回）')}
              </Text>
            </Space>
            <Text type="secondary" style={{ fontSize: 12 }}>
              {t('channels.csv_template_banner_desc', 'YID 留空新增、填已有 YID 更新；新服务商与分类（多分类用 | 分隔）自动创建。')}
            </Text>
          </div>
          <Space size={8} wrap>
            <Button
              size="small"
              type="primary"
              ghost
              icon={<DownloadOutlined />}
              onClick={() => downloadTemplateCsv('common')}
            >
              {t('channels.csv_template_common_btn', '常用模板 (12列)')}
            </Button>
            <Button
              size="small"
              icon={<FileTextOutlined />}
              onClick={() => downloadTemplateCsv('full')}
            >
              {t('channels.csv_template_full_btn', '完整模板 (27列)')}
            </Button>
          </Space>
        </div>

        {/* 导入模式选择 */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
          <Space size={8} wrap>
            <Text type="secondary" style={{ fontSize: 13 }}>{t('channels.csv_import_mode_label', '导入模式：')}</Text>
            <Segmented
              size="small"
              value={mode}
              onChange={(val) => setMode(val as ImportMode)}
              options={[
                { label: t('channels.csv_mode_upsert', '新增 + 按 YID 更新'), value: 'upsert' },
                { label: t('channels.csv_mode_create_only', '全部作为新增（忽略 YID）'), value: 'create_only' },
              ]}
            />
          </Space>
          {fileName ? (
            <Space size={8}>
              <Text type="secondary" style={{ fontSize: 12 }}>{fileName}</Text>
              <Button size="small" type="link" style={{ padding: 0 }} onClick={resetFileState}>
                {t('channels.csv_clear_reselect', '清空重选')}
              </Button>
            </Space>
          ) : null}
        </div>

        {/* 上传拖拽区（未加载有效数据时展示大区域，已加载时折叠为紧凑替换按钮） */}
        {rawRows.length === 0 ? (
          <Upload.Dragger {...csvUploadProps} style={{ padding: '14px 12px' }}>
            <p className="ant-upload-drag-icon" style={{ marginBottom: 8 }}>
              <InboxOutlined style={{ fontSize: 36, color: '#1677ff' }} />
            </p>
            <p className="ant-upload-text" style={{ fontSize: 14, marginBottom: 4 }}>
              {t('channels.csv_upload_text', '点击或拖拽上传 CSV 文件')}
            </p>
            <p className="ant-upload-hint" style={{ fontSize: 12 }}>
              {t('channels.csv_upload_hint', '自动兼容 UTF-8 / GBK 编码，单次最多 2000 条')}
            </p>
          </Upload.Dragger>
        ) : null}

        {parseFatalError ? <Alert type="error" showIcon message={parseFatalError} /> : null}

        {/* 解析预检统计与预览表 */}
        {evaluatedRows.length > 0 ? (
          <>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                flexWrap: 'wrap',
                gap: 8,
                padding: '8px 12px',
                borderRadius: 6,
                background: isLight ? '#fafafa' : 'rgba(255,255,255,0.04)',
                border: isLight ? '1px solid #f0f0f0' : '1px solid rgba(255,255,255,0.08)',
              }}
            >
              <Space size={8} wrap>
                <Text style={{ fontSize: 13 }}>
                  {t('channels.csv_total_rows_prefix', '共')} <strong>{stats.total}</strong> {t('channels.csv_total_rows_suffix', '行：')}
                </Text>
                <Tag color="success" style={{ margin: 0 }}>{t('channels.csv_action_create', '新增')} {stats.toCreate}</Tag>
                <Tag color="processing" style={{ margin: 0 }}>{t('channels.csv_action_update', '更新')} {stats.toUpdate}</Tag>
                {stats.invalid > 0 ? (
                  <Tag color="error" style={{ margin: 0 }}>{t('channels.csv_action_error', '异常')} {stats.invalid}</Tag>
                ) : (
                  <Tag color="cyan" style={{ margin: 0 }}>{t('channels.csv_validation_passed', '校验通过')}</Tag>
                )}
              </Space>
              <Upload {...csvUploadProps}>
                <Button size="small">{t('channels.csv_replace_file', '更换文件')}</Button>
              </Upload>
            </div>

            {errorSummaries.length > 0 ? (
              <Alert
                type="error"
                showIcon
                message={t('channels.csv_errors_banner', '共 {{count}} 行校验未通过（可修正重传，或点右侧移除异常行）：', { count: errorSummaries.length })}
                description={
                  <div
                    style={{
                      maxHeight: 96,
                      overflowY: 'auto',
                      fontSize: 12,
                      marginTop: 4,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 2,
                    }}
                  >
                    {errorSummaries.slice(0, 20).map((msg, i) => (
                      <div key={i}>{msg}</div>
                    ))}
                    {errorSummaries.length > 20 ? (
                      <div>{t('channels.csv_more_errors', '...其余 {{count}} 条错误请修正后重试', { count: errorSummaries.length - 20 })}</div>
                    ) : null}
                  </div>
                }
              />
            ) : null}

            <Table
              size="small"
              rowKey="uid"
              columns={previewColumns}
              dataSource={evaluatedRows}
              pagination={{ pageSize: 8, showSizeChanger: false, size: 'small' }}
              scroll={{ x: 820, y: 280 }}
            />
          </>
        ) : null}
      </Space>
    </Modal>
  );
};
