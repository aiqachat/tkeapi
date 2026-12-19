/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import type { TFunction } from 'i18next';
import { Tooltip } from 'antd';
import { formatApiDateTime } from '../../../utils/timedisplay';
import {
  decodeAvailabilityBars,
  formatAvailabilityLatency,
  type AvailabilityBucketStatus,
  type AvailabilityReason,
  type AvailabilityStatus,
  type PublicAvailabilityDetailVariant,
  type PublicAvailabilityHourBucket,
  type PublicAvailabilitySummary,
  type SignalLevel,
} from './availabilityConfig';

type TranslateFn = TFunction<'model_marketplace', undefined>;

interface StatusPalette {
  dot: string;
  text: string;
}

function getStatusPalette(status: AvailabilityBucketStatus, isLight: boolean): StatusPalette {
  switch (status) {
    case 'normal':
      return {
        dot: '#10b981',
        text: isLight ? '#047857' : '#34d399',
      };
    case 'busy':
      return {
        dot: '#f59e0b',
        text: isLight ? '#b45309' : '#fbbf24',
      };
    case 'degraded':
      return {
        dot: '#eab308',
        text: isLight ? '#a16207' : '#facc15',
      };
    case 'error':
    case 'unavailable':
      return {
        dot: '#ef4444',
        text: isLight ? '#b91c1c' : '#f87171',
      };
    case 'idle':
    default:
      return {
        dot: isLight ? '#d4d4d8' : '#3f3f46',
        text: isLight ? '#71717a' : '#a1a1aa',
      };
  }
}

export function getAvailabilityDotColor(status: AvailabilityStatus): string {
  switch (status) {
    case 'normal':
      return '#10b981';
    case 'busy':
      return '#f59e0b';
    case 'degraded':
      return '#eab308';
    case 'error':
    case 'unavailable':
    default:
      return '#ef4444';
  }
}

function getShortStatusLabel(
  status: AvailabilityBucketStatus,
  reason: AvailabilityReason,
  tp: TranslateFn,
): string {
  if (status === 'normal') return tp('availability_status_normal', '可用');
  if (status === 'busy') {
    return reason === 'rate_limit'
      ? tp('availability_status_busy_429', '繁忙 · 429')
      : tp('availability_status_busy', '繁忙');
  }
  if (status === 'degraded') {
    return reason === 'timeout'
      ? tp('availability_status_degraded_timeout', '波动 · 超时')
      : tp('availability_status_degraded', '波动');
  }
  if (status === 'error') {
    if (reason === 'timeout') return tp('availability_status_error_timeout', '异常 · 超时');
    if (reason === 'rate_limit') return tp('availability_status_error_429', '异常 · 429');
    return tp('availability_status_error', '异常');
  }
  if (status === 'unavailable') return tp('availability_status_unavailable', '不可用');
  return tp('availability_status_idle', '无近期调用');
}

function getSignalLevelText(level: SignalLevel, tp: TranslateFn): string {
  if (level === 'frequent') return tp('availability_signal_frequent', '较多');
  if (level === 'occasional') return tp('availability_signal_occasional', '偶发');
  return tp('availability_signal_none', '无');
}

interface SparkbarItem {
  key: string;
  hourStart?: string;
  status: AvailabilityBucketStatus;
  reason: AvailabilityReason;
  avgLatencyMs?: number | null;
}

interface AvailabilitySparkbarProps {
  items: SparkbarItem[];
  height?: number;
  gap?: number;
  width?: number | string;
  showAvgLatency: boolean;
  interactiveTooltip?: boolean;
  isLight: boolean;
  tp: TranslateFn;
}

const AvailabilitySparkbar: React.FC<AvailabilitySparkbarProps> = ({
  items,
  height = 14,
  gap = 2,
  width = '100%',
  showAvgLatency,
  interactiveTooltip = true,
  isLight,
  tp,
}) => {
  if (items.length === 0) return null;

  return (
    <div
      style={{
        display: 'grid',
        gridTemplateColumns: `repeat(${items.length}, minmax(0, 1fr))`,
        gap,
        width,
        alignItems: 'stretch',
      }}
    >
      {items.map((item, idx) => {
        const palette = getStatusPalette(item.status, isLight);
        const isNormal = item.status === 'normal' || item.status === 'idle';
        const progress = items.length > 1 ? idx / (items.length - 1) : 1;
        const normalAlpha = Number((0.28 + progress * 0.6).toFixed(2));
        const barEl = (
          <div
            key={interactiveTooltip ? undefined : item.key}
            className={interactiveTooltip ? 'mp-avail-detail-bar' : undefined}
            style={{
              height,
              borderRadius: 1.5,
              background: isNormal
                ? isLight
                  ? '#10b981'
                  : '#34d399'
                : palette.dot,
              opacity: isNormal ? normalAlpha : 0.96,
              transition: 'opacity 0.16s ease, transform 0.16s ease',
              cursor: interactiveTooltip ? 'pointer' : 'default',
            }}
          />
        );
        if (!interactiveTooltip) {
          return barEl;
        }
        const hourLabel = item.hourStart ? formatApiDateTime(item.hourStart, 'MM-DD HH:00') : '';
        const statusLabel = getShortStatusLabel(item.status, item.reason, tp);
        const latStr =
          showAvgLatency && item.status !== 'idle'
            ? formatAvailabilityLatency(item.avgLatencyMs)
            : '';

        return (
          <Tooltip
            key={item.key}
            placement="top"
            title={
              <div style={{ fontSize: 12, lineHeight: 1.5 }}>
                {hourLabel && <div style={{ fontWeight: 500 }}>{hourLabel}</div>}
                <div>
                  {statusLabel}
                  {latStr ? ` · ${tp('availability_avg_latency_short', '平均耗时')} ${latStr}` : ''}
                </div>
              </div>
            }
          >
            {barEl}
          </Tooltip>
        );
      })}
    </div>
  );
};

