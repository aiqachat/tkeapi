import React, { useCallback, useEffect, useState } from 'react';

const POLARITY_STORAGE_KEY = 'mp_live_quotes_polarity_v1';
type ColorPolarity = 'benefit' | 'ticker';

function savedQuotePolarity(): ColorPolarity {
  try {
    return localStorage.getItem(POLARITY_STORAGE_KEY) === 'ticker' ? 'ticker' : 'benefit';
  } catch {
    return 'benefit';
  }
}

export function useQuotePolarity() {
  const [polarity, setPolarity] = useState(savedQuotePolarity);
  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === POLARITY_STORAGE_KEY || event.key === null) setPolarity(savedQuotePolarity());
    };
    window.addEventListener('storage', sync);
    return () => window.removeEventListener('storage', sync);
  }, []);
  const togglePolarity = useCallback(() => {
    setPolarity((prev) => {
      const next = prev === 'benefit' ? 'ticker' : 'benefit';
      try {
        localStorage.setItem(POLARITY_STORAGE_KEY, next);
      } catch {
        /* ignore storage quota */
      }
      return next;
    });
  }, []);
  return [polarity, togglePolarity] as const;
}

// benefit=绿降红涨（省钱利好绿），ticker=红跌绿涨（经典金融盘口色）
export function sparklineColors(isLight: boolean, polarity: ColorPolarity) {
  const green = isLight ? '#059669' : '#0ecb81';
  const red = isLight ? '#e11d48' : '#f6465d';
  return {
    down: polarity === 'benefit' ? green : red,
    up: polarity === 'benefit' ? red : green,
    steady: isLight ? '#94a3b8' : '#71717a',
  };
}

type Colors = ReturnType<typeof sparklineColors>;

/**
 * 专为「按天 / 事件驱动调价」设计的微缩阶梯面积走势图（参考券商/行情终端迷你走势）
 * - 水平段代表稳定维持期，平滑阶梯跃迁代表调价事件节点
 * - 底部附带垂直渐变光晕、历史节点微圆点与右端实时锚点呼吸圆点
 */
export const DiscountSparkline: React.FC<{
  points: number[];
  colors: Colors;
  direction: keyof Colors;
  label?: string;
  width?: number;
  height?: number;
}> = ({ points, colors, direction, label, width = 112, height = 34 }) => {
  const strokeColor = colors[direction];
  const isSteady = direction === 'steady';
  const cleanPts = points.length >= 2 ? points : points.length === 1 ? [points[0], points[0]] : [1, 1];

  const padX = 5;
  const padTop = 6;
  const padBottom = 6;
  const innerW = width - padX * 2;
  const innerH = height - padTop - padBottom;

  const minV = Math.min(...cleanPts);
  const maxV = Math.max(...cleanPts);
  const span = maxV - minV;

  const toY = (v: number): number => {
    if (span <= 1e-6) {
      return padTop + innerH * 0.52;
    }
    const ratio = (v - minV) / span;
    return padTop + innerH * (1 - ratio);
  };

  // 构建阶梯折线坐标：在每次变动处先水平维持再平滑过渡到新折扣，尾段延伸至最右锚点
  const coords: Array<{ x: number; y: number; isEvent: boolean }> = [];
  const segCount = cleanPts.length;
  const tailHoldWidth = innerW * 0.16;
  const stepZoneW = innerW - tailHoldWidth;

  for (let i = 0; i < segCount; i += 1) {
    const x =
      segCount <= 1
        ? padX
        : padX + (i / (segCount - 1)) * stepZoneW;
    const y = toY(cleanPts[i]);
    if (i > 0) {
      const prev = coords[coords.length - 1];
      const stepX = prev.x + (x - prev.x) * 0.62;
      coords.push({ x: stepX, y: prev.y, isEvent: false });
    }
    coords.push({ x, y, isEvent: i > 0 });
  }
  const lastCoord = coords[coords.length - 1];
  const endX = width - padX;
  coords.push({ x: endX, y: lastCoord.y, isEvent: false });

  const linePath = coords
    .map((pt, idx) => `${idx === 0 ? 'M' : 'L'}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`)
    .join(' ');
  const areaPath = `${linePath} L${endX.toFixed(1)},${(height - 2).toFixed(1)} L${padX.toFixed(1)},${(
    height - 2
  ).toFixed(1)} Z`;

  const eventDots = isSteady ? [] : coords.filter((pt) => pt.isEvent);

  return (
    <svg
      role={label ? 'img' : undefined}
      aria-label={label}
      preserveAspectRatio="none"
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      style={{ display: 'block', overflow: 'visible', flexShrink: 0 }}
    >
      {label && <title>{label}</title>}
      {/* 基准参考虚线 */}
      <line
        x1={padX}
        y1={height / 2}
        x2={endX}
        y2={height / 2}
        stroke="currentColor"
        strokeOpacity={0.12}
        strokeDasharray="2 2"
        strokeWidth={1}
      />

      {/* 渐变面积填充（复用顶层共享 defs，千级模型滚动零重复 DOM 节点） */}
      <path d={areaPath} fill={`url(#lq-spark-${direction})`} />

      {/* 阶梯主趋势线 */}
      <path
        d={linePath}
        fill="none"
        stroke={strokeColor}
        strokeWidth={1.75}
        strokeLinecap="round"
        strokeLinejoin="round"
        strokeDasharray={isSteady ? '3 3' : undefined}
      />

      {/* 历史变动事件微节点（最多展示最近 4 个，避免密集拥挤） */}
      {eventDots.slice(-4, -1).map((pt, idx) => (
        <circle
          key={idx}
          cx={pt.x}
          cy={pt.y}
          r={1.8}
          fill={strokeColor}
          fillOpacity={0.75}
        />
      ))}

      {/* 右端当前最新折扣发光锚点 */}
      {!isSteady && (
        <circle cx={endX} cy={lastCoord.y} r={5} fill={strokeColor} fillOpacity={0.18} />
      )}
      <circle cx={endX} cy={lastCoord.y} r={2.5} fill={strokeColor} />
    </svg>
  );
};

// 全页共享 SVG 渐变，避免每个模型重复挂载 defs 节点。
export function SparklineGradients({ colors }: { colors: Colors }) {
  return <svg width={0} height={0} aria-hidden="true" style={{ position: 'absolute', pointerEvents: 'none', opacity: 0 }}>
    <defs>
      {(['down', 'up', 'steady'] as const).map(direction =>
        <linearGradient key={direction} id={`lq-spark-${direction}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor={colors[direction]} stopOpacity={direction === 'steady' ? 0.1 : 0.28} />
          <stop offset="100%" stopColor={colors[direction]} stopOpacity={0} />
        </linearGradient>
      )}
    </defs>
  </svg>;
}
