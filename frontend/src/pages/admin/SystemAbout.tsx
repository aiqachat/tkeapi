/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { Progress, Spin, message } from 'antd';
import { useTranslation } from 'react-i18next';
import type { TFunction } from 'i18next';
import { GitCommit, User, Calendar, Tag as TagIcon, ChevronDown, ChevronUp, MonitorPlay, Server, Cuboid, Globe, Database, CornerDownRight } from 'lucide-react';
import { adminRequest as request } from '../../utils/request';
import { useThemeStore } from '../../store/theme';

interface Commit {
  index: number;
  is_current: boolean;
  version: string;
  hash: string;
  short_hash: string;
  author: string;
  date: string;
  message: string;
}

interface DataDiskInfo {
  mount: string;
  label: string;
  percent: number;
  used_bytes: number;
  total_bytes: number;
}

interface ServiceNodeInfo {
  key: string;
  component: 'frontend' | 'backend' | 'database' | string;
  name: string;
  sub_id: string;
  container_label: string;
  online: boolean;
  status_text: string;
  role_badge: string;
  type_badge: string;
  is_docker: boolean;
  metrics_available: boolean;
  cpu_percent?: number | null;
  cpu_cores?: number | null;
  cpu_quota_cores?: number | null;
  cpu_used_cores?: number | null;
  host_cpu_percent?: number | null;
  memory_percent?: number | null;
  memory_used_bytes?: number | null;
  memory_total_bytes?: number | null;
  memory_limit_bytes?: number | null;
  host_memory_percent?: number | null;
  disk_percent?: number | null;
  disk_used_bytes?: number | null;
  disk_total_bytes?: number | null;
  data_used_bytes?: number | null;
  data_label?: string | null;
  extra_info?: string | null;
  started_at: string;
}

interface HostGroupInfo {
  key: string;
  name: string;
  sub_id: string;
  ip?: string | null;
  online: boolean;
  status_text: string;
  role_badge: string;
  type_badge: string;
  topology_badge?: string | null;
  metrics_available: boolean;
  cpu_percent?: number | null;
  cpu_cores?: number | null;
  cpu_used_cores?: number | null;
  allocated_cpu_cores?: number | null;
  memory_percent?: number | null;
  memory_used_bytes?: number | null;
  memory_total_bytes?: number | null;
  allocated_memory_bytes?: number | null;
  disk_percent?: number | null;
  disk_used_bytes?: number | null;
  disk_total_bytes?: number | null;
  service_data_bytes?: number | null;
  service_data_label?: string | null;
  data_disk?: DataDiskInfo | null;
  started_at: string;
  services: ServiceNodeInfo[];
}

interface RuntimeInfo {
  instance_name: string;
  instance_id: string;
  host_ip?: string | null;
  status: string;
  role: string;
  is_docker?: boolean;
  cpu_percent: number;
  cpu_cores?: number;
  cpu_used_cores?: number;
  memory_percent: number;
  memory_used_bytes?: number;
  memory_total_bytes?: number;
  host_cpu_percent?: number;
  host_cpu_cores?: number;
  host_cpu_used_cores?: number;
  host_memory_percent?: number;
  host_memory_used_bytes?: number;
  host_memory_total_bytes?: number;
  host_started_at?: string;
  host_os?: string;
  host_platform?: string;
  docker_cpu_percent?: number;
  docker_cpu_cores?: number;
  docker_cpu_used_cores?: number;
  docker_cpu_quota_cores?: number | null;
  docker_host_cpu_percent?: number;
  docker_memory_percent?: number;
  docker_memory_used_bytes?: number;
  docker_memory_total_bytes?: number;
  docker_memory_limit_bytes?: number | null;
  docker_host_memory_percent?: number;
  disk_percent: number;
  disk_used_bytes?: number;
  disk_total_bytes?: number;
  data_disk?: DataDiskInfo | null;
  platform: string;
  started_at: string;
  hosts?: HostGroupInfo[];
}

/** 与控制台仪表盘灰底（--dashboard / #f0f4f9）一致 */
const SITE_SURFACE = 'bg-dashboard';
const SITE_SURFACE_SOFT = 'bg-dashboard/80 dark:bg-muted/40';

const formatPct = (v: number) => {
  if (!Number.isFinite(v)) return '0%';
  const rounded = Math.round(v * 10) / 10;
  return `${rounded}%`;
};

/** 容量按 1024 进位，10 G 及以上取整，更小则保留一位。 */
const formatCapacity = (bytes?: number): string => {
  if (!bytes || !Number.isFinite(bytes) || bytes <= 0) return '';
  const g = bytes / (1024 ** 3);
  if (g >= 10) return `${Math.round(g)}G`;
  if (g >= 1) {
    const rounded = Math.round(g * 10) / 10;
    return `${Number.isInteger(rounded) ? rounded.toFixed(0) : rounded.toFixed(1)}G`;
  }
  const m = bytes / (1024 ** 2);
  return `${Math.max(1, Math.round(m))}M`;
};

const formatUsedBytes = (bytes?: number): string => {
  if (bytes === undefined || !Number.isFinite(bytes) || bytes < 0) return '';
  if (bytes === 0) return '0M';
  const g = bytes / (1024 ** 3);
  if (g >= 1) {
    const rounded = Math.round(g * 10) / 10;
    return `${Number.isInteger(rounded) ? rounded.toFixed(0) : rounded.toFixed(1)}G`;
  }
  const m = bytes / (1024 ** 2);
  return `${Math.max(1, Math.round(m))}M`;
};

const formatBytesUsage = (usedBytes?: number, totalBytes?: number): string => {
  const used = formatUsedBytes(usedBytes);
  const total = formatCapacity(totalBytes);
  if (!used || !total) return '';
  return `${used} / ${total}`;
};

const cpuCoreLabel = (cores: number | undefined, t: TFunction): string => {
  if (!cores || !Number.isFinite(cores) || cores <= 0) return '';
  const rounded = Math.round(cores * 100) / 100;
  return t('system_about.cores_unit', '{{count}}核', { count: rounded });
};

