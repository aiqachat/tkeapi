/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from '../../i18n';
import type {
  RegionGroup,
  SiteStorageProfileBrief,
  SiteStorageSettingsData,
  StorageProfile,
  StorageProviderMeta,
} from './types';

const TOS_REGION_GROUPS: RegionGroup[] = [
  {
    get group() { return i18n.t('storage.tos_group_cn', '🇨🇳 国内版 - 火山引擎'); },
    regions: [
      { get label() { return i18n.t('storage.region_cn_beijing', '华北2（北京）'); }, region: 'cn-beijing', endpointExternal: 'https://tos-cn-beijing.volces.com', endpointInternal: 'https://tos-cn-beijing.ivolces.com' },
      { get label() { return i18n.t('storage.region_cn_guangzhou', '华南1（广州）'); }, region: 'cn-guangzhou', endpointExternal: 'https://tos-cn-guangzhou.volces.com', endpointInternal: 'https://tos-cn-guangzhou.ivolces.com' },
      { get label() { return i18n.t('storage.region_cn_shanghai', '华东2（上海）'); }, region: 'cn-shanghai', endpointExternal: 'https://tos-cn-shanghai.volces.com', endpointInternal: 'https://tos-cn-shanghai.ivolces.com' },
      { get label() { return i18n.t('storage.region_cn_hongkong', '中国香港'); }, region: 'cn-hongkong', endpointExternal: 'https://tos-cn-hongkong.volces.com', endpointInternal: 'https://tos-cn-hongkong.ivolces.com' },
      { get label() { return i18n.t('storage.region_ap_southeast_1', '亚太东南（柔佛）'); }, region: 'ap-southeast-1', endpointExternal: 'https://tos-ap-southeast-1.volces.com', endpointInternal: 'https://tos-ap-southeast-1.ivolces.com' },
      { get label() { return i18n.t('storage.region_ap_southeast_3', '亚太东南（雅加达）'); }, region: 'ap-southeast-3', endpointExternal: 'https://tos-ap-southeast-3.volces.com', endpointInternal: 'https://tos-ap-southeast-3.ivolces.com' },
    ]
  },
  {
    get group() { return i18n.t('storage.tos_group_intl', '🌏 海外版 - BytePlus'); },
    regions: [
      { id: 'byteplus:ap-southeast-1', label: 'Asia Pacific (Johor)', region: 'ap-southeast-1', endpointExternal: 'https://tos-ap-southeast-1.bytepluses.com', endpointInternal: 'https://tos-ap-southeast-1.ibytepluses.com' },
      { id: 'byteplus:cn-hongkong', label: 'China (Hong Kong)', region: 'cn-hongkong', endpointExternal: 'https://tos-cn-hongkong.bytepluses.com', endpointInternal: 'https://tos-cn-hongkong.ibytepluses.com' },
      { id: 'byteplus:ap-southeast-3', label: 'Asia Pacific (Jakarta)', region: 'ap-southeast-3', endpointExternal: 'https://tos-ap-southeast-3.bytepluses.com', endpointInternal: 'https://tos-ap-southeast-3.ibytepluses.com' },
      { id: 'byteplus:cn-beijing', label: 'China (Beijing)', region: 'cn-beijing', endpointExternal: 'https://tos-cn-beijing.bytepluses.com.cn', endpointInternal: 'https://tos-cn-beijing.ibytepluses.com.cn' },
      { id: 'byteplus:cn-guangzhou', label: 'China (Guangzhou)', region: 'cn-guangzhou', endpointExternal: 'https://tos-cn-guangzhou.bytepluses.com.cn', endpointInternal: 'https://tos-cn-guangzhou.ibytepluses.com.cn' },
      { id: 'byteplus:cn-shanghai', label: 'China (Shanghai)', region: 'cn-shanghai', endpointExternal: 'https://tos-cn-shanghai.bytepluses.com.cn', endpointInternal: 'https://tos-cn-shanghai.ibytepluses.com.cn' },
    ]
  }
];

const ALL_TOS_REGIONS = TOS_REGION_GROUPS.flatMap(g => g.regions);

