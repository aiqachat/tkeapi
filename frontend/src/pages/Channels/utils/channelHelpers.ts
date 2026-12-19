/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { TFunction } from 'i18next';
import type { Channel } from '../../../types';
import { isKnownStorageProvider, type SiteStorageBrief } from '../../../components/Storage';
import i18n from '../../../i18n';

interface ResolvedChannelStorageStatus {
  providerKey: string | null;
  profileId: string | null;
  profileName: string | null;
  bucket?: string;
  /** 渠道显式指定了对象存储且当前有效命中 */
  isCustomPinned: boolean;
  /** 渠道曾显式指定了对象存储，但该配置已从站点存储设置移除或未配齐 */
  pinnedMissing: boolean;
  /** 渠道配置中原始保存的 tos_storage_provider 值 */
  rawPinnedRef: string;
  defaultDisabled: boolean;
}

/** 与后端 tos_persist::resolve_object_store_from_settings 判定严格一致；未开启转存或列表未就绪时返回 null */
export function resolveChannelStorageStatus(
  config: Record<string, any> | null | undefined,
  siteStorage: SiteStorageBrief | null | undefined,
): ResolvedChannelStorageStatus | null {
  if (!config?.tos_storage_enabled || !siteStorage) return null;
  const preferRaw = String(config.tos_storage_provider || '').trim();
  const preferLower = preferRaw.toLowerCase();

  if (Array.isArray(siteStorage.profiles)) {
    const profiles = siteStorage.profiles;
    const defId = String(siteStorage.default_profile_id || '').trim();
    const defLower = defId.toLowerCase();
    const defProfile =
      defId && defLower !== 'none'
        ? profiles.find((p) => p.id === defId) ||
          profiles.find((p) => p.id.toLowerCase() === defLower) ||
          null
        : null;

    if (preferRaw) {
      let pinned =
        profiles.find((p) => p.id === preferRaw) ||
        profiles.find((p) => p.id.toLowerCase() === preferLower) ||
        null;
      if (!pinned && isKnownStorageProvider(preferLower)) {
        pinned =
          (defProfile && defProfile.provider === preferLower ? defProfile : null) ||
          profiles.find((p) => p.provider === preferLower) ||
          null;
      }
      if (pinned) {
        return {
          providerKey: pinned.provider,
          profileId: pinned.id,
          profileName: pinned.name,
          bucket: pinned.bucket,
          isCustomPinned: true,
          pinnedMissing: false,
          rawPinnedRef: preferRaw,
          defaultDisabled: false,
        };
      }
      if (defProfile) {
        return {
          providerKey: defProfile.provider,
          profileId: defProfile.id,
          profileName: defProfile.name,
          bucket: defProfile.bucket,
          isCustomPinned: false,
          pinnedMissing: true,
          rawPinnedRef: preferRaw,
          defaultDisabled: false,
        };
      }
      return {
        providerKey: null,
        profileId: null,
        profileName: null,
        isCustomPinned: false,
        pinnedMissing: true,
        rawPinnedRef: preferRaw,
        defaultDisabled: profiles.length > 0 && !defProfile,
      };
    }

    if (defProfile) {
      return {
        providerKey: defProfile.provider,
        profileId: defProfile.id,
        profileName: defProfile.name,
        bucket: defProfile.bucket,
        isCustomPinned: false,
        pinnedMissing: false,
        rawPinnedRef: '',
        defaultDisabled: false,
      };
    }
    return {
      providerKey: null,
      profileId: null,
      profileName: null,
      isCustomPinned: false,
      pinnedMissing: false,
      rawPinnedRef: '',
      defaultDisabled: profiles.length > 0 && !defProfile,
    };
  }

  const configured = siteStorage.configured_providers || [];
  const def = String(siteStorage.default_provider || 'none').trim().toLowerCase();
  if (preferLower && configured.includes(preferLower)) {
    return {
      providerKey: preferLower,
      profileId: preferLower,
      profileName: null,
      isCustomPinned: true,
      pinnedMissing: false,
      rawPinnedRef: preferRaw,
      defaultDisabled: false,
    };
  }
  if (def && def !== 'none' && configured.includes(def)) {
    return {
      providerKey: def,
      profileId: def,
      profileName: null,
      isCustomPinned: false,
      pinnedMissing: Boolean(preferRaw),
      rawPinnedRef: preferRaw,
      defaultDisabled: false,
    };
  }
  return {
    providerKey: null,
    profileId: null,
    profileName: null,
    isCustomPinned: false,
    pinnedMissing: Boolean(preferRaw),
    rawPinnedRef: preferRaw,
    defaultDisabled: configured.length > 0 && def === 'none',
  };
}

