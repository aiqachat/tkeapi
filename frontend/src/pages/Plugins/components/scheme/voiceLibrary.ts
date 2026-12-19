/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import request from '../../../../utils/request';

export const VOICE_CATALOG_DOUBAO_TTS_2 = 'doubao_tts_2_0';
export const VOICE_CATALOG_DOUBAO_TTS_3 = 'doubao_tts_3_0';
export const VOICE_CATALOG_QWEN_AUDIO_TTS_3_1 = 'qwen_audio_tts_3_1';

export const VOICE_SCENES = ['通用', '角色', '客服', '配音', '教育', '有声', '多语种'] as const;

export type VoiceCatalogItem = {
  id: string;
  name: string;
  scene: string;
  gender?: string;
  langs?: string;
  dialects?: string[];
  capabilities?: string[];
  /** 官方头像 URL；缺字段则 UI 回退渐变球图标 */
  avatar?: string;
  /** 官方试听音频 URL；缺字段则不显示播放按钮、不走 TTS */
  trial_url?: string;
};

export type VoiceLibraryCustom = {
  id: string;
  name: string;
};

export type VoiceLibraryBinding = {
  enabled: boolean;
  catalog: string;
  default: string;
  allowlist?: string[];
  custom?: VoiceLibraryCustom[];
};

export type VoiceCatalogs = Record<string, VoiceCatalogItem[]>;

export type VoiceCatalogSpec = {
  id: string;
  defaultSpeaker: string;
  labelKey: string;
  fallbackLabel: string;
  customLabelKey: string;
  customFallbackLabel: string;
  customPlaceholder: string;
  validate: (id: string) => boolean;
};

function isStockTts2Speaker(id: string): boolean {
  const t = (id || '').trim();
  if (!t || t.startsWith('ICL_') || t.startsWith('S_')) return false;
  return t.includes('uranus_bigtts') || t.startsWith('saturn_');
}

function isValidTts3Speaker(id: string): boolean {
  const t = (id || '').trim();
  const isLegacyBigtts =
    t.endsWith('_bigtts') && !t.startsWith('multi_') && !t.includes('_v3_');
  if (!t || t.length > 128 || t.startsWith('saturn_') || isLegacyBigtts) {
    return false;
  }
  return /^[A-Za-z0-9_.-]+$/.test(t);
}

function isValidQwenSpeaker(id: string): boolean {
  const t = (id || '').trim();
  return t.length > 0 && t.length <= 128 && /^[A-Za-z0-9_.-]+$/.test(t);
}

/** 音色目录表驱动注册表：新增厂商音色目录只需追加 1 条，与后端 `manager::voice_library::CATALOGS` 一一对应 */
export const VOICE_CATALOG_SPECS: readonly VoiceCatalogSpec[] = [
  {
    id: VOICE_CATALOG_DOUBAO_TTS_2,
    defaultSpeaker: 'zh_female_vv_uranus_bigtts',
    labelKey: 'admin_scheme_voice_catalog_doubao',
    fallbackLabel: '豆包语音合成 2.0',
    customLabelKey: 'admin_scheme_voice_custom_speaker',
    customFallbackLabel: '自定义 speaker',
    customPlaceholder: 'zh_female_xxx_uranus_bigtts',
    validate: isStockTts2Speaker,
  },
  {
    id: VOICE_CATALOG_DOUBAO_TTS_3,
    defaultSpeaker: 'multi_female_tuanzi_v3_uranus_bigtts',
    labelKey: 'admin_scheme_voice_catalog_doubao_3',
    fallbackLabel: '豆包语音合成 3.0',
    customLabelKey: 'admin_scheme_voice_custom_speaker_qwen',
    customFallbackLabel: '自定义音色 ID',
    customPlaceholder: 'multi_female_tuanzi_v3_uranus_bigtts',
    validate: isValidTts3Speaker,
  },
  {
    id: VOICE_CATALOG_QWEN_AUDIO_TTS_3_1,
    defaultSpeaker: 'longanhuan_v3.1',
    labelKey: 'admin_scheme_voice_catalog_qwen',
    fallbackLabel: '千问语音合成 3.1',
    customLabelKey: 'admin_scheme_voice_custom_speaker_qwen',
    customFallbackLabel: '自定义音色 ID',
    customPlaceholder: 'longanhuan_v3.1',
    validate: isValidQwenSpeaker,
  },
];

export function getVoiceCatalogSpec(catalog: string | undefined): VoiceCatalogSpec {
  return VOICE_CATALOG_SPECS.find((s) => s.id === catalog) || VOICE_CATALOG_SPECS[0];
}

let cachedVoiceCatalogs: VoiceCatalogs | null = null;
let inflightVoiceCatalogs: Promise<VoiceCatalogs> | null = null;

export function getCachedVoiceCatalogs(): VoiceCatalogs | null {
  return cachedVoiceCatalogs;
}