/** 已保存的地域 + 请求地址 → 下拉唯一值。旧配置的 bp- 前缀视为国际版 */
function tosOptionIdFromSaved(region?: string, endpoint?: string): string | undefined {
  if (!region) return undefined;
  const official = region.replace(/^bp-/, '');
  if ((endpoint || '').includes('bytepluses.com') || region.startsWith('bp-')) {
    return `byteplus:${official}`;
  }
  return official;
}

function matchTosRegion(regionOrId: string, endpointHint?: string) {
  const byId = ALL_TOS_REGIONS.find(r => r.id === regionOrId);
  if (byId) return byId;
  const official = regionOrId.replace(/^bp-/, '');
  const matches = ALL_TOS_REGIONS.filter(r => r.region === official);
  if (matches.length <= 1) return matches[0];
  const international = (endpointHint || '').includes('bytepluses.com') || regionOrId.startsWith('bp-');
  return matches.find(r => (international
    ? r.endpointExternal.includes('bytepluses.com')
    : r.endpointExternal.includes('volces.com'))) || matches[0];
}

const COS_REGION_GROUPS: RegionGroup[] = [
  {
    get group() { return i18n.t('storage.cos_group_cn', '🇨🇳 中国大陆'); },
    regions: [
      { get label() { return i18n.t('storage.cos_beijing', '北京'); }, region: 'ap-beijing', endpointExternal: 'https://cos.ap-beijing.myqcloud.com', endpointInternal: 'https://cos-internal.ap-beijing.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_nanjing', '南京'); }, region: 'ap-nanjing', endpointExternal: 'https://cos.ap-nanjing.myqcloud.com', endpointInternal: 'https://cos-internal.ap-nanjing.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_shanghai', '上海'); }, region: 'ap-shanghai', endpointExternal: 'https://cos.ap-shanghai.myqcloud.com', endpointInternal: 'https://cos-internal.ap-shanghai.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_guangzhou', '广州'); }, region: 'ap-guangzhou', endpointExternal: 'https://cos.ap-guangzhou.myqcloud.com', endpointInternal: 'https://cos-internal.ap-guangzhou.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_chengdu', '成都'); }, region: 'ap-chengdu', endpointExternal: 'https://cos.ap-chengdu.myqcloud.com', endpointInternal: 'https://cos-internal.ap-chengdu.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_chongqing', '重庆'); }, region: 'ap-chongqing', endpointExternal: 'https://cos.ap-chongqing.myqcloud.com', endpointInternal: 'https://cos-internal.ap-chongqing.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_hongkong', '香港'); }, region: 'ap-hongkong', endpointExternal: 'https://cos.ap-hongkong.myqcloud.com', endpointInternal: 'https://cos-internal.ap-hongkong.tencentcos.cn' },
    ],
  },
  {
    get group() { return i18n.t('storage.cos_group_intl', '🌏 境外'); },
    regions: [
      { get label() { return i18n.t('storage.cos_singapore', '新加坡'); }, region: 'ap-singapore', endpointExternal: 'https://cos.ap-singapore.myqcloud.com', endpointInternal: 'https://cos-internal.ap-singapore.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_tokyo', '东京'); }, region: 'ap-tokyo', endpointExternal: 'https://cos.ap-tokyo.myqcloud.com', endpointInternal: 'https://cos-internal.ap-tokyo.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_seoul', '首尔'); }, region: 'ap-seoul', endpointExternal: 'https://cos.ap-seoul.myqcloud.com', endpointInternal: 'https://cos-internal.ap-seoul.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_bangkok', '曼谷'); }, region: 'ap-bangkok', endpointExternal: 'https://cos.ap-bangkok.myqcloud.com', endpointInternal: 'https://cos-internal.ap-bangkok.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_jakarta', '雅加达'); }, region: 'ap-jakarta', endpointExternal: 'https://cos.ap-jakarta.myqcloud.com', endpointInternal: 'https://cos-internal.ap-jakarta.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_siliconvalley', '硅谷'); }, region: 'na-siliconvalley', endpointExternal: 'https://cos.na-siliconvalley.myqcloud.com', endpointInternal: 'https://cos-internal.na-siliconvalley.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_ashburn', '弗吉尼亚'); }, region: 'na-ashburn', endpointExternal: 'https://cos.na-ashburn.myqcloud.com', endpointInternal: 'https://cos-internal.na-ashburn.tencentcos.cn' },
      { get label() { return i18n.t('storage.cos_frankfurt', '法兰克福'); }, region: 'eu-frankfurt', endpointExternal: 'https://cos.eu-frankfurt.myqcloud.com', endpointInternal: 'https://cos-internal.eu-frankfurt.tencentcos.cn' },
    ],
  },
];