/** 视频/图片默认基准分辨率档与快捷扩展池 */
const VIDEO_RES_PRESETS = ['480p', '720p', '1080p'] as const;
const IMAGE_RES_PRESETS = ['1k', '2k', '4k'] as const;
export const VIDEO_EXTRA_TAGS = ['540p', '2k', '4k'] as const;
export const RES_SCENE_KEYS = ['text', 'image', 'video'] as const;

/** 与后端 normalize_resolution_label 对齐，保证存库 key（含 `<res>:<scene>`）能命中请求分辨率与场景 */
export function normalizeResKey(raw: string): string {
  const [baseRaw, sceneRaw] = raw.trim().toLowerCase().replace(/\*/g, 'x').split(':');
  let base = (baseRaw || '').trim();
  if (base && /^[0-9]+$/.test(base)) base += 'p';
  const scene = (sceneRaw || '').trim();
  return base && (RES_SCENE_KEYS as readonly string[]).includes(scene) ? `${base}:${scene}` : base;
}

/** 提取某 scopeMap 中已填值的基础分辨率列表（将 `2k:text`、`2k:image` 归并为 `2k` 去重保序） */
export function configuredBaseResList(scopeMap: Record<string, string> | undefined): string[] {
  const out: string[] = [];
  for (const [k, v] of Object.entries(scopeMap || {})) {
    if (!isFilled(v)) continue;
    const base = normalizeResKey(k).split(':')[0];
    if (base && !out.includes(base)) out.push(base);
  }
  return out;
}

/** 判断某分辨率是否已配置任意分场景模型 ID */
export function hasResSceneFilled(scopeMap: Record<string, string> | undefined, res: string): boolean {
  if (!scopeMap || !res) return false;
  return RES_SCENE_KEYS.some(sc => isFilled(scopeMap[`${res}:${sc}`]));
}

/** 高级分辨率输入框占位指引：仅对视频核心档位提示底座，图片模型保持简明 */
export function resPlaceholder(res: string, isVideo?: boolean): string {
  if (isVideo) {
    if (res === '480p') return i18n.t('channels.res_placeholder_480p', '480p 上游模型名（出 480p 原画）');
    if (res === '720p') return i18n.t('channels.res_placeholder_720p', '720p 对应上游模型（级联通常为 480p 底座模型）');
    if (res === '1080p') return i18n.t('channels.res_placeholder_1080p', '1080p 对应上游模型（级联通常为 720p 底座模型）');
    if (res === '2k' || res === '4k') return i18n.t('channels.res_placeholder_high_video', '{{res}} 对应上游模型（级联通常为 1080p 底座模型）', { res });
  }
  return i18n.t('channels.res_placeholder_default', '{{res}} 上游模型名', { res });
}

export type ResModelMapping = Record<string, Record<string, Record<string, string>>>;

export const isFilled = (v: unknown) => !!v && String(v).trim().length > 0;
export const countFilled = (obj?: Record<string, unknown> | null) =>
  Object.values(obj || {}).filter(isFilled).length;

export const COMFYUI_DISPATCH_DEFAULT = 'priority_weight';

export function parseComfyuiServerIds(cfg: Record<string, any> | undefined): number[] {
  const raw = Array.isArray(cfg?.comfyui_server_ids) ? cfg!.comfyui_server_ids : [];
  const ids: number[] = [];
  for (const v of raw) {
    const id = Number(v);
    if (id > 0 && !ids.includes(id)) ids.push(id);
  }
  if (ids.length) return ids;
  const n = Number(cfg?.comfyui_server_id);
  return n > 0 ? [n] : [];
}