function buildSparkbarFromStatuses(
  statuses: AvailabilityBucketStatus[],
  bucketHours: string[],
): SparkbarItem[] {
  return statuses.map((st, idx) => ({
    key: bucketHours[idx] || String(idx),
    hourStart: bucketHours[idx],
    status: st,
    reason: st === 'busy' ? 'rate_limit' : 'none',
  }));
}

function buildSparkbarFromBuckets(buckets: PublicAvailabilityHourBucket[]): SparkbarItem[] {
  return buckets.map((b) => ({
    key: b.hour_start,
    hourStart: b.hour_start,
    status: b.status,
    reason: b.reason,
    avgLatencyMs: b.avg_latency_ms,
  }));
}

interface CardAvailabilityGraphProps {
  statuses: AvailabilityBucketStatus[];
  summary: PublicAvailabilitySummary;
  isLight: boolean;
  inline?: boolean;
  tp: TranslateFn;
}

/**
 * 列表卡片右侧 1/3 精密信号刻度（Hugging Face / 仪表风格）：
 * 嵌入属性行右侧，0 额外占高；24 段细竖刻度随时间由浅入深渐变（越近越亮），异常段高亮跳出。
 */
export const CardAvailabilityGraph: React.FC<CardAvailabilityGraphProps> = ({
  statuses,
  summary,
  isLight,
  inline = false,
  tp,
}) => {
  if (summary.status === 'unavailable') {
    const p = getStatusPalette('unavailable', isLight);
    return (
      <span
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 5,
          padding: '2px 7px',
          borderRadius: 999,
          fontSize: 11,
          fontWeight: 500,
          lineHeight: '14px',
          color: p.text,
          background: isLight ? 'rgba(239, 68, 68, 0.08)' : 'rgba(239, 68, 68, 0.14)',
          border: `1px solid ${isLight ? 'rgba(239, 68, 68, 0.22)' : 'rgba(248, 113, 113, 0.28)'}`,
          whiteSpace: 'nowrap',
          flexShrink: 0,
          marginLeft: inline ? 0 : 'auto',
        }}
      >
        <span style={{ width: 5, height: 5, borderRadius: '50%', background: p.dot }} />
        <span>{tp('availability_status_unavailable', '不可用')}</span>
      </span>
    );
  }

  if (statuses.length === 0) {
    return null;
  }

  const alertText =
    summary.status !== 'normal' ? getShortStatusLabel(summary.status, summary.reason, tp) : '';
  const alertColor = alertText ? getStatusPalette(summary.status, isLight).text : undefined;
  const total = statuses.length;

  return (
    <div
      className="mp-avail-signal"
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 6,
        flexShrink: 0,
        marginLeft: inline ? 0 : 'auto',
        width: inline ? undefined : '34%',
        minWidth: inline ? undefined : 86,
        maxWidth: inline ? undefined : 118,
      }}
    >
      {alertText && (
        <span
          style={{
            fontSize: 11,
            fontWeight: 500,
            color: alertColor,
            lineHeight: 1,
            whiteSpace: 'nowrap',
            flexShrink: 0,
          }}
        >
          {alertText}
        </span>
      )}
      <div
        style={{
          flex: 1,
          minWidth: inline ? 74 : 0,
          display: 'grid',
          gridTemplateColumns: `repeat(${total}, minmax(0, 1fr))`,
          gap: 1.5,
          alignItems: 'center',
        }}
      >
        {statuses.map((st, idx) => {
          const isNormal = st === 'normal' || st === 'idle';
          // 由左（旧）到右（近）细腻递增透明度，强化时间流逝与实时心跳感
          const progress = total > 1 ? idx / (total - 1) : 1;
          const normalAlpha = Number((0.28 + progress * 0.56).toFixed(2));
          return (
            <div
              key={idx}
              className={isNormal ? 'mp-avail-seg-normal' : undefined}
              style={{
                height: 10,
                borderRadius: 1.5,
                background: isNormal ? undefined : getStatusPalette(st, isLight).dot,
                opacity: isNormal ? normalAlpha : 0.96,
                transition: 'opacity 0.2s ease, background-color 0.2s ease',
              }}
            />
          );
        })}
      </div>
    </div>
  );
};

