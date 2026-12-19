/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from '../../../../i18n';

export type UserNavModuleId =
  | 'home'
  | 'tools_group'
  | 'image'
  | 'video'
  | 'video_enhance'
  | 'audio'
  | 'chat'
  | 'studios_group'
  | 'workflow'
  | 'image_edit'
  | 'toolkit_group'
  | 'mcp'
  | 'library_group'
  | 'works'
  | 'assets'
  | 'favorites';

type UserNavSection =
  | 'top'
  | 'tools_header'
  | 'tools'
  | 'studios_header'
  | 'studios'
  | 'toolkit_header'
  | 'toolkit'
  | 'library_header'
  | 'library';

const NAV_SECTIONS: UserNavSection[] = [
  'top',
  'tools_header',
  'tools',
  'studios_header',
  'studios',
  'toolkit_header',
  'toolkit',
  'library_header',
  'library',
];

export type UserNavModule = {
  id: UserNavModuleId;
  enabled: boolean;
  title: string;
};

/** 首页提示词输入框顶部功能芯片 key（与后端 user_nav::HOME_TOOLKIT_CHIP_DEFS 一致） */
export type HomeToolkitChipId =
  | 'image'
  | 'video'
  | 'lipsync'
  | 'extend'
  | 'upscale'
  | 'tts'
  | 'audio-gen'
  | 'edit-image'
  | 'edit-video';

type HomeToolkitChipItem = {
  id: HomeToolkitChipId;
  enabled: boolean;
  in_more: boolean;
};

export type HomeToolkitChipsConfig = HomeToolkitChipItem[];

const HOME_TOOLKIT_CHIP_DEFS: readonly {
  id: HomeToolkitChipId;
  defaultEnabled: boolean;
  defaultInMore: boolean;
}[] = [
  { id: 'image', defaultEnabled: true, defaultInMore: false },
  { id: 'video', defaultEnabled: true, defaultInMore: false },
  { id: 'lipsync', defaultEnabled: true, defaultInMore: false },
  { id: 'extend', defaultEnabled: true, defaultInMore: false },
  { id: 'upscale', defaultEnabled: true, defaultInMore: false },
  { id: 'tts', defaultEnabled: true, defaultInMore: false },
  { id: 'audio-gen', defaultEnabled: true, defaultInMore: true },
  { id: 'edit-image', defaultEnabled: true, defaultInMore: true },
  { id: 'edit-video', defaultEnabled: true, defaultInMore: true },
];

const HOME_CHIP_DEF_MAP = Object.fromEntries(
  HOME_TOOLKIT_CHIP_DEFS.map((d) => [d.id, d]),
) as Record<HomeToolkitChipId, (typeof HOME_TOOLKIT_CHIP_DEFS)[number]>;

function isHomeChipId(id: unknown): id is HomeToolkitChipId {
  return typeof id === 'string' && id in HOME_CHIP_DEF_MAP;
}

export function defaultHomeToolkitChips(): HomeToolkitChipsConfig {
  return HOME_TOOLKIT_CHIP_DEFS.map((d) => ({
    id: d.id,
    enabled: d.defaultEnabled,
    in_more: d.defaultInMore,
  }));
}

export function normalizeHomeToolkitChips(raw: unknown): HomeToolkitChipsConfig {
  if (Array.isArray(raw)) {
    const seen = new Set<HomeToolkitChipId>();
    const out: HomeToolkitChipsConfig = [];
    for (const row of raw) {
      if (!row || typeof row !== 'object') continue;
      const rec = row as { id?: unknown; enabled?: unknown; in_more?: unknown };
      if (!isHomeChipId(rec.id) || seen.has(rec.id)) continue;
      seen.add(rec.id);
      const def = HOME_CHIP_DEF_MAP[rec.id];
      out.push({
        id: rec.id,
        enabled: typeof rec.enabled === 'boolean' ? rec.enabled : def.defaultEnabled,
        in_more: typeof rec.in_more === 'boolean' ? rec.in_more : def.defaultInMore,
      });
    }
    for (const def of HOME_TOOLKIT_CHIP_DEFS) {
      if (!seen.has(def.id)) {
        out.push({
          id: def.id,
          enabled: def.defaultEnabled,
          in_more: def.defaultInMore,
        });
      }
    }
    return out;
  }

  const out = defaultHomeToolkitChips();
  if (raw && typeof raw === 'object') {
    const rec = raw as Record<string, unknown>;
    for (const item of out) {
      if (typeof rec[item.id] === 'boolean') {
        item.enabled = rec[item.id] as boolean;
      }
    }
  }
  return out;
}