export function formatMeltdownRemain(sec: number): string {
  const n = Math.max(0, Math.floor(sec));
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const s = n % 60;
  const sStr = String(s).padStart(2, '0');
  if (h > 0) return i18n.t('channels.meltdown_remain_hms', '{{h}}小时{{m}}分{{s}}秒', { h, m, s: sStr });
  if (m > 0) return i18n.t('channels.meltdown_remain_ms', '{{m}}分{{s}}秒', { m, s: sStr });
  return i18n.t('channels.meltdown_remain_s', '{{s}}秒', { s });
}

/** 设置/删除某模型某 scope 的分辨率映射表 */
export function patchResScope(
  prev: ResModelMapping,
  modelId: string,
  scope: string,
  map: Record<string, string> | null,
): ResModelMapping {
  const scopes = { ...(prev[modelId] || {}) };
  if (!map || Object.keys(map).length === 0) delete scopes[scope];
  else scopes[scope] = map;
  if (Object.keys(scopes).length === 0) {
    const next = { ...prev };
    delete next[modelId];
    return next;
  }
  return { ...prev, [modelId]: scopes };
}

/** 读入/保存共用：规范化分辨率 key、去掉空值；按当前模式（HA 子渠 vs 普通单渠 default）严格隔离并过滤已解绑子渠 */
export function cleanResModelMapping(
  raw: ResModelMapping | Record<string, any> | null | undefined,
  allowedSubIds?: number[],
  isHaGroup?: boolean,
): ResModelMapping {
  const cleaned: ResModelMapping = {};
  for (const [modelId, scopes] of Object.entries(raw || {})) {
    const validScopes: Record<string, Record<string, string>> = {};
    for (const [scope, resMap] of Object.entries((scopes || {}) as Record<string, Record<string, string>>)) {
      if (isHaGroup === true && scope === 'default') continue;
      if (isHaGroup === false && scope !== 'default') continue;
      if (scope !== 'default' && allowedSubIds && !allowedSubIds.includes(Number(scope))) continue;
      const validRes: Record<string, string> = {};
      for (const [res, alias] of Object.entries(resMap || {})) {
        const key = normalizeResKey(String(res || ''));
        if (key && isFilled(alias)) validRes[key] = String(alias).trim();
      }
      if (Object.keys(validRes).length > 0) validScopes[scope] = validRes;
    }
    if (Object.keys(validScopes).length > 0) cleaned[modelId] = validScopes;
  }
  return cleaned;
}

/** 读入/保存共用：清理高可用子渠道独立映射，仅保留当前仍绑定的子渠道与非空别名 */
export function cleanHaModelMapping(
  raw: Record<string, any> | null | undefined,
  allowedSubIds: number[],
): Record<string, Record<string, string>> {
  const cleaned: Record<string, Record<string, string>> = {};
  for (const [mKey, subMap] of Object.entries(raw || {})) {
    const validSubs: Record<string, string> = {};
    for (const [sid, alias] of Object.entries((subMap || {}) as Record<string, string>)) {
      if (allowedSubIds.includes(Number(sid)) && isFilled(alias)) {
        validSubs[sid] = String(alias).trim();
      }
    }
    if (Object.keys(validSubs).length > 0) cleaned[mKey] = validSubs;
  }
  return cleaned;
}

/** 读入/保存共用：清理高可用按模型禁用子渠道列表，仅保留当前仍绑定的子渠道 ID */
export function cleanHaDisabledSubs(
  raw: Record<string, any> | null | undefined,
  allowedSubIds: number[],
): Record<string, number[]> {
  const cleaned: Record<string, number[]> = {};
  for (const [mKey, arr] of Object.entries(raw || {})) {
    if (!Array.isArray(arr)) continue;
    const ids = Array.from(new Set(arr.map(Number).filter(id => id > 0 && allowedSubIds.includes(id))));
    if (ids.length > 0) cleaned[mKey] = ids;
  }
  return cleaned;
}

const NON_MEDIA_TYPE_RE = /聊天|对话|文本|向量|嵌入|语音|音频|音乐|重排|chat|text|llm|embedding|rerank|audio|speech|tts|asr|voice/i;
const NON_MEDIA_ID_RE = /(?:^|[-_/])(embedding|rerank|tts|asr|whisper|bge)(?:$|[-_/\d])/i;
const VIDEO_HINT_RE = /视|video|seedance|kling|runway|luma|minimax.?video|hailuo|vidu|wan2|wanx.*video|sora|veo|pixverse|cogvideo|jimeng.*video|pika|mochi/i;
const IMAGE_HINT_RE = /图|image|seedream|dall|flux|midjourney|sdxl|stable.?diffusion|gpt-image|imagen|jimeng|wanx|qwen-image|kolors|recraft|ideogram|banana/i;

