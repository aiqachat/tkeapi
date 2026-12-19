/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';

const ICON_VERSIONS_STORAGE_KEY = 'tokensbyte_lobe_icon_versions';

let lobeIconVersions: Record<string, string> = (() => {
  try {
    const raw = localStorage.getItem(ICON_VERSIONS_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') return parsed;
    }
  } catch {
    // ignore storage errors
  }
  return {};
})();

const versionListeners = new Set<() => void>();

export const setLobeIconVersions = (versions: Record<string, string>, replace = false) => {
  if (!versions || typeof versions !== 'object') return;
  const next: Record<string, string> = replace ? {} : { ...lobeIconVersions };
  let changed = replace;
  for (const [k, v] of Object.entries(versions)) {
    if (!k) continue;
    const val = String(v || '');
    if (next[k] !== val) {
      next[k] = val;
      changed = true;
    }
  }
  if (!changed) return;
  lobeIconVersions = next;
  try {
    localStorage.setItem(ICON_VERSIONS_STORAGE_KEY, JSON.stringify(lobeIconVersions));
  } catch {
    // ignore storage errors
  }
  versionListeners.forEach((fn) => fn());
};

/** 内置暗黑模式兼容升级图标的最小缓存版本号，避免浏览器沿用旧单色黑图缓存；管理员二次编辑后会被站点图标库 updated_at 覆盖。 */
const BUILTIN_ICON_MIN_VERSION: Record<string, string> = {
  cursor: 'dm2',
  openai: 'dm2',
  grok: 'dm5',
  claudecode: 'dm2',
  sandai: 'dm2',
};

export const withLobeIconVersion = (src: string): string => {
  if (!src || !src.startsWith('/assets/icons/')) return src;
  if (src.includes('v=')) return src;
  const file = src.split('/').pop() || '';
  const name = decodeURIComponent(file.replace(/\.svg(?:\?.*)?$/i, ''));
  const lower = name.toLowerCase();
  const stored = lobeIconVersions[name] || lobeIconVersions[lower];
  const minVer = BUILTIN_ICON_MIN_VERSION[lower];
  const version = stored && minVer ? `${stored}_${minVer}` : stored || minVer;
  if (!version) return src;
  return `${src}${src.includes('?') ? '&' : '?'}v=${encodeURIComponent(version)}`;
};

interface SmartSvgIconProps {
  src: string;
  alt?: string;
  style?: React.CSSProperties;
  className?: string;
  onError?: (e: React.SyntheticEvent<HTMLImageElement, Event>) => void;
}

/** 原样显示图标文件，与站点图标库预览一致，不按主题反色。 */
const SmartSvgIcon: React.FC<SmartSvgIconProps> = ({ src, alt = "", style = {}, className, onError }) => {
  const [, setTick] = useState(0);

  useEffect(() => {
    const onUpdate = () => setTick((t) => t + 1);
    versionListeners.add(onUpdate);
    return () => {
      versionListeners.delete(onUpdate);
    };
  }, []);

  return (
    <img
      src={withLobeIconVersion(src)}
      alt={alt}
      style={style}
      className={className}
      onError={onError}
    />
  );
};

export default SmartSvgIcon;