const ALL_COS_REGIONS = COS_REGION_GROUPS.flatMap(g => g.regions);

/** 系统内置存储服务商（开源版与商业版恒包含：火山引擎 TOS、腾讯云 COS） */
export const BUILTIN_STORAGE_PROVIDERS: StorageProviderMeta[] = [
  {
    key: 'tos',
    source: 'system',
    get name() { return i18n.t('storage.provider_tos_name', '火山引擎 TOS'); },
    shortName: 'TOS',
    get brand() { return i18n.t('storage.provider_tos_brand', '火山引擎 / BytePlus'); },
    get tag() { return i18n.t('storage.tag_recommended', '推荐'); },
    brandColor: '#1664ff',
    get description() { return i18n.t('storage.provider_tos_desc', '字节跳动旗下高可用对象存储服务，兼容 S3 协议，支持大文件分片直传与全球加速'); },
    docUrl: 'https://console.volcengine.com/tos',
    fieldKeys: {
      keyId: 'tos_access_key',
      keyIdLabel: 'Access Key',
      get keyIdPlaceholder() { return i18n.t('storage.tos_key_id_ph', '火山引擎 Access Key (AK)'); },
      keySecret: 'tos_secret_key',
      keySecretLabel: 'Secret Key',
      get keySecretPlaceholder() { return i18n.t('storage.tos_key_secret_ph', '火山引擎 Secret Key (SK)'); },
      region: 'tos_region',
      endpoint: 'tos_endpoint',
      endpointPlaceholder: 'https://tos-cn-beijing.volces.com',
      bucket: 'tos_bucket',
      get bucketExtra() { return i18n.t('storage.tos_bucket_extra', '对象存储桶名称'); },
      pathPrefix: 'tos_path_prefix',
      customDomain: 'tos_custom_domain',
    },
    regionGroups: TOS_REGION_GROUPS,
    allRegions: ALL_TOS_REGIONS,
    normalizeRegion: (region?: string) => String(region || '').trim().replace(/^bp-/, ''),
    resolveRegionOptionId: tosOptionIdFromSaved,
    detectNetworkType: (ep?: string) => {
      const endpoint = (ep || '').toLowerCase();
      return endpoint.includes('ivolces.com') || endpoint.includes('ibytepluses.com') ? 'internal' : 'external';
    },
    resolveEndpoint: (region: string, networkType: 'external' | 'internal', endpointHint?: string) => {
      const found = matchTosRegion(region, endpointHint);
      if (found) {
        return networkType === 'internal' ? found.endpointInternal : found.endpointExternal;
      }
      const official = String(region || '').trim().replace(/^byteplus:/, '').replace(/^bp-/, '');
      if (!official) return '';
      const hint = String(endpointHint || '').toLowerCase();
      if (hint.includes('bytepluses.com') || region.startsWith('byteplus:') || region.startsWith('bp-')) {
        const suffix = hint.includes('.com.cn') ? 'com.cn' : 'com';
        return networkType === 'internal'
          ? `https://tos-${official}.ibytepluses.${suffix}`
          : `https://tos-${official}.bytepluses.${suffix}`;
      }
      return networkType === 'internal'
        ? `https://tos-${official}.ivolces.com`
        : `https://tos-${official}.volces.com`;
    },
    isConfigured: (values: Record<string, any>) => {
      return !!(values?.tos_access_key && (values?.tos_bucket || values?.tos_endpoint));
    },
  },
  {
    key: 'cos',
    source: 'system',
    get name() { return i18n.t('storage.provider_cos_name', '腾讯云 COS'); },
    shortName: 'COS',
    get brand() { return i18n.t('storage.provider_cos_brand', '腾讯云 Tencent Cloud'); },
    brandColor: '#0052d9',
    get description() { return i18n.t('storage.provider_cos_desc', '腾讯云海量、安全、低成本、高可靠的云端存储服务，支持内网专线互通'); },
    docUrl: 'https://console.cloud.tencent.com/cos',
    fieldKeys: {
      keyId: 'cos_secret_id',
      keyIdLabel: 'SecretId',
      get keyIdPlaceholder() { return i18n.t('storage.cos_key_id_ph', '腾讯云 API 密钥 SecretId'); },
      keySecret: 'cos_secret_key',
      keySecretLabel: 'SecretKey',
      get keySecretPlaceholder() { return i18n.t('storage.cos_key_secret_ph', '腾讯云 API 密钥 SecretKey'); },
      region: 'cos_region',
      endpoint: 'cos_endpoint',
      endpointPlaceholder: 'https://cos.ap-beijing.myqcloud.com',
      bucket: 'cos_bucket',
      get bucketExtra() { return i18n.t('storage.cos_bucket_extra', '需包含 APPID，例如：example-1250000000'); },
      pathPrefix: 'cos_path_prefix',
      customDomain: 'cos_custom_domain',
    },
    regionGroups: COS_REGION_GROUPS,
    allRegions: ALL_COS_REGIONS,
    detectNetworkType: (ep?: string) => {
      const endpoint = (ep || '').toLowerCase();
      return endpoint.includes('tencentcos.cn') || endpoint.includes('cos-internal.') ? 'internal' : 'external';
    },
    resolveEndpoint: (region: string, networkType: 'external' | 'internal') => {
      const found = ALL_COS_REGIONS.find(r => r.region === region);
      if (found) {
        return networkType === 'internal' ? found.endpointInternal : found.endpointExternal;
      }
      if (!region) return '';
      return networkType === 'internal'
        ? `https://cos-internal.${region}.tencentcos.cn`
        : `https://cos.${region}.myqcloud.com`;
    },
    isConfigured: (values: Record<string, any>) => {
      return !!(values?.cos_secret_id && (values?.cos_bucket || values?.cos_endpoint));
    },
  },
];