export function patchHomeToolkitChip(
  items: HomeToolkitChipsConfig,
  id: HomeToolkitChipId,
  patch: Partial<Pick<HomeToolkitChipItem, 'enabled' | 'in_more'>>,
): HomeToolkitChipsConfig {
  return items.map((item) => (item.id === id ? { ...item, ...patch } : item));
}

export function toggleHomeToolkitChipPlacement(
  items: HomeToolkitChipsConfig,
  id: HomeToolkitChipId,
  inMore: boolean,
): HomeToolkitChipsConfig {
  const target = items.find((item) => item.id === id);
  if (!target || target.in_more === inMore) return items;
  const rest = items.filter((item) => item.id !== id);
  const updated: HomeToolkitChipItem = { ...target, in_more: inMore };
  const primary = rest.filter((item) => !item.in_more);
  const more = rest.filter((item) => item.in_more);
  return inMore ? [...primary, ...more, updated] : [...primary, updated, ...more];
}

export function reorderHomeToolkitChipGroup(
  items: HomeToolkitChipsConfig,
  inMore: boolean,
  activeId: HomeToolkitChipId,
  overId: HomeToolkitChipId,
): HomeToolkitChipsConfig {
  if (activeId === overId) return items;
  const primary = items.filter((item) => !item.in_more);
  const more = items.filter((item) => item.in_more);
  const list = (inMore ? more : primary).slice();
  const oldIndex = list.findIndex((item) => item.id === activeId);
  const newIndex = list.findIndex((item) => item.id === overId);
  if (oldIndex === -1 || newIndex === -1) return items;
  const [moved] = list.splice(oldIndex, 1);
  list.splice(newIndex, 0, moved);
  return inMore ? [...primary, ...list] : [...list, ...more];
}

export const USER_NAV_TITLE_MAX = 32;
const USER_NAV_FALLBACK_PATH = '/playground-2026/assets/all';

