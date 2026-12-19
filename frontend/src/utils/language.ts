/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/** 语言代码 → 显示名称；新增语言时与设置页 ALL_LANGUAGES、i18n resources 同步 */
export const LANG_NAME_MAP: Record<string, string> = {
  zh: '简体中文',
  'zh-TW': '繁體中文',
  en: 'English',
  ja: '日本語',
  ko: '한국어',
  vi: 'Tiếng Việt',
  th: 'ไทย',
  ms: 'Bahasa Melayu',
  fr: 'Français',
  de: 'Deutsch',
  es: 'Español',
  pt: 'Português',
  ru: 'Русский',
  ar: 'العربية',
};

/** 内容/文档语言：保留 zh-TW，其余区域码收成主语言（zh-CN → zh） */
export function resolveContentLang(lang?: string): string {
  const raw = (lang || 'zh').trim();
  const lower = raw.toLowerCase().replace('_', '-');
  if (lower === 'zh-tw' || lower.startsWith('zh-hant') || lower === 'zh-hk' || lower === 'zh-mo') {
    return 'zh-TW';
  }
  return raw.split('-')[0] || 'zh';
}

/** Intl/Date 用的 BCP 47 locale */
export function toDisplayLocale(lang?: string): string {
  const raw = (lang || 'zh').toLowerCase().replace('_', '-');
  if (raw === 'zh-tw' || raw.startsWith('zh-hant') || raw === 'zh-hk' || raw === 'zh-mo') return 'zh-TW';
  if (raw.startsWith('zh')) return 'zh-CN';
  if (raw.startsWith('en')) return 'en-US';
  if (raw.startsWith('ja')) return 'ja-JP';
  if (raw.startsWith('ko')) return 'ko-KR';
  if (raw.startsWith('vi')) return 'vi-VN';
  if (raw.startsWith('th')) return 'th-TH';
  if (raw.startsWith('ms')) return 'ms-MY';
  if (raw.startsWith('fr')) return 'fr-FR';
  if (raw.startsWith('de')) return 'de-DE';
  if (raw.startsWith('es')) return 'es-ES';
  if (raw.startsWith('pt')) return 'pt-BR';
  if (raw.startsWith('ru')) return 'ru-RU';
  if (raw.startsWith('ar')) return 'ar-SA';
  return lang || 'zh-CN';
}

/** 仅在用户手动切换语言时写入；未设置则跟随站点 default_language */
const USER_LANGUAGE_KEY = 'tokensbyte_user_language';

/** 读取用户语言偏好：已登录账号的数据库设置优先，其次读取浏览器本地缓存；无记录返回 null */
export function getUserLanguagePreference(): string | null {
  try {
    const rawUser = sessionStorage.getItem('user') || localStorage.getItem('user');
    if (rawUser) {
      const parsed = JSON.parse(rawUser) as { language?: string | null } | null;
      const dbLang = parsed?.language?.trim();
      if (dbLang) return dbLang;
    }
  } catch {
    // ignore malformed storage JSON
  }
  const preferred = localStorage.getItem(USER_LANGUAGE_KEY);
  return preferred && preferred.trim() ? preferred : null;
}

/** 持久化用户手动语言偏好，并清理旧 detector 缓存键 */
export function persistUserLanguagePreference(lng: string): void {
  localStorage.setItem(USER_LANGUAGE_KEY, lng);
  // 旧版 LanguageDetector 会把浏览器语言写入此键，干扰「站点默认语言」逻辑
  localStorage.removeItem('i18nextLng');
}
