/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';

import zh from './locales/zh.json';
import { getUserLanguagePreference, resolveContentLang } from './utils/language';

type LocaleDict = Record<string, unknown>;
type LocaleLoader = () => Promise<LocaleDict>;

// 工具函数：将大驼峰目录名转为 snake_case (例如 AssetManager -> asset_manager)
const toSnakeCase = (str: string) => str.replace(/[A-Z]/g, (ch) => `_${ch.toLowerCase()}`).replace(/^_/, '');

// ── 首屏仅同步内置默认简体中文（主站 + 插件），其余 13 种语言按需异步加载 ──
const zhPluginFiles = import.meta.glob<LocaleDict>('./pages/Plugins/*/locales/zh.json', {
  eager: true,
  import: 'default',
});
const lazyMainFiles = import.meta.glob<LocaleDict>(['./locales/*.json', '!./locales/zh.json'], {
  import: 'default',
});
const lazyPluginFiles = import.meta.glob<LocaleDict>(
  ['./pages/Plugins/*/locales/*.json', '!./pages/Plugins/*/locales/zh.json'],
  { import: 'default' },
);

/** 插件已声明的多语言索引表（仅记录存在标记供插件中心展示语言徽章，不提前加载外语大体积 JSON） */
export const pluginLocales: Record<string, Record<string, true>> = {};

/** 主站已内置翻译包的语言代码表（首屏仅同步加载 zh，其余语言按需异步注入，供设置页与导航栏识别可用语种） */
export const implementedLanguages: string[] = ['zh'];

const zhResources: Record<string, LocaleDict> = { translation: zh as LocaleDict };
const localeLoaders: Record<string, Array<[ns: string, load: LocaleLoader]>> = {};

for (const [filePath, dict] of Object.entries(zhPluginFiles)) {
  const parts = filePath.split('/');
  if (parts.length >= 6) {
    const ns = toSnakeCase(parts[3]);
    (pluginLocales[ns] ??= {}).zh = true;
    zhResources[ns] = dict;
  }
}

for (const [filePath, load] of Object.entries(lazyMainFiles)) {
  const lang = filePath.split('/').pop()?.replace(/\.json$/, '');
  if (lang) {
    if (!implementedLanguages.includes(lang)) implementedLanguages.push(lang);
    (localeLoaders[lang] ??= []).push(['translation', load]);
  }
}

for (const [filePath, load] of Object.entries(lazyPluginFiles)) {
  const parts = filePath.split('/');
  if (parts.length >= 6) {
    const ns = toSnakeCase(parts[3]);
    const lang = parts[5].replace(/\.json$/, '');
    (pluginLocales[ns] ??= {})[lang] = true;
    (localeLoaders[lang] ??= []).push([ns, load]);
  }
}

const languageLoads = new Map<string, Promise<void>>([['zh', Promise.resolve()]]);
const normalizeLocaleKey = (lng?: string): string =>
  resolveContentLang(lng ? lng.replace(/_/g, '-') : 'zh');

const loadSingleLanguage = (lang: string): Promise<void> => {
  const cached = languageLoads.get(lang);
  if (cached) return cached;
  const pending = Promise.all(
    (localeLoaders[lang] || []).map(([ns, load]) =>
      load().then((dict) => {
        i18n.addResourceBundle(lang, ns, dict, true, true);
      }),
    ),
  )
    .then(() => undefined)
    .catch((err) => {
      languageLoads.delete(lang);
      throw err;
    });
  languageLoads.set(lang, pending);
  return pending;
};

const ensureLanguageLoaded = async (lng?: string): Promise<void> => {
  const target = normalizeLocaleKey(lng);
  if (target === 'zh') return;
  // 非 zh / zh-TW / en 的语种 fallback 链包含 en，需并行预热 en 语言包保证缺词平滑回退
  const required = target === 'zh-TW' || target === 'en' ? [target] : [target, 'en'];
  await Promise.all(required.map(loadSingleLanguage));
};

const initialLng = getUserLanguagePreference() || 'zh';

// 仅使用「用户手动选择」的语言；未选择时先用 zh，等站点设置加载后再应用 default_language。
// 不再使用 LanguageDetector：它会把浏览器语言写入 localStorage，导致站点默认语言失效。
i18n.use(initReactI18next).init({
  resources: { zh: zhResources },
  ns: ['translation', ...Object.keys(pluginLocales)],
  defaultNS: 'translation',
  fallbackLng: (code) =>
    code && code !== 'zh' && code !== 'zh-TW' && code !== 'en' ? ['en', 'zh'] : ['zh'],
  lng: initialLng,
  react: {
    bindI18n: 'languageChanged loaded',
    bindI18nStore: 'added',
  },
  interpolation: {
    escapeValue: false, // react already safes from xss
  },
});

const rawChangeLanguage = i18n.changeLanguage.bind(i18n);
i18n.changeLanguage = (async (
  lng?: string,
  callback?: Parameters<typeof rawChangeLanguage>[1],
) => {
  if (lng) {
    await ensureLanguageLoaded(lng).catch((err) =>
      console.error('[i18n] Failed to lazy-load locale bundle:', lng, err),
    );
  }
  return rawChangeLanguage(lng, callback);
}) as typeof i18n.changeLanguage;

if (normalizeLocaleKey(initialLng) !== 'zh') {
  void ensureLanguageLoaded(initialLng)
    .then(() => {
      i18n.emit('loaded');
    })
    .catch((err) => console.error('[i18n] Failed to preload initial locale:', initialLng, err));
}

export default i18n;
