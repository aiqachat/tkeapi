/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { useCallback, useEffect, useMemo, useState } from 'react';
import { fetchActivePlugins, peekActivePlugins } from '../../utils/activePlugins';
import { subscribeAdminPluginsChange } from '../../utils/adminPlugins';
import {
  BUILTIN_STORAGE_PROVIDERS,
  PLUGIN_STORAGE_PROVIDERS,
  getStorageProvider,
  isPluginStorageProvider,
} from './providers';
import type { StorageProviderMeta } from './types';

function extractActivePluginNames(list: any[] | null | undefined): string[] {
  if (!Array.isArray(list)) return [];
  return list
    .map((item) => String(item?.name || '').trim())
    .filter(Boolean);
}

/**
 * 响应式获取当前站点可用的对象存储服务商（系统内置 + 已启用插件内置）。
 * 开源版未编译第三方存储插件时 `PLUGIN_STORAGE_PROVIDERS` 为空，零额外网络请求。
 */
export function useAvailableStorageProviders() {
  const hasCompiledPluginProviders = PLUGIN_STORAGE_PROVIDERS.length > 0;

  const [enabledNames, setEnabledNames] = useState<string[]>(() =>
    hasCompiledPluginProviders ? extractActivePluginNames(peekActivePlugins()) : [],
  );

  useEffect(() => {
    if (!hasCompiledPluginProviders) return;
    let alive = true;
    const load = () => {
      fetchActivePlugins()
        .then((res) => {
          if (!alive) return;
          setEnabledNames(extractActivePluginNames(res?.active_plugins));
        })
        .catch(() => {
          if (!alive) return;
          setEnabledNames([]);
        });
    };
    load();
    const unsub = subscribeAdminPluginsChange(load);
    return () => {
      alive = false;
      unsub();
    };
  }, [hasCompiledPluginProviders]);

  const enabledSet = useMemo(() => new Set(enabledNames), [enabledNames]);

  const enabledPluginProviders = useMemo<StorageProviderMeta[]>(
    () =>
      PLUGIN_STORAGE_PROVIDERS.filter(
        (p) => Boolean(p.pluginName) && enabledSet.has(p.pluginName as string),
      ),
    [enabledSet],
  );

  const availableProviders = useMemo<StorageProviderMeta[]>(
    () => [...BUILTIN_STORAGE_PROVIDERS, ...enabledPluginProviders],
    [enabledPluginProviders],
  );

  const isProviderEnabled = useCallback(
    (providerKey: string): boolean => {
      const meta = getStorageProvider(providerKey);
      if (!isPluginStorageProvider(meta)) return true;
      return Boolean(meta.pluginName && enabledSet.has(meta.pluginName));
    },
    [enabledSet],
  );

  return {
    builtinProviders: BUILTIN_STORAGE_PROVIDERS,
    enabledPluginProviders,
    availableProviders,
    isProviderEnabled,
  };
}