const NAV_DEFS: {
  id: UserNavModuleId;
  defaultTitle: string;
  defaultEnabled: boolean;
  path: string;
  tab: string;
  i18nKey: string;
  section: UserNavSection;
}[] = [
  { id: 'home', defaultTitle: '首页', defaultEnabled: false, path: '/playground-2026/home', tab: 'home', i18nKey: 'playground_2026:home', section: 'top' },
  { id: 'tools_group', defaultTitle: 'AI创作中心', defaultEnabled: true, path: '', tab: '', i18nKey: 'playground_2026:tools', section: 'tools_header' },
  { id: 'image', defaultTitle: '图片', defaultEnabled: true, path: '/playground-2026/images', tab: 'images', i18nKey: 'playground_2026:images', section: 'tools' },
  { id: 'video', defaultTitle: '视频', defaultEnabled: true, path: '/playground-2026/videos', tab: 'videos', i18nKey: 'playground_2026:videos', section: 'tools' },
  { id: 'video_enhance', defaultTitle: 'AI Super超画质', defaultEnabled: true, path: '/playground-2026/video-enhance', tab: 'video-enhance', i18nKey: 'playground_2026:ai_super_reality', section: 'tools' },
  { id: 'audio', defaultTitle: '音频', defaultEnabled: false, path: '/playground-2026/audios', tab: 'audios', i18nKey: 'playground_2026:audios', section: 'tools' },
  { id: 'chat', defaultTitle: '聊天', defaultEnabled: true, path: '/playground-2026/chats', tab: 'chats', i18nKey: 'playground_2026:chats', section: 'tools' },
  { id: 'studios_group', defaultTitle: '工作室', defaultEnabled: true, path: '', tab: '', i18nKey: 'playground_2026:studios', section: 'studios_header' },
  { id: 'workflow', defaultTitle: '工作流', defaultEnabled: false, path: '/playground-2026/workflows', tab: 'workflows', i18nKey: 'playground_2026:workflows', section: 'studios' },
  { id: 'image_edit', defaultTitle: '图片编辑', defaultEnabled: false, path: '/playground-2026/images?view=edit', tab: 'image-edit', i18nKey: 'playground_2026:image_edit', section: 'studios' },
  { id: 'toolkit_group', defaultTitle: '工具', defaultEnabled: true, path: '', tab: '', i18nKey: 'playground_2026:toolkit_group', section: 'toolkit_header' },
  { id: 'mcp', defaultTitle: 'MCP', defaultEnabled: false, path: '/playground-2026/mcp', tab: 'mcp', i18nKey: 'playground_2026:mcp', section: 'toolkit' },
  { id: 'library_group', defaultTitle: '资产库', defaultEnabled: true, path: '', tab: '', i18nKey: 'playground_2026:library', section: 'library_header' },
  { id: 'works', defaultTitle: '作品', defaultEnabled: true, path: '/playground-2026/assets/works', tab: 'assets-works', i18nKey: 'playground_2026:works', section: 'library' },
  { id: 'assets', defaultTitle: '资产素材库', defaultEnabled: true, path: '/playground-2026/assets/all', tab: 'assets-all', i18nKey: 'playground_2026:all_assets', section: 'library' },
  { id: 'favorites', defaultTitle: '收藏夹', defaultEnabled: true, path: '/playground-2026/assets/favorites', tab: 'assets-favorites', i18nKey: 'playground_2026:favorites', section: 'library' },
];

const NAV_DEF_MAP = Object.fromEntries(NAV_DEFS.map((d) => [d.id, d])) as Record<
  UserNavModuleId,
  (typeof NAV_DEFS)[number]
>;

export function defaultUserNavModules(): UserNavModule[] {
  return NAV_DEFS.map((d) => ({
    id: d.id,
    enabled: d.defaultEnabled,
    title: '',
  }));
}

export function userNavModuleDef(id: UserNavModuleId) {
  return NAV_DEF_MAP[id];
}

function sanitizeTitle(raw: unknown): string {
  if (typeof raw !== 'string') return '';
  return Array.from(raw).slice(0, USER_NAV_TITLE_MAX).join('').trim();
}

function isNavId(id: unknown): id is UserNavModuleId {
  return typeof id === 'string' && id in NAV_DEF_MAP;
}

function parseItem(raw: unknown): UserNavModule | null {
  if (!raw || typeof raw !== 'object') return null;
  const rec = raw as { id?: unknown; enabled?: unknown; title?: unknown };
  if (!isNavId(rec.id)) return null;
  const def = NAV_DEF_MAP[rec.id];
  return {
    id: rec.id,
    enabled: typeof rec.enabled === 'boolean' ? rec.enabled : def.defaultEnabled,
    title: sanitizeTitle(rec.title),
  };
}

