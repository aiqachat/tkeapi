/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type React from 'react';

type StorageProviderKey = string;

interface RegionItem {
  label: string;
  /** 写入配置并参与签名的官方地域代码 */
  region: string;
  /** 下拉唯一值。国内与国际地域代码相同，国际版另给 id，不写入配置 */
  id?: string;
  endpointExternal: string;
  endpointInternal: string;
}

export interface RegionGroup {
  group: string;
  regions: RegionItem[];
}

export interface StorageProviderMeta {
  key: StorageProviderKey;
  /** 来源分类：system=系统内置（TOS/COS），plugin=插件内置（如第三方存储插件提供） */
  source?: 'system' | 'plugin';
  /** 归属插件标识（仅 source === 'plugin' 时填写，如 'third_party_storage'） */
  pluginName?: string;
  /** 归属插件展示名称（如 '第三方存储'） */
  pluginTitle?: string;
  name: string;
  shortName: string;
  brand: string;
  tag?: string;
  description: string;
  icon?: React.ReactNode;
  brandColor?: string;
  docUrl?: string;
  fieldKeys: {
    keyId: string;
    keyIdLabel: string;
    keyIdPlaceholder: string;
    keySecret: string;
    keySecretLabel: string;
    keySecretPlaceholder: string;
    region: string;
    regionLabel?: string;
    regionPlaceholder?: string;
    regionOptional?: boolean;
    endpoint: string;
    endpointLabel?: string;
    endpointPlaceholder?: string;
    bucket: string;
    bucketLabel?: string;
    bucketPlaceholder?: string;
    bucketExtra?: string;
    bucketRequiredMessage?: string;
    bucketPattern?: RegExp;
    bucketPatternMessage?: string;
    listBucketsBtn?: string;
    networkLabel?: string;
    networkExternalLabel?: string;
    networkInternalLabel?: string;
    networkHint?: string;
    pathPrefix: string;
    pathPrefixLabel?: string;
    customDomain: string;
    customDomainLabel?: string;
  };
  regionGroups: RegionGroup[];
  allRegions: RegionItem[];
  defaultEndpoint?: string;
  manualBucketAndRegion?: boolean;
  emptyRegionDisplay?: string;
  networkBadgeTips?: { external: string; internal: string };
  noticeAlert?: string;
  /** 可选：归一化已保存/选择后的地域代码（如兼容历史前缀） */
  normalizeRegion?: (region?: string) => string;
  /** 可选：将已保存的地域与 Endpoint 映射为下拉唯一 option id（国内/海外同地域码场景） */
  resolveRegionOptionId?: (region?: string, endpoint?: string) => string | undefined;
  detectNetworkType: (endpoint?: string) => 'external' | 'internal';
  resolveEndpoint: (region: string, networkType: 'external' | 'internal', endpointHint?: string) => string;
  isConfigured: (values: Record<string, any>) => boolean;
}

export interface TestConnectionResult {
  success: boolean;
  message: string;
}

export interface ListedStorageBucket {
  name: string;
  location: string;
  extranet_endpoint: string;
  intranet_endpoint: string;
}

export interface StorageProfile {
  id: string;
  name: string;
  provider: string;
  access_key: string;
  secret_key: string;
  endpoint: string;
  region: string;
  bucket: string;
  path_prefix: string;
  custom_domain: string;
}

export interface SiteStorageSettingsData {
  default_profile_id: string;
  profiles: StorageProfile[];
  default_provider?: string;
  [key: string]: any;
}

export interface SiteStorageProfileBrief {
  id: string;
  name: string;
  provider: string;
  bucket: string;
  region: string;
  is_default: boolean;
}