const formatCpuUsage = (usedCores: number | undefined, totalCores: number | undefined, t: TFunction): string => {
  if (usedCores === undefined || !Number.isFinite(usedCores) || !totalCores || totalCores <= 0) return '';
  const used = Math.round(Math.max(0, usedCores) * 100) / 100;
  const total = Math.round(totalCores * 100) / 100;
  return t('system_about.cores_usage', '{{used}} / {{total}}核', { used, total });
};

const formatTimeWithTz = (raw?: string | null, fallbackTz?: string): string => {
  if (!raw) return '-';
  const trimmed = raw.trim();
  if (!trimmed || trimmed === '-') return '-';
  if (trimmed.includes('(UTC') || trimmed.endsWith('UTC')) {
    return trimmed;
  }
  const match = trimmed.match(/^(\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2})\s+([+-]\d{2}):?(\d{2})$/);
  if (match) {
    const [, dt, signHours, minutesStr] = match;
    const sign = signHours[0];
    const hours = parseInt(signHours.slice(1), 10);
    const minutes = parseInt(minutesStr, 10);
    if (hours === 0 && minutes === 0) {
      return `${dt} (UTC)`;
    }
    if (minutes === 0) {
      return `${dt} (UTC${sign}${hours})`;
    }
    return `${dt} (UTC${sign}${hours}:${minutesStr})`;
  }
  const zMatch = trimmed.match(/^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2}:\d{2})Z$/);
  if (zMatch) {
    return `${zMatch[1]} ${zMatch[2]} (UTC)`;
  }
  if (fallbackTz && /^\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}$/.test(trimmed)) {
    return `${trimmed} (${fallbackTz})`;
  }
  return trimmed;
};

const ringStroke = (pct: number, isLight: boolean) => {
  if (pct >= 90) return '#ef4444';
  if (pct >= 70) return '#f59e0b';
  return isLight ? '#16a34a' : '#4ade80';
};

const MetricRing: React.FC<{
  percent?: number | null;
  isLight: boolean;
  label?: string;
  detail?: string;
  subText?: string;
  extraSubText?: string;
  fallbackText?: string;
  stacked?: boolean;
}> = ({ percent, isLight, label, detail, subText, extraSubText, fallbackText, stacked }) => {
  const { t } = useTranslation();
  const hasLivePct = percent !== null && percent !== undefined && Number.isFinite(percent);
  const pct = hasLivePct ? Math.max(0, Math.min(100, percent)) : 0;

  if (!hasLivePct) {
    const centerText = detail || '--';
    const primaryLine = subText || fallbackText || t('system_about.not_collected', '未采集');
    return (
      <div className={stacked ? 'flex flex-col items-center gap-1' : 'flex items-center'}>
        {label && (
          <span className="text-[10px] text-muted-foreground leading-none">{label}</span>
        )}
        <div className="flex items-center gap-1.5">
          <div
            className={`${stacked ? 'w-12 h-12' : 'w-11 h-11'} rounded-full border-2 border-dashed border-border flex items-center justify-center shrink-0`}
          >
            <span className={`${centerText.length >= 4 ? 'text-[10px]' : 'text-[11px]'} font-medium leading-none text-muted-foreground`}>
              {centerText}
            </span>
          </div>
          {!stacked && (
            <div className="flex flex-col justify-center gap-0.5 leading-none">
              <span className="text-[11px] font-medium leading-none text-muted-foreground whitespace-nowrap">{primaryLine}</span>
              {extraSubText && (
                <span className="text-[10px] tabular-nums leading-none text-muted-foreground/80 whitespace-nowrap">{extraSubText}</span>
              )}
            </div>
          )}
        </div>
        {stacked && (
          <span className="text-[10px] tabular-nums leading-none text-muted-foreground whitespace-nowrap">{primaryLine}</span>
        )}
        {stacked && extraSubText && (
          <span className="text-[10px] tabular-nums leading-none text-muted-foreground/80 whitespace-nowrap">{extraSubText}</span>
        )}
      </div>
    );
  }

  return (
    <div className={stacked ? 'flex flex-col items-center gap-1' : 'flex items-center'}>
      {label && (
        <span className="text-[10px] text-muted-foreground leading-none">{label}</span>
      )}
      <div className="flex items-center gap-1.5">
        <Progress
          type="circle"
          percent={pct}
          size={stacked ? 48 : 44}
          strokeWidth={8}
          strokeColor={ringStroke(pct, isLight)}
          trailColor={isLight ? '#e2e8f0' : 'rgba(255,255,255,0.1)'}
          format={() => (
            detail ? (
              <span className={`${detail.length >= 4 ? 'text-[10px]' : 'text-[11px]'} font-medium leading-none text-foreground`}>{detail}</span>
            ) : null
          )}
        />
        <div className="flex flex-col justify-center gap-0.5 leading-none">
          <span className="text-[11px] font-medium tabular-nums leading-none text-foreground">{formatPct(pct)}</span>
          {!stacked && subText && (
            <span className="text-[10px] tabular-nums leading-none text-muted-foreground whitespace-nowrap">{subText}</span>
          )}
          {!stacked && extraSubText && (
            <span className="text-[10px] tabular-nums leading-none text-muted-foreground/80 whitespace-nowrap">{extraSubText}</span>
          )}
        </div>
      </div>
      {stacked && subText && (
        <span className="text-[10px] tabular-nums leading-none text-muted-foreground whitespace-nowrap">{subText}</span>
      )}
      {stacked && extraSubText && (
        <span className="text-[10px] tabular-nums leading-none text-muted-foreground/80 whitespace-nowrap">{extraSubText}</span>
      )}
    </div>
  );
};