export function normalizeUserNavModules(
  raw: unknown,
  legacy?: {
    audioEnabled?: boolean | null;
    workflowEnabled?: boolean | null;
    workflowMenuTitle?: string | null;
    imageEditEnabled?: boolean | null;
  },
): UserNavModule[] {
  const seen = new Set<UserNavModuleId>();
  const parsed: UserNavModule[] = [];
  if (Array.isArray(raw)) {
    for (const row of raw) {
      const item = parseItem(row);
      if (!item || seen.has(item.id)) continue;
      seen.add(item.id);
      parsed.push(item);
    }
  }
  const rawHadImageEdit = seen.has('image_edit');
  for (const def of NAV_DEFS) {
    if (!seen.has(def.id)) {
      parsed.push({
        id: def.id,
        enabled: def.defaultEnabled,
        title: '',
      });
    }
  }
  const items: UserNavModule[] = [];
  for (const section of NAV_SECTIONS) {
    for (const item of parsed) {
      if (NAV_DEF_MAP[item.id]?.section === section) {
        items.push(item);
      }
    }
  }
  if (!Array.isArray(raw) || raw.length === 0) {
    const audio = items.find((m) => m.id === 'audio');
    const workflow = items.find((m) => m.id === 'workflow');
    if (audio && typeof legacy?.audioEnabled === 'boolean') audio.enabled = legacy.audioEnabled;
    if (workflow) {
      if (typeof legacy?.workflowEnabled === 'boolean') workflow.enabled = legacy.workflowEnabled;
      if (typeof legacy?.workflowMenuTitle === 'string') {
        workflow.title = sanitizeTitle(legacy.workflowMenuTitle);
      }
    }
  }
  if (!rawHadImageEdit || legacy?.imageEditEnabled === false) {
    const imageEdit = items.find((m) => m.id === 'image_edit');
    if (imageEdit && typeof legacy?.imageEditEnabled === 'boolean') {
      imageEdit.enabled = legacy.imageEditEnabled;
    }
  }
  return items;
}

/** 后台填写的名称只替换简体中文；繁體、英语等系统语言包保持原文 */
function isSimplifiedChineseUi(): boolean {
  const raw = (i18n.resolvedLanguage || i18n.language || 'zh').trim().toLowerCase().replace('_', '-');
  if (raw === 'zh-tw' || raw.startsWith('zh-hant') || raw === 'zh-hk' || raw === 'zh-mo') return false;
  return raw === 'zh' || raw.startsWith('zh-');
}

export function resolveNavTitle(
  mod: UserNavModule,
  t: (key: string, fallback: string) => string,
): string {
  const def = NAV_DEF_MAP[mod.id];
  const trimmed = (mod.title || '').trim();
  if (trimmed && isSimplifiedChineseUi()) return trimmed;
  return t(def.i18nKey, def.defaultTitle);
}

export function isUserNavEffectiveEnabled(
  items: UserNavModule[],
  id: UserNavModuleId,
): boolean {
  const def = NAV_DEF_MAP[id];
  if (!def) return false;
  const item = items.find((m) => m.id === id);
  const selfEnabled = item ? item.enabled : def.defaultEnabled;
  if (!selfEnabled) return false;
  if (def.section === 'tools') {
    const group = items.find((m) => m.id === 'tools_group');
    return group ? group.enabled : true;
  }
  if (def.section === 'studios') {
    const group = items.find((m) => m.id === 'studios_group');
    return group ? group.enabled : true;
  }
  if (def.section === 'toolkit') {
    const group = items.find((m) => m.id === 'toolkit_group');
    return group ? group.enabled : true;
  }
  if (def.section === 'library') {
    const group = items.find((m) => m.id === 'library_group');
    return group ? group.enabled : true;
  }
  return true;
}

export function enabledToolNavModules(items: UserNavModule[]): UserNavModule[] {
  if (!isUserNavEffectiveEnabled(items, 'tools_group')) return [];
  return items.filter((m) => NAV_DEF_MAP[m.id]?.section === 'tools' && m.enabled);
}

export function enabledStudioNavModules(items: UserNavModule[]): UserNavModule[] {
  if (!isUserNavEffectiveEnabled(items, 'studios_group')) return [];
  return items.filter((m) => NAV_DEF_MAP[m.id]?.section === 'studios' && m.enabled);
}

export function enabledToolkitNavModules(items: UserNavModule[]): UserNavModule[] {
  if (!isUserNavEffectiveEnabled(items, 'toolkit_group')) return [];
  return items.filter((m) => NAV_DEF_MAP[m.id]?.section === 'toolkit' && m.enabled);
}