/** 物理级解耦自动发现插件内置存储服务商（如商业版 ThirdPartyStorage；开源版剥离目录后自动为空数组） */
const pluginStorageModules = import.meta.glob<{
  PLUGIN_STORAGE_PROVIDERS?: StorageProviderMeta[];
}>('../../pages/Plugins/*/storageProviders.ts', { eager: true });

export const PLUGIN_STORAGE_PROVIDERS: StorageProviderMeta[] = Object.values(pluginStorageModules)
  .flatMap((mod) => (Array.isArray(mod?.PLUGIN_STORAGE_PROVIDERS) ? mod.PLUGIN_STORAGE_PROVIDERS : []))
  .map((p) => ({ ...p, source: 'plugin' as const }));

/** 当前编译包全部已注册的对象存储服务商（系统内置 + 插件内置） */
export const STORAGE_PROVIDERS: StorageProviderMeta[] = [
  ...BUILTIN_STORAGE_PROVIDERS,
  ...PLUGIN_STORAGE_PROVIDERS,
];

export function isPluginStorageProvider(provider: StorageProviderMeta | string): boolean {
  const meta = typeof provider === 'string' ? getStorageProvider(provider) : provider;
  return meta.source === 'plugin' || Boolean(meta.pluginName);
}

export function getStorageProvider(key: string): StorageProviderMeta {
  return STORAGE_PROVIDERS.find(p => p.key === key) || STORAGE_PROVIDERS[0];
}

export function isKnownStorageProvider(key?: string | null): boolean {
  const k = String(key || '').trim().toLowerCase();
  return Boolean(k) && STORAGE_PROVIDERS.some((p) => p.key === k);
}

export const SITE_STORAGE_DIRS: { dir: string; descKey: string; desc: string }[] = [
  {
    dir: 'users/{UID}/kyc/',
    descKey: 'storage_dir_site_kyc',
    desc: '用户实名认证（KYC）证件，按用户 UID 归档',
  },
  {
    dir: 'users/{UID}/avatar/',
    descKey: 'storage_dir_site_avatar',
    desc: '用户头像；后续其它用户数据同样放在 users/{UID}/ 下',
  },
  {
    dir: 'settings/',
    descKey: 'storage_dir_site_settings',
    desc: '管理后台基础设置上传的图片，如站点 Logo',
  },
  {
    dir: 'channel_cache/{渠道ID}/',
    descKey: 'storage_dir_site_channel_cache',
    desc: '渠道开启「对象存储转存」后保存的模型生成图片 / 视频，按渠道设置的保存天数自动清理',
  },
  {
    dir: 'plugins/{插件名}/',
    descKey: 'storage_dir_site_plugins',
    desc: '插件跟随站点存储（或独立配置不完整回落站点）时的文件，如 plugins/docs_api/images/ API 文档插图、plugins/asset_manager/ 素材管理、plugins/playground_2026/ 创作中心2026、plugins/site_icons/icons/custom/ 手动添加的站点图标；插件单独配置存储时不在此处，直接放在插件自己的路径前缀下',
  },
];

