/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Grid } from 'antd';
import { Image as ImageIcon, Box, MessageSquare, Wrench, LayoutGrid, Cuboid, ListOrdered, Mic, Plug } from 'lucide-react';

type LogTypeTabOption = {
  value: string;
  label: string;
  icon: React.ReactNode;
};

export function buildLogTypeTabOptions(
  t: any,
  opts?: { includeKlingExtension?: boolean },
): LogTypeTabOption[] {
  const list: LogTypeTabOption[] = [
    { value: '视觉', label: t('logs.type_vision', '视觉'), icon: <ImageIcon size={14} /> },
    { value: '3D', label: t('logs.type_3d', '3D'), icon: <Box size={14} /> },
    { value: '聊天', label: t('logs.type_chat', '聊天'), icon: <MessageSquare size={14} /> },
    { value: '音频', label: t('logs.type_audio', '音频'), icon: <Mic size={14} /> },
    { value: '向量', label: t('logs.type_embedding', '向量'), icon: <Cuboid size={14} /> },
    { value: '排序', label: t('logs.type_rerank', '排序'), icon: <ListOrdered size={14} /> },
    { value: '其它', label: t('logs.type_other', '其它'), icon: <Wrench size={14} /> },
    { value: '全部', label: t('logs.type_all', '全部'), icon: <LayoutGrid size={14} /> },
  ];
  if (opts?.includeKlingExtension) {
    list.push({ value: '扩展接口', label: t('logs.type_kling_extension', '扩展接口'), icon: <Plug size={14} /> });
  }
  return list;
}

function orderWithDefaultFirst(options: LogTypeTabOption[], defaultFirst: string): LogTypeTabOption[] {
  const idx = options.findIndex((o) => o.value === defaultFirst);
  if (idx <= 0) return options;
  return [options[idx], ...options.slice(0, idx), ...options.slice(idx + 1)];
}

type LogTypeTabsProps = {
  value: string;
  onChange: (value: string) => void;
  options: LogTypeTabOption[];
  defaultFirst: string;
  isLight: boolean;
  themeToken: { colorFillAlter?: string; colorTextSecondary?: string };
};

export function LogTypeTabs({ value, onChange, options, defaultFirst, isLight, themeToken }: LogTypeTabsProps) {
  const screens = Grid.useBreakpoint();
  const isMobile = Boolean(screens.xs) || (Boolean(screens.sm) && !screens.md);
  const ordered = useMemo(() => orderWithDefaultFirst(options, defaultFirst), [options, defaultFirst]);
  const containerRef = useRef<HTMLDivElement>(null);
  const btnRefs = useRef<(HTMLDivElement | null)[]>([]);
  const measuredOnceRef = useRef(false);
  const [indicator, setIndicator] = useState({ x: 0, width: 0, animate: false });

  useLayoutEffect(() => {
    if (isMobile) {
      measuredOnceRef.current = false;
      return undefined;
    }
    const update = () => {
      const idx = ordered.findIndex((o) => o.value === value);
      const el = btnRefs.current[idx];
      if (!el) return;
      const animate = measuredOnceRef.current;
      measuredOnceRef.current = true;
      setIndicator({ x: el.offsetLeft, width: el.offsetWidth, animate });
    };

    update();
    const parent = containerRef.current;
    if (!parent || typeof ResizeObserver === 'undefined') return undefined;
    const ro = new ResizeObserver(update);
    ro.observe(parent);
    return () => ro.disconnect();
  }, [value, ordered, isMobile]);

  if (isMobile) {
    return (
      <div
        style={{
          display: 'flex',
          flexWrap: 'wrap',
          alignItems: 'center',
          gap: '4px',
          borderRadius: '10px',
          background: themeToken?.colorFillAlter || (isLight ? '#fafafa' : '#1d1d1d'),
          padding: '4px',
          width: '100%',
          boxSizing: 'border-box',
        }}
      >
        {ordered.map((opt) => {
          const isActive = value === opt.value;
          return (
            <button
              key={opt.value}
              type="button"
              onClick={() => onChange(opt.value)}
              style={{
                flex: '1 0 auto',
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                whiteSpace: 'nowrap',
                border: 'none',
                borderRadius: '7px',
                padding: '0 10px',
                minHeight: '36px',
                fontSize: '13.5px',
                fontWeight: 500,
                transition: 'background-color 0.2s, color 0.2s',
                cursor: 'pointer',
                background: isActive ? 'rgb(72, 72, 72)' : 'transparent',
                boxShadow: isActive ? '0 1px 2px 0 rgba(0, 0, 0, 0.08)' : 'none',
                color: isActive ? '#fff' : (themeToken?.colorTextSecondary || (isLight ? '#71717a' : '#a1a1aa')),
                gap: '5px',
                WebkitTapHighlightColor: 'transparent',
              }}
            >
              {opt.icon}
              <span>{opt.label}</span>
            </button>
          );
        })}
      </div>
    );
  }

  return (
    <div
      className="log-type-tabs-scroll"
      style={{
        maxWidth: '100%',
        overflowX: 'auto',
        overflowY: 'hidden',
        scrollbarWidth: 'none',
        minWidth: 0,
      }}
    >
      <div
        ref={containerRef}
        style={{
          position: 'relative',
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRadius: '8px',
          background: themeToken?.colorFillAlter || (isLight ? '#fafafa' : '#1d1d1d'),
          padding: '4px',
          height: '32px',
          minWidth: 'max-content',
        }}
      >
        <div
          aria-hidden
          style={{
            position: 'absolute',
            top: 4,
            left: 0,
            height: 'calc(100% - 8px)',
            width: indicator.width,
            borderRadius: 6,
            background: 'rgb(72, 72, 72)',
            boxShadow: '0 1px 2px 0 rgba(0, 0, 0, 0.05)',
            transform: `translateX(${indicator.x}px)`,
            transition: indicator.animate
              ? 'transform 0.28s cubic-bezier(0.4, 0, 0.2, 1), width 0.28s cubic-bezier(0.4, 0, 0.2, 1)'
              : 'none',
            pointerEvents: 'none',
            zIndex: 0,
          }}
        />
        {ordered.map((opt, i) => {
          const isActive = value === opt.value;
          return (
            <div
              key={opt.value}
              ref={(node) => { btnRefs.current[i] = node; }}
              onClick={() => onChange(opt.value)}
              style={{
                position: 'relative',
                zIndex: 1,
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
                whiteSpace: 'nowrap',
                borderRadius: '6px',
                padding: '0 16px',
                height: '100%',
                fontSize: '14px',
                fontWeight: 500,
                transition: 'color 0.2s',
                cursor: 'pointer',
                background: 'transparent',
                color: isActive ? '#fff' : (themeToken?.colorTextSecondary || (isLight ? '#71717a' : '#a1a1aa')),
                gap: '6px',
                flexShrink: 0,
              }}
            >
              {opt.icon}
              {opt.label}
            </div>
          );
        })}
      </div>
    </div>
  );
}