export function enabledLibraryNavModules(items: UserNavModule[]): UserNavModule[] {
  if (!isUserNavEffectiveEnabled(items, 'library_group')) return [];
  return items.filter((m) => NAV_DEF_MAP[m.id]?.section === 'library' && m.enabled);
}

export function firstEnabledNavPath(items: UserNavModule[]): string {
  const first = items.find(
    (m) => NAV_DEF_MAP[m.id]?.path && isUserNavEffectiveEnabled(items, m.id),
  );
  return first ? NAV_DEF_MAP[first.id].path : USER_NAV_FALLBACK_PATH;
}

export function navIdFromPath(path: string, search?: string): UserNavModuleId | null {
  if (path === '/playground-2026' || path === '/playground-2026/' || path.startsWith('/playground-2026/home')) {
    return 'home';
  }
  if (path.startsWith('/playground-2026/images')) {
    const rawSearch = search ?? (typeof window !== 'undefined' ? window.location.search : '');
    const qs = rawSearch.startsWith('?') ? rawSearch.slice(1) : rawSearch;
    if (new URLSearchParams(qs).get('view') === 'edit') return 'image_edit';
    return 'image';
  }
  if (path.startsWith('/playground-2026/video-enhance')) return 'video_enhance';
  if (path.startsWith('/playground-2026/videos')) return 'video';
  if (path.startsWith('/playground-2026/audios') || path.startsWith('/playground-2026/audio')) {
    return 'audio';
  }
  if (path.startsWith('/playground-2026/chats')) return 'chat';
  if (path.startsWith('/playground-2026/workflows')) return 'workflow';
  if (path.startsWith('/playground-2026/mcp')) return 'mcp';
  if (path.startsWith('/playground-2026/assets/works')) return 'works';
  if (path.startsWith('/playground-2026/assets/favorites')) return 'favorites';
  if (path.startsWith('/playground-2026/assets/all') || path.startsWith('/playground-2026/assets/albums')) {
    return 'assets';
  }
  return null;
}

export function userNavFromStorageStats(storageStats: any): UserNavModule[] {
  if (!storageStats) {
    return defaultUserNavModules();
  }
  const items = normalizeUserNavModules(storageStats.user_nav_modules, {
    audioEnabled: storageStats.audio_enabled,
    workflowEnabled: storageStats.workflow_enabled,
    workflowMenuTitle: storageStats.workflow_menu_title,
    imageEditEnabled: storageStats.image_edit_enabled,
  });
  if (storageStats.mcp_service_enabled === false) {
    const mcp = items.find((m) => m.id === 'mcp');
    if (mcp) mcp.enabled = false;
  }
  return items;
}

export function patchUserNavModule(
  items: UserNavModule[],
  id: UserNavModuleId,
  patch: Partial<Pick<UserNavModule, 'enabled' | 'title'>>,
): UserNavModule[] {
  return items.map((m) => (m.id === id ? { ...m, ...patch } : m));
}

export function canMoveUserNavModule(
  items: UserNavModule[],
  index: number,
  direction: 'up' | 'down',
): boolean {
  const target = direction === 'up' ? index - 1 : index + 1;
  const curr = items[index];
  const next = items[target];
  if (!curr || !next) return false;
  const currSec = NAV_DEF_MAP[curr.id]?.section;
  const nextSec = NAV_DEF_MAP[next.id]?.section;
  if (currSec !== 'tools' && currSec !== 'studios' && currSec !== 'toolkit' && currSec !== 'library') return false;
  return currSec === nextSec;
}

export function moveUserNavModule(
  items: UserNavModule[],
  index: number,
  direction: 'up' | 'down',
): UserNavModule[] {
  if (!canMoveUserNavModule(items, index, direction)) return items;
  const target = direction === 'up' ? index - 1 : index + 1;
  const next = items.slice();
  const tmp = next[index];
  next[index] = next[target];
  next[target] = tmp;
  return next;
}