export interface SiteStorageBrief {
  default_provider: string;
  configured_providers: string[];
  default_profile_id?: string;
  profiles?: SiteStorageProfileBrief[];
}

export function isStorageProfileConfigured(
  p: Partial<StorageProfile> | null | undefined,
): boolean {
  if (!p) return false;
  const baseOk = [p.access_key, p.secret_key, p.endpoint].every((v) =>
    Boolean(String(v || '').trim()),
  );
  if (!baseOk) return false;
  const vendor = getStorageProvider(String(p.provider || '').trim().toLowerCase());
  const bucket = String(p.bucket || '').trim();
  if (!bucket) return false;
  if (vendor.fieldKeys.bucketPattern && !vendor.fieldKeys.bucketPattern.test(bucket)) {
    return false;
  }
  return Boolean(vendor.fieldKeys.regionOptional || String(p.region || '').trim());
}

export function formatStorageProfileName(p: {
  name?: string;
  provider: string;
  bucket?: string;
}): string {
  const custom = String(p.name || '').trim();
  if (custom) return custom;
  const vendor = getStorageProvider(p.provider).name;
  const bucket = String(p.bucket || '').trim();
  return bucket ? `${vendor} · ${bucket}` : vendor;
}

/** 将站点存储配置标准化为多实例列表形态（兼容未重启旧后端返回的扁平 TOS/COS 结构） */
export function normalizeSiteStorageSettings(
  raw: Record<string, any> | null | undefined,
): SiteStorageSettingsData {
  if (!raw || typeof raw !== 'object') {
    return { default_profile_id: '', profiles: [], default_provider: 'none' };
  }
  if (Array.isArray(raw.profiles)) {
    const profiles: StorageProfile[] = raw.profiles.map((item: any, idx: number) => {
      const rawVendor = String(item?.provider || 'tos').trim().toLowerCase();
      const provider = isKnownStorageProvider(rawVendor)
        ? getStorageProvider(rawVendor).key
        : rawVendor || 'tos';
      return {
        id: String(item?.id || `storage_${idx + 1}`).trim(),
        name: String(item?.name || '').trim(),
        provider,
        access_key: String(item?.access_key || '').trim(),
        secret_key: String(item?.secret_key || '').trim(),
        endpoint: String(item?.endpoint || '').trim(),
        region: String(item?.region || '').trim(),
        bucket: String(item?.bucket || '').trim(),
        path_prefix: String(item?.path_prefix || '').trim(),
        custom_domain: String(item?.custom_domain || '').trim(),
      };
    });
    const rawDef = String(raw.default_profile_id || '').trim();
    const validDef =
      rawDef && rawDef.toLowerCase() !== 'none' && profiles.some((p) => p.id === rawDef)
        ? rawDef
        : '';
    return {
      default_profile_id: validDef,
      profiles,
      default_provider: validDef
        ? profiles.find((p) => p.id === validDef)?.provider || 'none'
        : 'none',
    };
  }

  // 兼容旧版扁平字段
  const profiles: StorageProfile[] = [];
  const hasAny = (keys: string[]) => keys.some((k) => Boolean(String(raw[k] || '').trim()));
  if (
    hasAny([
      'tos_access_key',
      'tos_secret_key',
      'tos_endpoint',
      'tos_region',
      'tos_bucket',
      'tos_path_prefix',
      'tos_custom_domain',
    ])
  ) {
    profiles.push({
      id: 'legacy_tos',
      name: getStorageProvider('tos').name,
      provider: 'tos',
      access_key: String(raw.tos_access_key || '').trim(),
      secret_key: String(raw.tos_secret_key || '').trim(),
      endpoint: String(raw.tos_endpoint || '').trim(),
      region: String(raw.tos_region || '').trim().replace(/^bp-/, ''),
      bucket: String(raw.tos_bucket || '').trim(),
      path_prefix: String(raw.tos_path_prefix || '').trim(),
      custom_domain: String(raw.tos_custom_domain || '').trim(),
    });
  }
  if (
    hasAny([
      'cos_secret_id',
      'cos_secret_key',
      'cos_endpoint',
      'cos_region',
      'cos_bucket',
      'cos_path_prefix',
      'cos_custom_domain',
    ])
  ) {
    profiles.push({
      id: 'legacy_cos',
      name: getStorageProvider('cos').name,
      provider: 'cos',
      access_key: String(raw.cos_secret_id || '').trim(),
      secret_key: String(raw.cos_secret_key || '').trim(),
      endpoint: String(raw.cos_endpoint || '').trim(),
      region: String(raw.cos_region || '').trim(),
      bucket: String(raw.cos_bucket || '').trim(),
      path_prefix: String(raw.cos_path_prefix || '').trim(),
      custom_domain: String(raw.cos_custom_domain || '').trim(),
    });
  }
  const rawDef = String(raw.default_provider || '').trim().toLowerCase();
  let default_profile_id = '';
  if (rawDef === 'cos' && profiles.some((p) => p.id === 'legacy_cos')) {
    default_profile_id = 'legacy_cos';
  } else if (rawDef !== 'none' && profiles.some((p) => p.id === 'legacy_tos')) {
    default_profile_id = 'legacy_tos';
  }
  return {
    default_profile_id,
    profiles,
    default_provider: default_profile_id
      ? profiles.find((p) => p.id === default_profile_id)?.provider || 'none'
      : 'none',
  };
}