/** 按需拉取后端静态零拷贝接口 `GET /api/v1/voice-catalogs`（全会话去重+内存缓存，失败允许重试） */
export async function fetchVoiceCatalogs(): Promise<VoiceCatalogs> {
  if (cachedVoiceCatalogs) return cachedVoiceCatalogs;
  if (!inflightVoiceCatalogs) {
    inflightVoiceCatalogs = (request.get('/voice-catalogs') as Promise<unknown>)
      .then((res) => {
        const data =
          res && typeof res === 'object' && !Array.isArray(res)
            ? (res as VoiceCatalogs)
            : {};
        cachedVoiceCatalogs = data;
        return data;
      })
      .catch((err) => {
        inflightVoiceCatalogs = null;
        throw err;
      });
  }
  return inflightVoiceCatalogs;
}

function readCustom(raw: unknown, spec: VoiceCatalogSpec): VoiceLibraryCustom[] {
  if (!Array.isArray(raw)) return [];
  const out: VoiceLibraryCustom[] = [];
  const seen = new Set<string>();
  for (const item of raw) {
    let id = '';
    let name = '';
    if (typeof item === 'string') {
      id = item.trim();
      name = id;
    } else if (item && typeof item === 'object') {
      const rec = item as Record<string, unknown>;
      id = String(rec.id || '').trim();
      name = String(rec.name || '').trim() || id;
    }
    if (!spec.validate(id) || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, name });
  }
  return out;
}

export function catalogVoices(catalogs: VoiceCatalogs | undefined, catalog: string): VoiceCatalogItem[] {
  const source = catalogs && Object.keys(catalogs).length > 0 ? catalogs : cachedVoiceCatalogs;
  const list = source?.[catalog];
  return Array.isArray(list) ? list : [];
}

export function resolveVoiceItems(
  binding: VoiceLibraryBinding | null | undefined,
  catalogs: VoiceCatalogs | undefined,
): VoiceCatalogItem[] {
  if (!binding) return [];
  const stock = catalogVoices(catalogs, binding.catalog || VOICE_CATALOG_DOUBAO_TTS_2);
  const byId = new Map(stock.map((v) => [v.id, v]));
  for (const c of binding.custom || []) {
    if (!byId.has(c.id)) {
      byId.set(c.id, { id: c.id, name: c.name || c.id, scene: '通用' });
    }
  }
  const allow = (binding.allowlist || []).filter((id) => byId.has(id));
  const ids = allow.length > 0 ? allow : [...byId.keys()];
  return ids.map((id) => byId.get(id)!).filter(Boolean);
}

export function parseVoiceLibraryBinding(raw: unknown): VoiceLibraryBinding | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;
  const spec = getVoiceCatalogSpec(String(rec.catalog || '').trim());
  const def = String(rec.default || '').trim();
  const allowlist = Array.isArray(rec.allowlist)
    ? rec.allowlist.map((x) => String(x || '').trim()).filter(Boolean)
    : undefined;
  const custom = readCustom(rec.custom, spec);
  return {
    enabled: rec.enabled !== false,
    catalog: spec.id,
    default: def,
    allowlist,
    custom,
  };
}

export function seedVoiceLibrary(
  raw: unknown,
  catalogs?: VoiceCatalogs,
): VoiceLibraryBinding {
  const parsed = parseVoiceLibraryBinding(raw);
  const spec = getVoiceCatalogSpec(parsed?.catalog);
  const catalog = spec.id;
  const fallbackDefault = spec.defaultSpeaker;
  const custom = parsed?.custom || [];
  const stock = catalogVoices(catalogs, catalog);

  // 音色目录尚未拉回时保留已有 allowlist 与 default，避免加载空窗误清空管理员配置
  if (stock.length === 0) {
    const rawAllow = parsed?.allowlist || [];
    return {
      enabled: parsed ? parsed.enabled : true,
      catalog,
      default: parsed?.default || fallbackDefault,
      ...(rawAllow.length > 0 ? { allowlist: rawAllow } : {}),
      custom,
    };
  }

  const items = resolveVoiceItems(
    {
      enabled: true,
      catalog,
      default: parsed?.default || fallbackDefault,
      allowlist: parsed?.allowlist,
      custom,
    },
    catalogs,
  );
  const allowedIds = new Set(items.map((v) => v.id));
  const allowlist = (parsed?.allowlist || []).filter((id) => allowedIds.has(id));
  let def = parsed?.default || '';
  if (!allowedIds.has(def)) {
    def = allowedIds.has(fallbackDefault)
      ? fallbackDefault
      : (items[0]?.id || fallbackDefault);
  }
  return {
    enabled: parsed ? parsed.enabled : true,
    catalog,
    default: def,
    ...(allowlist.length > 0 ? { allowlist } : {}),
    custom,
  };
}

export function voiceLibrarySame(a: VoiceLibraryBinding | null, b: VoiceLibraryBinding | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function findVoiceItem(
  items: VoiceCatalogItem[],
  id: string | undefined,
): VoiceCatalogItem | undefined {
  const want = (id || '').trim();
  if (!want) return undefined;
  return items.find((v) => v.id === want);
}