const Badge: React.FC<{
  children: React.ReactNode;
  variant?: 'default' | 'secondary' | 'outline' | 'success';
}> = ({ children, variant = 'secondary' }) => {
  const styles = {
    default: 'border-transparent bg-primary text-primary-foreground',
    secondary: 'border-border bg-muted text-muted-foreground',
    outline: 'border-border bg-background text-foreground',
    success: 'border-transparent bg-emerald-500/10 text-emerald-700 dark:text-emerald-400',
  }[variant];
  return (
    <span className={`inline-flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-[11px] font-medium leading-none transition-colors ${styles}`}>
      {children}
    </span>
  );
};

const Card: React.FC<{ children: React.ReactNode; className?: string }> = ({ children, className = '' }) => (
  <div className={`rounded-lg border border-border bg-card text-card-foreground shadow-sm ${className}`}>
    {children}
  </div>
);

interface DataDiskView {
  percent: number;
  detail: string;
  subText: string;
  extraSubText?: string;
}

interface RuntimeRowView {
  key: string;
  component?: 'host' | 'frontend' | 'backend' | 'database' | string;
  name: string;
  subId: string;
  containerLabel?: string;
  ip?: string;
  online: boolean;
  statusText: string;
  roleBadge: string;
  typeBadge: string;
  topologyBadge?: string;
  extraInfo?: string;
  isChild?: boolean;
  isLastChild?: boolean;
  hasChild?: boolean;
  isNewHostGroup?: boolean;
  cpuPercent?: number | null;
  cpuDetail: string;
  cpuSub: string;
  cpuExtraSub?: string;
  cpuFallback?: string;
  memPercent?: number | null;
  memDetail: string;
  memSub: string;
  memExtraSub?: string;
  memFallback?: string;
  diskPercent?: number | null;
  diskDetail: string;
  diskSub: string;
  diskExtraSub?: string;
  diskFallback?: string;
  dataDisk?: DataDiskView;
  startedAt: string;
}

interface RuntimeGroupView {
  host: RuntimeRowView;
  children: RuntimeRowView[];
}

const renderServiceIcon = (component?: string) => {
  switch (component) {
    case 'frontend':
      return <Globe className="w-3 h-3 text-muted-foreground" />;
    case 'database':
      return <Database className="w-3 h-3 text-muted-foreground" />;
    default:
      return <Cuboid className="w-3 h-3 text-muted-foreground" />;
  }
};

const buildLegacyGroups = (runtime: RuntimeInfo, t: TFunction): RuntimeGroupView[] => {
  const online = runtime.status === 'online';
  const diskDetail = formatCapacity(runtime.disk_total_bytes);
  const diskSub = formatBytesUsage(runtime.disk_used_bytes, runtime.disk_total_bytes);

  const hostCpuPercent = runtime.host_cpu_percent ?? runtime.cpu_percent;
  const hostCpuCores = runtime.host_cpu_cores ?? runtime.cpu_cores;
  const hostCpuUsed = runtime.host_cpu_used_cores ?? runtime.cpu_used_cores;
  const hostMemPercent = runtime.host_memory_percent ?? runtime.memory_percent;
  const hostMemTotal = runtime.host_memory_total_bytes ?? runtime.memory_total_bytes;
  const hostMemUsed = runtime.host_memory_used_bytes ?? runtime.memory_used_bytes;

  const dockerCpuPercent = runtime.docker_cpu_percent ?? runtime.cpu_percent;
  const dockerCpuCores = runtime.docker_cpu_cores ?? runtime.cpu_cores;
  const dockerCpuUsed = runtime.docker_cpu_used_cores ?? runtime.cpu_used_cores;
  const dockerMemPercent = runtime.docker_memory_percent ?? runtime.memory_percent;
  const dockerMemTotal = runtime.docker_memory_total_bytes ?? runtime.memory_total_bytes;
  const dockerMemUsed = runtime.docker_memory_used_bytes ?? runtime.memory_used_bytes;

  const dockerHostCpuPct =
    runtime.docker_host_cpu_percent !== undefined
      ? runtime.docker_host_cpu_percent
      : hostCpuCores && hostCpuCores > 0 && dockerCpuUsed !== undefined
        ? (dockerCpuUsed / hostCpuCores) * 100
        : undefined;
  const dockerHostMemPct =
    runtime.docker_host_memory_percent !== undefined
      ? runtime.docker_host_memory_percent
      : hostMemTotal && hostMemTotal > 0 && dockerMemUsed !== undefined
        ? (dockerMemUsed / hostMemTotal) * 100
        : undefined;

  if (runtime.is_docker) {
    return [
      {
        host: {
          key: 'host',
          component: 'host',
          name: t('system_about.server_host', '服务器 (宿主机)'),
          subId: 'host',
          ip: runtime.host_ip || undefined,
          online: true,
          statusText: t('system_about.online', '在线'),
          roleBadge: 'host',
          typeBadge: `${runtime.host_platform || runtime.host_os || runtime.platform || '-'} (${t('system_about.server_tag', '服务器')})`,
          hasChild: true,
          cpuPercent: hostCpuPercent,
          cpuDetail: cpuCoreLabel(hostCpuCores, t),
          cpuSub: formatCpuUsage(hostCpuUsed, hostCpuCores, t),
          memPercent: hostMemPercent,
          memDetail: formatCapacity(hostMemTotal),
          memSub: formatBytesUsage(hostMemUsed, hostMemTotal),
          diskPercent: runtime.disk_percent,
          diskDetail,
          diskSub,
          startedAt: formatTimeWithTz(runtime.host_started_at || runtime.started_at, 'UTC'),
        },
        children: [
          {
            key: 'docker',
            component: 'backend',
            name: runtime.instance_name || '-',
            subId: runtime.instance_id || '-',
            containerLabel: t('system_about.container_label', '容器 · {{id}}', { id: runtime.instance_id || '-' }),
            online,
            statusText: online ? t('system_about.online', '在线') : (runtime.status || t('system_about.unknown', '未知')),
            roleBadge: runtime.role || 'master',
            typeBadge: `${runtime.platform || '-'} (Docker)`,
            isChild: true,
            isLastChild: true,
            cpuPercent: dockerCpuPercent,
            cpuDetail: cpuCoreLabel(dockerCpuCores, t),
            cpuSub: formatCpuUsage(dockerCpuUsed, dockerCpuCores, t),
            cpuExtraSub: dockerHostCpuPct !== undefined ? t('system_about.host_share', '占服务器 {{pct}}', { pct: formatPct(dockerHostCpuPct) }) : undefined,
            memPercent: dockerMemPercent,
            memDetail: formatCapacity(dockerMemTotal),
            memSub: formatBytesUsage(dockerMemUsed, dockerMemTotal),
            memExtraSub: dockerHostMemPct !== undefined ? t('system_about.host_share', '占服务器 {{pct}}', { pct: formatPct(dockerHostMemPct) }) : undefined,
            diskPercent: runtime.disk_percent,
            diskDetail,
            diskSub,
            startedAt: formatTimeWithTz(runtime.started_at, 'UTC'),
          },
        ],
      },
    ];
  }

  return [
    {
      host: {
        key: 'server',
        component: 'host',
        name: runtime.instance_name || '-',
        subId: runtime.instance_id || '-',
        ip: runtime.host_ip || undefined,
        online,
        statusText: online ? t('system_about.online', '在线') : (runtime.status || t('system_about.unknown', '未知')),
        roleBadge: runtime.role || 'master',
        typeBadge: runtime.host_platform || runtime.host_os || runtime.platform || '-',
        cpuPercent: runtime.cpu_percent,
        cpuDetail: cpuCoreLabel(runtime.cpu_cores, t),
        cpuSub: formatCpuUsage(runtime.cpu_used_cores, runtime.cpu_cores, t),
        memPercent: runtime.memory_percent,
        memDetail: formatCapacity(runtime.memory_total_bytes),
        memSub: formatBytesUsage(runtime.memory_used_bytes, runtime.memory_total_bytes),
        diskPercent: runtime.disk_percent,
        diskDetail,
        diskSub,
        startedAt: formatTimeWithTz(runtime.started_at, 'UTC'),
      },
      children: [],
    },
  ];
};