/** 从原始 storage 设置对象提取已配齐凭证的多实例摘要（与后端 ObjectStore::from_settings 口径一致） */
export function parseSiteStorageBrief(storage: Record<string, any> | null | undefined): SiteStorageBrief {
  if (!storage) {
    return { default_provider: 'none', configured_providers: [], default_profile_id: '', profiles: [] };
  }
  const normalized = normalizeSiteStorageSettings(storage);
  const readyProfiles = normalized.profiles.filter(isStorageProfileConfigured);
  const activeDef = readyProfiles.find((p) => p.id === normalized.default_profile_id);
  const default_profile_id = activeDef?.id || '';
  const default_provider = activeDef?.provider || 'none';
  const configured_providers = STORAGE_PROVIDERS.filter((v) =>
    readyProfiles.some((p) => p.provider === v.key),
  ).map((v) => v.key);
  const profiles: SiteStorageProfileBrief[] = readyProfiles.map((p) => ({
    id: p.id,
    name: formatStorageProfileName(p),
    provider: p.provider,
    bucket: p.bucket,
    region: p.region,
    is_default: Boolean(default_profile_id && p.id === default_profile_id),
  }));
  return {
    default_provider,
    configured_providers,
    default_profile_id,
    profiles,
  };
}

/** 返回站点当前生效的默认存储实例摘要（未配置或停用默认时返回 null） */
export function resolveActiveSiteStorageProfile(
  brief: SiteStorageBrief | null | undefined,
): SiteStorageProfileBrief | null {
  if (!brief) return null;
  if (Array.isArray(brief.profiles)) {
    const defId = String(brief.default_profile_id || '').trim();
    if (!defId || defId.toLowerCase() === 'none') return null;
    return brief.profiles.find((p) => p.id === defId) || null;
  }
  const def = String(brief.default_provider || 'none').trim().toLowerCase();
  if (!def || def === 'none' || !brief.configured_providers.includes(def)) return null;
  const meta = getStorageProvider(def);
  return {
    id: def,
    name: meta.name,
    provider: def,
    bucket: '',
    region: '',
    is_default: true,
  };
}

/** 返回站点当前生效的默认存储服务商 key（未配置或设为 none 时返回 null） */
export function resolveActiveSiteStorageKey(brief: SiteStorageBrief | null | undefined): string | null {
  return resolveActiveSiteStorageProfile(brief)?.provider || null;
}