/** 按模型类型推荐基准分辨率档（仅图片/视频模型返回对应预设档，向量/聊天/语音等非生图生视频模型返回空数组） */
export function resPresetsForHint(
  typeName?: string | null,
  modelName?: string | null,
  modelId?: string | null,
  categoryName?: string | null,
): string[] {
  const tName = (typeName || '').trim();
  const mName = (modelName || '').trim();
  const mId = (modelId || '').trim();
  if (
    (tName && NON_MEDIA_TYPE_RE.test(tName)) ||
    NON_MEDIA_ID_RE.test(mId) ||
    NON_MEDIA_ID_RE.test(mName)
  ) {
    return [];
  }
  for (const h of [tName, mName, mId, categoryName]) {
    const n = (h || '').toLowerCase();
    if (!n) continue;
    if (VIDEO_HINT_RE.test(n)) return [...VIDEO_RES_PRESETS];
    if (IMAGE_HINT_RE.test(n)) return [...IMAGE_RES_PRESETS];
  }
  return [];
}

export function resScopeKey(modelId: string, scope: string) {
  return `${modelId}:${scope}`;
}

/** 已选条目对应的当前模型请求 ID；模型表还没对上时保持原 key */
export function selectionModelId(models: any[], midOrId: string): string {
  const key = String(midOrId);
  const match = models.find(m => String(m?.mid) === key);
  const id = match?.model_id != null ? String(match.model_id).trim() : '';
  return id || key;
}

/**
 * 渠道映射在库里按 model_id 存。编辑态改挂到已选 mid 上，
 * 这样模型请求 ID 被改掉之后，输入框不会因为 key 对不上把刚填的值丢掉。
 * 渠道只绑定一个模型、且只剩一个已不存在的旧 key 时，把旧 key 回挂到这个 mid。
 */
export function rekeyMappingToSelection<T>(
  stored: Record<string, T> | null | undefined,
  selected: string[],
  models: any[],
): Record<string, T> {
  const src = stored || {};
  const next: Record<string, T> = {};
  const consumed = new Set<string>();
  for (const raw of selected) {
    const mid = String(raw);
    const modelId = selectionModelId(models, mid);
    if (modelId !== mid && Object.prototype.hasOwnProperty.call(src, modelId) && !consumed.has(modelId)) {
      next[mid] = src[modelId];
      consumed.add(modelId);
      continue;
    }
    if (Object.prototype.hasOwnProperty.call(src, mid) && !consumed.has(mid)) {
      next[mid] = src[mid];
      consumed.add(mid);
    }
  }
  const live = new Set<string>();
  for (const m of models) {
    if (m?.mid) live.add(String(m.mid));
    if (m?.model_id) live.add(String(m.model_id));
  }
  const pending = selected.map(String).filter(mid => !Object.prototype.hasOwnProperty.call(next, mid));
  const dead = Object.keys(src).filter(k => !consumed.has(k) && !live.has(k));
  if (selected.length === 1 && pending.length === 1 && dead.length === 1) {
    next[pending[0]] = src[dead[0]];
    consumed.add(dead[0]);
  }
  for (const [k, v] of Object.entries(src)) {
    if (!consumed.has(k) && !live.has(k) && !Object.prototype.hasOwnProperty.call(next, k)) next[k] = v;
  }
  return next;
}

/** 保存时把已选 mid 写回当前 model_id；对不上的旧 key 原样保留 */
export function rekeyMappingToModelId<T>(
  bySelection: Record<string, T>,
  models: any[],
  selected: string[],
): Record<string, T> {
  const selectedSet = new Set(selected.map(String));
  const next: Record<string, T> = {};
  for (const [key, value] of Object.entries(bySelection)) {
    const outKey = selectedSet.has(key) ? selectionModelId(models, key) : key;
    if (!Object.prototype.hasOwnProperty.call(next, outKey)) next[outKey] = value;
  }
  return next;
}