const buildTopologyGroups = (hosts: HostGroupInfo[], t: TFunction): RuntimeGroupView[] =>
  hosts.map((h, hIdx) => {
    const children: RuntimeRowView[] = (h.services || []).map((svc, sIdx, arr) => {
      const cpuCores = svc.cpu_cores ?? undefined;
      const cpuUsed = svc.cpu_used_cores ?? undefined;
      const memTotal = svc.memory_total_bytes ?? undefined;
      const memUsed = svc.memory_used_bytes ?? undefined;
      const diskTotal = svc.disk_total_bytes ?? undefined;
      const diskUsed = svc.disk_used_bytes ?? undefined;
      const dataUsed = svc.data_used_bytes ?? undefined;

      const fallbackLabel = svc.component === 'database'
        ? t('system_about.external_managed', '外部托管')
        : t('system_about.pending_probe', '待探针就绪');

      return {
        key: `${h.key}-${svc.key}-${sIdx}`,
        component: svc.component,
        name: svc.name,
        subId: svc.sub_id,
        containerLabel: svc.container_label || t('system_about.container_label', '容器 · {{id}}', { id: svc.sub_id }),
        online: svc.online,
        statusText: svc.status_text || (svc.online ? t('system_about.online', '在线') : t('system_about.offline', '离线')),
        roleBadge: svc.role_badge,
        typeBadge: svc.type_badge,
        extraInfo: svc.extra_info || undefined,
        isChild: true,
        isLastChild: sIdx === arr.length - 1,
        cpuPercent: svc.cpu_percent,
        cpuDetail: cpuCoreLabel(cpuCores, t),
        cpuSub: formatCpuUsage(cpuUsed, cpuCores, t),
        cpuExtraSub:
          svc.host_cpu_percent !== null && svc.host_cpu_percent !== undefined
            ? t('system_about.host_share', '占服务器 {{pct}}', { pct: formatPct(svc.host_cpu_percent) })
            : undefined,
        cpuFallback: cpuCores ? t('system_about.quota_label', '配额 {{cores}}', { cores: cpuCoreLabel(cpuCores, t) }) : fallbackLabel,
        memPercent: svc.memory_percent,
        memDetail: formatCapacity(memTotal),
        memSub: formatBytesUsage(memUsed, memTotal),
        memExtraSub:
          svc.host_memory_percent !== null && svc.host_memory_percent !== undefined
            ? t('system_about.host_share', '占服务器 {{pct}}', { pct: formatPct(svc.host_memory_percent) })
            : undefined,
        memFallback: memUsed ? t('system_about.used_label', '已用 {{bytes}}', { bytes: formatUsedBytes(memUsed) }) : fallbackLabel,
        diskPercent: svc.disk_percent,
        diskDetail: formatCapacity(diskTotal) || formatUsedBytes(dataUsed),
        diskSub: formatBytesUsage(diskUsed, diskTotal) || (svc.data_label || ''),
        diskExtraSub:
          diskTotal && svc.data_label ? svc.data_label : undefined,
        diskFallback: svc.data_label || fallbackLabel,
        startedAt: formatTimeWithTz(svc.started_at, 'UTC'),
      };
    });

    const hostCores = h.cpu_cores ?? undefined;
    const hostCpuUsed = h.cpu_used_cores ?? undefined;
    const hostMemTotal = h.memory_total_bytes ?? undefined;
    const hostMemUsed = h.memory_used_bytes ?? undefined;
    const hostDiskTotal = h.disk_total_bytes ?? undefined;
    const hostDiskUsed = h.disk_used_bytes ?? undefined;

    const allocCpuText =
      h.allocated_cpu_cores && h.allocated_cpu_cores > 0
        ? t('system_about.allocated_label', '已分配 {{val}}', { val: cpuCoreLabel(h.allocated_cpu_cores, t) })
        : undefined;
    const allocMemText =
      h.allocated_memory_bytes && h.allocated_memory_bytes > 0
        ? t('system_about.allocated_label', '已分配 {{val}}', { val: formatCapacity(h.allocated_memory_bytes) })
        : undefined;

    const dataDiskView: DataDiskView | undefined = h.data_disk
      ? {
          percent: h.data_disk.percent,
          detail: formatCapacity(h.data_disk.total_bytes),
          subText: t('system_about.data_disk_usage', '数据盘 {{usage}}', { usage: formatBytesUsage(h.data_disk.used_bytes, h.data_disk.total_bytes) }),
          extraSubText: h.service_data_label || undefined,
        }
      : undefined;

    const hostRow: RuntimeRowView = {
      key: h.key,
      component: 'host',
      name: h.name,
      subId: h.sub_id,
      ip: h.ip || undefined,
      online: h.online,
      statusText: h.status_text || (h.online ? t('system_about.online', '在线') : t('system_about.offline', '离线')),
      roleBadge: h.role_badge,
      typeBadge: h.type_badge,
      topologyBadge: h.topology_badge || undefined,
      hasChild: children.length > 0,
      isNewHostGroup: hIdx > 0,
      cpuPercent: h.cpu_percent,
      cpuDetail: cpuCoreLabel(hostCores, t),
      cpuSub: formatCpuUsage(hostCpuUsed, hostCores, t),
      cpuExtraSub: allocCpuText,
      cpuFallback: allocCpuText || t('system_about.external_node', '外部节点'),
      memPercent: h.memory_percent,
      memDetail: formatCapacity(hostMemTotal),
      memSub: formatBytesUsage(hostMemUsed, hostMemTotal),
      memExtraSub: allocMemText,
      memFallback: allocMemText || t('system_about.external_node', '外部节点'),
      diskPercent: h.disk_percent,
      diskDetail: formatCapacity(hostDiskTotal),
      diskSub: dataDiskView
        ? t('system_about.system_disk_usage', '系统盘 {{usage}}', { usage: formatBytesUsage(hostDiskUsed, hostDiskTotal) })
        : formatBytesUsage(hostDiskUsed, hostDiskTotal),
      diskExtraSub: !dataDiskView ? (h.service_data_label || undefined) : undefined,
      diskFallback: h.service_data_label || t('system_about.external_storage', '外部存储'),
      dataDisk: dataDiskView,
      startedAt: formatTimeWithTz(h.started_at, 'UTC'),
    };

    return { host: hostRow, children };
  });