interface DetailVariantAvailabilityCellProps {
  summary: PublicAvailabilitySummary;
  detailVariant?: PublicAvailabilityDetailVariant | null;
  bucketHours: string[];
  showAvgLatency: boolean;
  showHistoryBar: boolean;
  isLight: boolean;
  textColor: string;
  tp: TranslateFn;
}

/** 详情页定价表每行「可用度」列内联精密时间渐变刻度（无重复标题、与列表页视觉语言统一） */
export const DetailVariantAvailabilityCell: React.FC<DetailVariantAvailabilityCellProps> = ({
  summary,
  detailVariant,
  bucketHours,
  showAvgLatency,
  showHistoryBar,
  isLight,
  textColor,
  tp,
}) => {
  const effectiveSummary: PublicAvailabilitySummary = detailVariant
    ? {
        status: detailVariant.status,
        reason: detailVariant.reason,
        avg_latency_ms: detailVariant.avg_latency_ms,
        bars: summary.bars,
      }
    : summary;

  if (effectiveSummary.status === 'unavailable') {
    const p = getStatusPalette('unavailable', isLight);
    return (
      <span
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: 6,
          fontSize: 12,
          color: p.text,
          whiteSpace: 'nowrap',
        }}
      >
        <span style={{ width: 6, height: 6, borderRadius: '50%', background: p.dot }} />
        <span>{tp('availability_status_unavailable', '不可用')}</span>
      </span>
    );
  }

  const latStr = showAvgLatency ? formatAvailabilityLatency(effectiveSummary.avg_latency_ms) : '';
  const alertText =
    effectiveSummary.status !== 'normal'
      ? getShortStatusLabel(effectiveSummary.status, effectiveSummary.reason, tp)
      : '';
  const alertColor = alertText ? getStatusPalette(effectiveSummary.status, isLight).text : textColor;

  const sparkItems: SparkbarItem[] = showHistoryBar
    ? detailVariant && detailVariant.buckets.length > 0
      ? buildSparkbarFromBuckets(detailVariant.buckets)
      : summary.bars
        ? buildSparkbarFromStatuses(decodeAvailabilityBars(summary.bars), bucketHours)
        : bucketHours.length > 0
          ? buildSparkbarFromStatuses(
              Array.from({ length: bucketHours.length }, () => 'normal' as AvailabilityBucketStatus),
              bucketHours,
            )
          : []
    : [];

  const activeSignals: Array<{ label: string; level: SignalLevel }> = [];
  if (detailVariant) {
    if (detailVariant.signals.rate_limit !== 'none') {
      activeSignals.push({
        label: tp('availability_signal_429', '429 限流'),
        level: detailVariant.signals.rate_limit,
      });
    }
    if (detailVariant.signals.timeout !== 'none') {
      activeSignals.push({
        label: tp('availability_signal_timeout', '响应超时'),
        level: detailVariant.signals.timeout,
      });
    }
    if (detailVariant.signals.upstream_error !== 'none') {
      activeSignals.push({
        label: tp('availability_signal_upstream', '上游异常'),
        level: detailVariant.signals.upstream_error,
      });
    }
  }

  const hasAnyContent =
    sparkItems.length > 0 || Boolean(alertText) || Boolean(latStr) || activeSignals.length > 0;

  if (!hasAnyContent) {
    const p = getStatusPalette('normal', isLight);
    return (
      <Tooltip title={tp('availability_desc_normal', '当前运行稳定')}>
        <span
          style={{
            display: 'inline-block',
            width: 7,
            height: 7,
            borderRadius: '50%',
            background: p.dot,
          }}
        />
      </Tooltip>
    );
  }

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 5, minWidth: 116 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        {sparkItems.length > 0 && (
          <AvailabilitySparkbar
            items={sparkItems}
            height={12}
            gap={2}
            width={116}
            showAvgLatency={showAvgLatency}
            isLight={isLight}
            tp={tp}
          />
        )}
        {alertText && (
          <span
            style={{
              fontSize: 11.5,
              color: alertColor,
              fontWeight: 500,
              whiteSpace: 'nowrap',
              lineHeight: 1.2,
            }}
          >
            {alertText}
          </span>
        )}
        {latStr && (
          <Tooltip
            title={tp(
              'availability_avg_latency_tip',
              '包含完整生成周期的端到端平均总耗时（文本流式、图像与视频模型耗时特征不同）',
            )}
          >
            <span
              style={{
                fontSize: 11.5,
                color: textColor,
                fontVariantNumeric: 'tabular-nums',
                whiteSpace: 'nowrap',
                lineHeight: 1.2,
              }}
            >
              {latStr}
            </span>
          </Tooltip>
        )}
      </div>

      {activeSignals.length > 0 && (
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', fontSize: 11, color: textColor, lineHeight: 1.2 }}>
          {activeSignals.map((sig) => (
            <span
              key={sig.label}
              style={{
                color:
                  sig.level === 'frequent'
                    ? isLight
                      ? '#b91c1c'
                      : '#f87171'
                    : isLight
                      ? '#b45309'
                      : '#fbbf24',
              }}
            >
              {sig.label}:{getSignalLevelText(sig.level, tp)}
            </span>
          ))}
        </div>
      )}
    </div>
  );
};