export function dropRecordKeys<T>(prev: Record<string, T>, drop: Set<string>): Record<string, T> {
  let changed = false;
  const next = { ...prev };
  for (const k of Object.keys(next)) {
    if (drop.has(k)) {
      delete next[k];
      changed = true;
    }
  }
  return changed ? next : prev;
}

export function channelBoundModels(record: Channel): string[] {
  if (!Array.isArray(record.models)) return [];
  return record.models.filter((m) => !!m && String(m).trim());
}

/** 按模型名称 / 模型 ID / MID（含模型 ID 别名）找出「选择模型」里绑定了它的渠道分组 */
export function locateChannelIdsByModel(
  query: string,
  listed: any[],
  unlisted: any[],
  channels: Channel[],
): Set<number> | null {
  const q = query.trim().toLowerCase();
  if (!q) return null;

  const catalog = new Map<string, { name: string; modelId: string; mid: string; alias: string }>();
  const put = (m: any) => {
    const mid = String(m?.mid || '').trim();
    const modelId = String(m?.model_id || '').trim();
    const key = mid || modelId;
    if (!key || catalog.has(key)) return;
    catalog.set(key, {
      name: String(m?.name || modelId || mid),
      modelId,
      mid,
      alias: String(m?.model_id_alias || '').trim(),
    });
  };
  for (const m of listed) put(m);
  for (const m of unlisted) put(m);

  const hit = (name: string, modelId: string, mid: string, alias: string) =>
    [name, modelId, mid, alias].some((v) => v && v.toLowerCase().includes(q));

  const byKey = new Map<string, Channel[]>();
  for (const c of channels) {
    for (const k of channelBoundModels(c)) {
      const list = byKey.get(k);
      if (list) list.push(c);
      else byKey.set(k, [c]);
    }
  }

  const channelIds = new Set<number>();
  const consumed = new Set<string>();

  for (const model of catalog.values()) {
    if (!hit(model.name, model.modelId, model.mid, model.alias)) continue;
    for (const k of [model.mid, model.modelId]) {
      if (!k) continue;
      consumed.add(k);
      for (const c of byKey.get(k) || []) channelIds.add(c.id);
    }
  }

  for (const [k, chs] of byKey) {
    if (consumed.has(k) || !k.toLowerCase().includes(q)) continue;
    for (const c of chs) channelIds.add(c.id);
  }

  return channelIds;
}

/** 解析渠道 config（兼容 string / object） */
export function parseChannelConfig(record: Channel): Record<string, any> {
  try {
    if (!record.config) return {};
    return typeof record.config === 'string' ? JSON.parse(record.config) : record.config;
  } catch {
    return {};
  }
}

export function computeEffectiveUpstreamSchedule(preset: any, cfgObj?: Record<string, any>) {
  const defaultRate = Number(preset?.rate ?? 1.0);
  const defaultPriority = Number(preset?.priority ?? 0);
  const defaultWeight = Number(preset?.weight ?? 1);
  const defaultStatus = (preset?.status ?? 1) === 1 ? 1 : 0;
  const rawOv = cfgObj?.upstream_overrides?.[String(preset?.id)];
  const customPriority = typeof rawOv?.priority === 'number' ? rawOv.priority : undefined;
  const customWeight = typeof rawOv?.weight === 'number' ? rawOv.weight : undefined;
  const customStatus = rawOv?.status === 0 ? 0 : undefined;
  const disableReason =
    customStatus === 0 && typeof rawOv?.disable_reason === 'string' && rawOv.disable_reason
      ? rawOv.disable_reason
      : undefined;
  const customRpmLimit =
    typeof rawOv?.rpm_limit === 'number' && rawOv.rpm_limit > 0
      ? Math.round(rawOv.rpm_limit)
      : undefined;
  const hasCustom =
    customPriority !== undefined ||
    customWeight !== undefined ||
    customStatus !== undefined ||
    customRpmLimit !== undefined;
  return {
    rate: defaultRate,
    priority: customPriority ?? defaultPriority,
    weight: customWeight ?? defaultWeight,
    rpmLimit: customRpmLimit ?? 0,
    status: defaultStatus === 0 ? 0 : (customStatus ?? 1),
    isGroupEnabled: customStatus !== 0,
    disableReason,
    defaultRate,
    defaultPriority,
    defaultWeight,
    defaultStatus,
    customPriority,
    customWeight,
    customStatus,
    customRpmLimit,
    hasCustom,
  };
}