const RuntimePanel: React.FC<{ runtime: RuntimeInfo; isLight: boolean }> = ({ runtime, isLight }) => {
  const { t } = useTranslation();
  const groups: RuntimeGroupView[] =
    runtime.hosts && runtime.hosts.length > 0
      ? buildTopologyGroups(runtime.hosts, t)
      : buildLegacyGroups(runtime, t);

  const flatRows: RuntimeRowView[] = groups.flatMap((g) => [g.host, ...g.children]);
  const isMultiHost = groups.length > 1;

  return (
    <Card>
      {isMultiHost && (
        <div className="px-3.5 pt-3 pb-0 flex flex-wrap items-center justify-between gap-2 text-[11px] text-muted-foreground">
          <span>
            {t('system_about.multi_host_summary', '分布式多宿主机部署 · 共 {{count}} 台宿主机节点', { count: groups.length })}
          </span>
          <div className="flex items-center gap-1.5">
            {groups.map((g) => (
              <Badge key={g.host.key} variant="secondary">
                {g.host.name.replace(' (宿主机)', '')}
                {g.host.ip ? ` · ${g.host.ip}` : ''}
              </Badge>
            ))}
          </div>
        </div>
      )}

      {/* 手机端：多宿主机卡片 + 各自所属二级服务实例列表 */}
      <div className="md:hidden p-3 space-y-3">
        {groups.map((group) => {
          const primaryRow = group.host;
          return (
            <div key={primaryRow.key} className={`rounded-md border border-border px-3 py-2.5 space-y-2.5 ${SITE_SURFACE_SOFT}`}>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 min-w-0">
                  <div className="w-7 h-7 rounded-md border border-border bg-background flex items-center justify-center shrink-0 relative">
                    <Server className="w-3.5 h-3.5 text-foreground" />
                    <span
                      className={`absolute -bottom-0.5 -right-0.5 w-2 h-2 rounded-full ring-2 ring-card ${
                        primaryRow.online ? 'bg-emerald-500' : 'bg-muted-foreground/40'
                      }`}
                    />
                  </div>
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-foreground truncate">
                      {primaryRow.name}
                    </div>
                    <div className="flex items-center gap-2 text-[10px] font-mono text-muted-foreground truncate leading-tight">
                      <span>{primaryRow.subId}</span>
                      {primaryRow.ip && <span>{primaryRow.ip}</span>}
                    </div>
                  </div>
                </div>
                <div className="flex flex-wrap items-center justify-end gap-1 shrink-0">
                  <Badge variant={primaryRow.online ? 'success' : 'secondary'}>
                    <span className={`w-1 h-1 rounded-full ${primaryRow.online ? 'bg-emerald-500' : 'bg-muted-foreground'}`} />
                    {primaryRow.statusText}
                  </Badge>
                  <Badge variant="outline">{primaryRow.roleBadge}</Badge>
                  {primaryRow.topologyBadge && <Badge variant="secondary">{primaryRow.topologyBadge}</Badge>}
                </div>
              </div>

              <div className="grid grid-cols-3 gap-1.5 pt-2 border-t border-border">
                <div className={`rounded-md border border-border py-1.5 ${SITE_SURFACE}`}>
                  <MetricRing percent={primaryRow.cpuPercent} isLight={isLight} label="CPU" detail={primaryRow.cpuDetail} subText={primaryRow.cpuSub} extraSubText={primaryRow.cpuExtraSub} fallbackText={primaryRow.cpuFallback} stacked />
                </div>
                <div className={`rounded-md border border-border py-1.5 ${SITE_SURFACE}`}>
                  <MetricRing percent={primaryRow.memPercent} isLight={isLight} label={t('system_about.memory', '内存')} detail={primaryRow.memDetail} subText={primaryRow.memSub} extraSubText={primaryRow.memExtraSub} fallbackText={primaryRow.memFallback} stacked />
                </div>
                <div className={`rounded-md border border-border py-1.5 ${SITE_SURFACE}`}>
                  <MetricRing percent={primaryRow.diskPercent} isLight={isLight} label={primaryRow.dataDisk ? t('system_about.system_disk', '系统盘') : t('system_about.storage', '存储')} detail={primaryRow.diskDetail} subText={primaryRow.diskSub} extraSubText={primaryRow.diskExtraSub} fallbackText={primaryRow.diskFallback} stacked />
                </div>
              </div>

              {primaryRow.dataDisk && (
                <div className={`rounded-md border border-border px-2.5 py-2 flex items-center justify-between ${SITE_SURFACE}`}>
                  <span className="text-[11px] font-medium text-foreground">{t('system_about.dedicated_data_disk', '独立数据盘')}</span>
                  <MetricRing
                    percent={primaryRow.dataDisk.percent}
                    isLight={isLight}
                    detail={primaryRow.dataDisk.detail}
                    subText={primaryRow.dataDisk.subText}
                    extraSubText={primaryRow.dataDisk.extraSubText}
                  />
                </div>
              )}

              <div className="space-y-1.5 pt-2 border-t border-border">
                <div className="flex items-center justify-between gap-2 text-[11px]">
                  <span className="text-muted-foreground shrink-0">{t('system_about.os_env', '系统环境')}</span>
                  <span className="text-foreground truncate">{primaryRow.typeBadge}</span>
                </div>
                <div className="flex items-center justify-between gap-2 text-[11px]">
                  <span className="text-muted-foreground shrink-0">{t('system_about.started_at', '启动时间')}</span>
                  <span className="tabular-nums text-foreground whitespace-nowrap">{primaryRow.startedAt}</span>
                </div>
              </div>

              {group.children.length > 0 && (
                <div className="pt-2 border-t border-dashed border-border">
                  <div className="flex items-center gap-1 text-[10px] text-muted-foreground mb-1.5">
                    <CornerDownRight className="w-3 h-3 shrink-0" />
                    <span>{t('system_about.child_services', '所属服务与容器实例 ({{count}})', { count: group.children.length })}</span>
                  </div>
                  <div className="ml-1.5 pl-2.5 border-l-2 border-border space-y-2">
                    {group.children.map((childRow) => (
                      <div key={childRow.key} className={`rounded-md border border-border/80 p-2.5 space-y-2 ${SITE_SURFACE}`}>
                        <div className="flex items-center justify-between gap-2">
                          <div className="flex items-center gap-2 min-w-0">
                            <div className="w-6 h-6 rounded-md border border-border/80 bg-background/80 flex items-center justify-center shrink-0 relative">
                              {renderServiceIcon(childRow.component)}
                              <span
                                className={`absolute -bottom-0.5 -right-0.5 w-1.5 h-1.5 rounded-full ring-2 ring-card ${
                                  childRow.online ? 'bg-emerald-500' : 'bg-muted-foreground/40'
                                }`}
                              />
                            </div>
                            <div className="min-w-0">
                              <div className="text-xs font-medium text-foreground truncate">
                                {childRow.name}
                              </div>
                              <div className="text-[10px] font-mono text-muted-foreground truncate leading-tight">
                                {childRow.containerLabel || t('system_about.container_label', '容器 · {{id}}', { id: childRow.subId })}
                              </div>
                            </div>
                          </div>
                          <div className="flex flex-wrap items-center justify-end gap-1 shrink-0">
                            <Badge variant={childRow.online ? 'success' : 'secondary'}>
                              <span className={`w-1 h-1 rounded-full ${childRow.online ? 'bg-emerald-500' : 'bg-muted-foreground'}`} />
                              {childRow.statusText}
                            </Badge>
                            <Badge variant="outline">{childRow.roleBadge}</Badge>
                            {childRow.typeBadge && <Badge variant="secondary">{childRow.typeBadge}</Badge>}
                          </div>
                        </div>

                        {childRow.extraInfo && (
                          <div className="text-[10px] text-muted-foreground tabular-nums">
                            {childRow.extraInfo}
                          </div>
                        )}

                        <div className="grid grid-cols-3 gap-1.5 pt-2 border-t border-border/70">
                          <div className="rounded-md border border-border/70 py-1.5 bg-card/60">
                            <MetricRing percent={childRow.cpuPercent} isLight={isLight} label="CPU" detail={childRow.cpuDetail} subText={childRow.cpuSub} extraSubText={childRow.cpuExtraSub} fallbackText={childRow.cpuFallback} stacked />
                          </div>
                          <div className="rounded-md border border-border/70 py-1.5 bg-card/60">
                            <MetricRing percent={childRow.memPercent} isLight={isLight} label={t('system_about.memory', '内存')} detail={childRow.memDetail} subText={childRow.memSub} extraSubText={childRow.memExtraSub} fallbackText={childRow.memFallback} stacked />
                          </div>
                          <div className="rounded-md border border-border/70 py-1.5 bg-card/60">
                            <MetricRing percent={childRow.diskPercent} isLight={isLight} label={t('system_about.storage', '存储')} detail={childRow.diskDetail} subText={childRow.diskSub} extraSubText={childRow.diskExtraSub} fallbackText={childRow.diskFallback} stacked />
                          </div>
                        </div>

                        <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-border/70 text-[11px]">
                          <span className="text-muted-foreground shrink-0">{t('system_about.started_at', '启动时间')}</span>
                          <span className="tabular-nums text-foreground whitespace-nowrap">{childRow.startedAt}</span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          );
        })}
      </div>

      {/* 桌面端：table 保证表头与数据列严格对齐，支持单机多实例树形嵌套与多宿主机分组 */}
      <div className="hidden md:block p-3">
        <div className={`rounded-md border border-border overflow-x-auto ${SITE_SURFACE_SOFT}`}>
          <table className="w-full border-collapse text-left">
            <thead>
              <tr className="text-[11px] text-muted-foreground border-b border-border">
                <th className="font-normal px-3 py-1.5 whitespace-nowrap">{t('system_about.col_instance', '实例')}</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">{t('common.status')}</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">{t('system_about.col_role_env', '角色与环境')}</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">CPU</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">{t('system_about.memory', '内存')}</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">{t('system_about.col_storage_disk', '存储 / 数据盘')}</th>
                <th className="font-normal px-2.5 py-1.5 whitespace-nowrap">{t('system_about.started_at', '启动时间')}</th>
              </tr>
            </thead>
            <tbody>
              {flatRows.map((row) => (
                <tr
                  key={row.key}
                  className={`align-middle ${
                    row.isChild
                      ? 'border-t border-dashed border-border/80 bg-muted/30 dark:bg-black/20'
                      : row.isNewHostGroup
                        ? 'border-t-2 border-border bg-card/60 dark:bg-card/30'
                        : 'bg-card/60 dark:bg-card/30'
                  }`}
                >
                  <td className={`relative min-w-[200px] ${row.isChild ? 'pl-[25px] pr-2.5 py-2' : 'px-3 py-2.5'}`}>
                    {row.hasChild && (
                      <span className="absolute left-[25px] top-[38px] bottom-0 w-px bg-border pointer-events-none" />
                    )}
                    {row.isChild ? (
                      <>
                        {!row.isLastChild && (
                          <span className="absolute left-[25px] top-0 bottom-0 w-px bg-border pointer-events-none" />
                        )}
                        <span className="absolute left-[25px] top-0 h-1/2 w-3.5 border-l border-b border-border rounded-bl-md pointer-events-none" />
                        <div className="pl-5 flex items-center gap-2 min-w-0">
                          <div className="w-6 h-6 rounded-md border border-border/80 bg-background/80 flex items-center justify-center shrink-0 relative">
                            {renderServiceIcon(row.component)}
                            <span
                              className={`absolute -bottom-0.5 -right-0.5 w-1.5 h-1.5 rounded-full ring-2 ring-card ${
                                row.online ? 'bg-emerald-500' : 'bg-muted-foreground/40'
                              }`}
                            />
                          </div>
                          <div className="min-w-0 leading-tight">
                            <div className="text-xs font-medium text-foreground truncate max-w-[170px]">
                              {row.name}
                            </div>
                            <div className="text-[10px] font-mono text-muted-foreground truncate max-w-[170px]">
                              {row.containerLabel || t('system_about.container_label', '容器 · {{id}}', { id: row.subId })}
                            </div>
                          </div>
                        </div>
                      </>
                    ) : (
                      <div className="flex items-center gap-2 min-w-0">
                        <div className="w-7 h-7 rounded-md border border-border bg-background flex items-center justify-center shrink-0 relative">
                          <Server className="w-3.5 h-3.5 text-foreground" />
                          <span
                            className={`absolute -bottom-0.5 -right-0.5 w-2 h-2 rounded-full ring-2 ring-card ${
                              row.online ? 'bg-emerald-500' : 'bg-muted-foreground/40'
                            }`}
                          />
                        </div>
                        <div className="min-w-0 leading-tight">
                          <div className="text-xs font-semibold text-foreground truncate max-w-[190px]">
                            {row.name}
                          </div>
                          <div className="flex items-center gap-2 text-[10px] font-mono text-muted-foreground leading-tight whitespace-nowrap">
                            <span>{row.subId}</span>
                            {row.ip && <span>{row.ip}</span>}
                          </div>
                        </div>
                      </div>
                    )}
                  </td>
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <Badge variant={row.online ? 'success' : 'secondary'}>
                      <span className={`w-1 h-1 rounded-full ${row.online ? 'bg-emerald-500' : 'bg-muted-foreground'}`} />
                      {row.statusText}
                    </Badge>
                  </td>
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <div className="flex flex-col gap-1">
                      <div className="flex items-center gap-1">
                        <Badge variant="outline">{row.roleBadge}</Badge>
                        {row.typeBadge && <Badge variant="secondary">{row.typeBadge}</Badge>}
                        {row.topologyBadge && <Badge variant="secondary">{row.topologyBadge}</Badge>}
                      </div>
                      {row.extraInfo && (
                        <span className="text-[10px] tabular-nums text-muted-foreground leading-none">
                          {row.extraInfo}
                        </span>
                      )}
                    </div>
                  </td>
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <MetricRing
                      percent={row.cpuPercent}
                      isLight={isLight}
                      detail={row.cpuDetail}
                      subText={row.cpuSub}
                      extraSubText={row.cpuExtraSub}
                      fallbackText={row.cpuFallback}
                    />
                  </td>
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <MetricRing
                      percent={row.memPercent}
                      isLight={isLight}
                      detail={row.memDetail}
                      subText={row.memSub}
                      extraSubText={row.memExtraSub}
                      fallbackText={row.memFallback}
                    />
                  </td>
                  <td className="px-2.5 py-2 whitespace-nowrap">
                    <div className="flex items-center gap-3">
                      <MetricRing
                        percent={row.diskPercent}
                        isLight={isLight}
                        detail={row.diskDetail}
                        subText={row.diskSub}
                        extraSubText={row.diskExtraSub}
                        fallbackText={row.diskFallback}
                      />
                      {row.dataDisk && (
                        <MetricRing
                          percent={row.dataDisk.percent}
                          isLight={isLight}
                          detail={row.dataDisk.detail}
                          subText={row.dataDisk.subText}
                          extraSubText={row.dataDisk.extraSubText}
                        />
                      )}
                    </div>
                  </td>
                  <td className="px-2.5 py-2 text-xs tabular-nums text-foreground whitespace-nowrap">
                    {row.startedAt}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </Card>
  );
};

const SystemAbout: React.FC = () => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const [loading, setLoading] = useState(true);
  const [commits, setCommits] = useState<Commit[]>([]);
  const [current, setCurrent] = useState<Commit | null>(null);
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [expanded, setExpanded] = useState(false);

  useEffect(() => {
    const fetchInfo = async () => {
      try {
        const res = await request.get('/system/about') as any;
        if (res?.success) {
          setCommits(res.commits || []);
          setCurrent(res.current || null);
          setRuntime(res.runtime || null);
        } else {
          message.error(t('system_about.fetch_failed', '获取系统信息失败'));
        }
      } catch (e: any) {
        message.error(e.message || t('system_about.fetch_failed', '获取系统信息失败'));
      } finally {
        setLoading(false);
      }
    };
    fetchInfo();
  }, []);

  if (loading) {
    return (
      <div className="flex items-center justify-center h-[60vh]">
        <Spin size="large" />
      </div>
    );
  }

  return (
    <div className="max-w-6xl mx-auto space-y-4 pb-8 text-foreground">
      <div className="flex flex-col gap-0.5 pb-3 mb-1 border-b border-border">
        <div className="text-[13px] font-bold text-foreground leading-tight">{t('menu.system_about')}</div>
        <div className="text-[10.5px] text-muted-foreground leading-normal">
          {t('system_about.subtitle', '查看运行状态、当前版本与近期更新记录')}
        </div>
      </div>

      {runtime && <RuntimePanel runtime={runtime} isLight={isLight} />}

      {current && (
        <Card className="p-5">
          <div className="flex flex-col md:flex-row gap-5 items-start md:items-center justify-between">
            <div className="flex items-center gap-4">
              <div className={`w-12 h-12 rounded-lg border border-border flex items-center justify-center shrink-0 ${SITE_SURFACE}`}>
                <MonitorPlay className="w-5 h-5 text-foreground" />
              </div>
              <div>
                <div className="flex items-center gap-2 mb-1.5">
                  <h2 className="text-sm font-semibold m-0 text-foreground">{t('common.system_version')}</h2>
                  <Badge variant="default">LATEST</Badge>
                </div>
                <div className="flex items-center gap-2">
                  <span className="inline-flex items-center gap-1 text-sm text-muted-foreground">
                    <TagIcon className="w-3.5 h-3.5" />
                    {current.version}
                  </span>
                  <span className="rounded-md border border-border bg-muted px-2 py-0.5 text-xs font-mono text-muted-foreground">
                    {current.short_hash}
                  </span>
                </div>
              </div>
            </div>
            <div className="text-left md:text-right w-full md:w-auto">
              <div className="text-sm font-medium text-foreground mb-1.5">{current.message}</div>
              <div className="flex items-center md:justify-end gap-4 text-xs text-muted-foreground">
                <span className="inline-flex items-center gap-1.5"><User className="w-3.5 h-3.5" /> {current.author}</span>
                <span className="inline-flex items-center gap-1.5"><Calendar className="w-3.5 h-3.5" /> {formatTimeWithTz(current.date)}</span>
              </div>
            </div>
          </div>
        </Card>
      )}

      <Card className="overflow-hidden">
        <div className="flex items-center gap-2 px-5 py-4 border-b border-border">
          <GitCommit className="w-4 h-4 text-muted-foreground shrink-0" />
          <h3 className="text-sm font-semibold m-0 text-foreground">{t('system_about.changelog', '更新记录')}</h3>
          <Badge variant="secondary">{t('system_about.recent_commits', '最近 10 次提交')}</Badge>
        </div>

        <div className="p-5">
          <div className="relative border-l border-border ml-3 space-y-5">
            {(expanded ? commits : commits.slice(0, 3)).map((c) => (
              <div key={c.hash} className="relative pl-6">
                <div
                  className={`absolute -left-[5px] top-3 w-2.5 h-2.5 rounded-full border-2 border-card ${
                    c.is_current ? 'bg-foreground' : 'bg-muted-foreground/40'
                  }`}
                />

                <div
                  className={`rounded-md border p-4 transition-colors ${
                    c.is_current
                      ? `border-border ${SITE_SURFACE_SOFT}`
                      : 'border-border/70 bg-card'
                  }`}
                >
                  <div className="flex flex-wrap items-center gap-2 mb-2">
                    <span className="inline-flex items-center gap-1 text-sm font-medium text-foreground">
                      <TagIcon className="w-3.5 h-3.5 text-muted-foreground" />
                      {c.version}
                    </span>
                    <span className="rounded-md border border-border bg-muted px-2 py-0.5 text-xs font-mono text-muted-foreground">
                      {c.short_hash}
                    </span>
                    {c.is_current && <Badge variant="default">{t('system_about.current_version', '当前版本')}</Badge>}
                  </div>

                  <p className={`text-sm mb-3 m-0 ${c.is_current ? 'text-foreground font-medium' : 'text-muted-foreground'}`}>
                    {c.message || t('system_about.no_commit_msg', '(无提交说明)')}
                  </p>

                  <div className="flex flex-wrap items-center gap-4 text-xs text-muted-foreground">
                    <span className="inline-flex items-center gap-1.5"><User className="w-3.5 h-3.5" /> {c.author}</span>
                    <span className="inline-flex items-center gap-1.5"><Calendar className="w-3.5 h-3.5" /> {formatTimeWithTz(c.date)}</span>
                  </div>
                </div>
              </div>
            ))}
          </div>

          {commits.length > 3 && (
            <div className="mt-6 text-center">
              <button
                type="button"
                onClick={() => setExpanded(!expanded)}
                className="inline-flex items-center gap-1.5 h-9 px-4 rounded-md border border-border bg-background text-sm font-medium text-foreground hover:bg-muted transition-colors cursor-pointer"
              >
                {expanded ? (
                  <>{t('system_about.collapse_history', '收起历史记录')} <ChevronUp className="w-4 h-4" /></>
                ) : (
                  <>{t('system_about.expand_more', '展开更多记录 ({{count}})', { count: commits.length - 3 })} <ChevronDown className="w-4 h-4" /></>
                )}
              </button>
            </div>
          )}
        </div>
      </Card>
    </div>
  );
};

export default SystemAbout;