function getQuotaExhaustedDimLabel(t: TFunction, reason: string): string {
  const dim = reason.slice('quota_exhausted:'.length);
  switch (dim) {
    case 'total':
      return t('channels.quota_dim_total', '总额度');
    case 'daily':
      return t('channels.quota_dim_daily', '日额度');
    case 'weekly':
      return t('channels.quota_dim_weekly', '周额度');
    case 'monthly':
      return t('channels.quota_dim_monthly', '月额度');
    default:
      return t('channels.quota_dim_generic', '额度');
  }
}

/** 统一解析本组关闭标签文案、颜色与悬浮提示（区分手动关闭、产物域名白名单自动关闭与上游额度耗尽自动关闭） */
export function getGroupDisabledDisplay(
  t: TFunction,
  reason?: string | null,
  short = false,
): { label: string; color: 'warning' | 'volcano'; tooltip?: string } {
  if (reason?.startsWith('asset_domain')) {
    const host = reason.slice('asset_domain:'.length);
    return {
      label: t('channels.group_disabled_asset_domain_tag', '非白名单已关'),
      color: 'volcano',
      tooltip: host
        ? t('channels.group_disabled_asset_domain_tip', '产物域名 {{host}} 不在白名单，已自动关闭', { host })
        : undefined,
    };
  }
  if (reason?.startsWith('quota_exhausted')) {
    const dim = getQuotaExhaustedDimLabel(t, reason);
    return {
      label: short
        ? t('channels.group_disabled_quota_short', '额度关')
        : t('channels.group_disabled_quota_tag', '额度已满已关'),
      color: 'volcano',
      tooltip: t('channels.group_disabled_quota_tip', '上游预设{{dim}}已耗尽，已自动关闭（额度恢复后自动开启）', { dim }),
    };
  }
  return {
    label: short
      ? t('channels.sys_group_off_short', '本组关')
      : t('channels.group_disabled_tag', '本组已关'),
    color: 'warning',
  };
}

/** 统一解析模型渠道分组因绑定预设额度耗尽被暂时禁用的展示文案（支持单上游与 HA 全子渠耗尽；手动禁用返回 null） */
export function getChannelDisabledDisplay(
  t: TFunction,
  reason?: string | null,
  short = false,
): { label: string; color: 'volcano'; tooltip: string; isHaAll?: boolean } | null {
  if (!reason?.startsWith('quota_exhausted')) {
    return null;
  }
  if (reason === 'quota_exhausted:ha_all') {
    return {
      label: short
        ? t('channels.channel_disabled_ha_all_short', '全渠耗尽')
        : t('channels.channel_disabled_ha_all_tag', '全渠耗尽暂停'),
      color: 'volcano',
      tooltip: t(
        'channels.channel_disabled_ha_all_tip',
        '该高可用分组的所有可用上游均已因额度耗尽关闭，分组已暂时禁用（任一上游额度恢复、重置或新增可用上游后自动恢复）',
      ),
      isHaAll: true,
    };
  }
  const dim = getQuotaExhaustedDimLabel(t, reason);
  return {
    label: short
      ? t('channels.channel_disabled_quota_short', '额度暂停')
      : t('channels.channel_disabled_quota_tag', '额度暂停'),
    color: 'volcano',
    tooltip: t(
      'channels.channel_disabled_quota_tip',
      '绑定的上游预设{{dim}}已耗尽，已暂时禁用（额度重置、调高或新周期刷新后自动恢复）',
      { dim },
    ),
  };
}

/** 判断上游渠道配置或模型渠道分组是否由「TKEAPI模型源运营」插件自动托管（只读，不可在渠道管理编辑） */
export function isTkeapiManagedResource(
  record?: { managed_by_plugin?: string | null } | null,
): boolean {
  return record?.managed_by_plugin === 'tkeapi_model_source';
}

export function tkeapiModelSourcePluginPath(adminPath: string): string {
  return `/${adminPath}/plugins/tkeapi_model_source/config`;
}
