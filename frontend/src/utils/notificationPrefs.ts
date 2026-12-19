/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export type BotPlatformType = 'feishu' | 'wecom' | 'dingtalk' | 'slack' | 'discord' | 'telegram';

export interface BotPlatformItem {
  platform: BotPlatformType;
  enabled: boolean;
}

export const ALL_BOT_PLATFORMS: BotPlatformType[] = [
  'feishu',
  'wecom',
  'dingtalk',
  'slack',
  'discord',
  'telegram',
];

export const DEFAULT_BOT_PUSH_TIME = '09:00';

/** 归一化定时推送时间（24 小时制 HH:mm，缺省或非法回退 09:00） */
export function normalizePushTime(raw?: string | null): string {
  const s = String(raw || '').trim();
  const match = s.match(/^(\d{1,2}):(\d{1,2})$/);
  if (!match) return DEFAULT_BOT_PUSH_TIME;
  const h = Number(match[1]);
  const m = Number(match[2]);
  if (!Number.isInteger(h) || !Number.isInteger(m) || h < 0 || h > 23 || m < 0 || m > 59) {
    return DEFAULT_BOT_PUSH_TIME;
  }
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

export interface BotChannelConfig {
  platform: BotPlatformType;
  enabled: boolean;
  webhook_url: string;
  secret: string;
  chat_id: string;
  balance_notify: boolean;
  digest_daily: boolean;
  digest_weekly: boolean;
  digest_monthly: boolean;
  /** 定时推送时间 HH:mm（默认每天早上 09:00） */
  push_time: string;
}

/** 创建指定平台的初始默认配置（默认全部订阅，每天 09:00 推送） */
export function createDefaultBotChannelConfig(platform: BotPlatformType): BotChannelConfig {
  return {
    platform,
    enabled: true,
    webhook_url: '',
    secret: '',
    chat_id: '',
    balance_notify: true,
    digest_daily: true,
    digest_weekly: true,
    digest_monthly: true,
    push_time: DEFAULT_BOT_PUSH_TIME,
  };
}

/** 归一化管理后台配置的机器人平台开关与排序列表 */
export function normalizeBotPlatforms(
  raw?: { platform: string; enabled: boolean }[] | null,
): BotPlatformItem[] {
  const out: BotPlatformItem[] = [];
  if (Array.isArray(raw)) {
    for (const item of raw) {
      const p = String(item?.platform || '').trim().toLowerCase() as BotPlatformType;
      if (ALL_BOT_PLATFORMS.includes(p) && !out.some((x) => x.platform === p)) {
        out.push({ platform: p, enabled: item.enabled !== false });
      }
    }
  }
  for (const p of ALL_BOT_PLATFORMS) {
    if (!out.some((x) => x.platform === p)) {
      out.push({ platform: p, enabled: true });
    }
  }
  return out;
}

export interface NotificationPreferences {
  web_notification: boolean;
  email_notification: boolean;
  push_notification: boolean;
  sms_notification: boolean;
  /** 机器人通知总开关 */
  bot_enabled: boolean;
  /** 多平台机器人独立绑定与订阅配置列表 */
  bots: BotChannelConfig[];
  low_balance_threshold: number;
  /** 勿扰模式：开启后屏蔽全部消息提示 */
  do_not_disturb: boolean;
}

/** 站点侧通知能力开关（管理后台配置） */
interface SiteNotificationFlags {
  web_notification_enabled?: boolean;
  push_notification_enabled?: boolean;
  do_not_disturb_enabled?: boolean;
}

const DEFAULTS: NotificationPreferences = {
  web_notification: true,
  email_notification: false,
  push_notification: false,
  sms_notification: false,
  bot_enabled: false,
  bots: [],
  low_balance_threshold: 100.0,
  do_not_disturb: false,
};

/** 根据粘贴的 Webhook URL 自动识别机器人平台 */
export function detectBotPlatform(rawUrl: string, fallback: BotPlatformType = 'feishu'): BotPlatformType {
  const s = (rawUrl || '').trim().toLowerCase();
  if (s.includes('open.feishu.cn') || s.includes('open.larksuite.com')) return 'feishu';
  if (s.includes('qyapi.weixin.qq.com')) return 'wecom';
  if (s.includes('oapi.dingtalk.com')) return 'dingtalk';
  if (s.includes('hooks.slack.com')) return 'slack';
  if (s.includes('discord.com/api/webhooks') || s.includes('discordapp.com/api/webhooks')) return 'discord';
  if (s.includes('api.telegram.org')) return 'telegram';
  return fallback;
}

function normalizePlatformKey(raw: unknown, fallback: BotPlatformType = 'feishu'): BotPlatformType {
  const s = String(raw || '').trim().toLowerCase();
  if (ALL_BOT_PLATFORMS.includes(s as BotPlatformType)) return s as BotPlatformType;
  if (s === 'lark') return 'feishu';
  if (s === 'wechat' || s === 'wxwork') return 'wecom';
  if (s === 'dingding') return 'dingtalk';
  if (s === 'tg') return 'telegram';
  return fallback;
}

/** 解析用户 notification_preferences JSON（无损兼容旧版单机器人字段与新版多平台数组） */
export function parseNotificationPreferences(
  raw?: string | null,
  defaultThreshold = 100.0,
): NotificationPreferences {
  if (!raw) {
    return { ...DEFAULTS, bots: [], low_balance_threshold: defaultThreshold };
  }
  try {
    const prefs = typeof raw === 'string' ? JSON.parse(raw) : raw;
    const muteAll = prefs.mute_preference === 'all';
    const bots: BotChannelConfig[] = [];

    if (Array.isArray(prefs.bots)) {
      for (const item of prefs.bots) {
        const url = String(item?.webhook_url || '').trim();
        if (!url) continue;
        const explicitPlat = normalizePlatformKey(item?.platform, 'feishu');
        const platform = detectBotPlatform(url, explicitPlat);
        const cfg: BotChannelConfig = {
          platform,
          enabled: item?.enabled !== false,
          webhook_url: url,
          secret: String(item?.secret || '').trim(),
          chat_id: String(item?.chat_id || '').trim(),
          balance_notify: typeof item?.balance_notify === 'boolean' ? item.balance_notify : true,
          digest_daily: typeof item?.digest_daily === 'boolean' ? item.digest_daily : true,
          digest_weekly: typeof item?.digest_weekly === 'boolean' ? item.digest_weekly : true,
          digest_monthly: typeof item?.digest_monthly === 'boolean' ? item.digest_monthly : true,
          push_time: normalizePushTime(item?.push_time),
        };
        const existingIdx = bots.findIndex((b) => b.platform === platform);
        if (existingIdx >= 0) {
          bots[existingIdx] = cfg;
        } else {
          bots.push(cfg);
        }
      }
    } else {
      const legacyUrl = String(prefs.bot_webhook_url || '').trim();
      if (legacyUrl) {
        const legacyPlat = normalizePlatformKey(prefs.bot_platform, 'feishu');
        const platform = detectBotPlatform(legacyUrl, legacyPlat);
        const hasExplicitDigest =
          typeof prefs.digest_daily === 'boolean' ||
          typeof prefs.digest_weekly === 'boolean' ||
          typeof prefs.digest_monthly === 'boolean';
        bots.push({
          platform,
          enabled: true,
          webhook_url: legacyUrl,
          secret: String(prefs.bot_secret || '').trim(),
          chat_id: String(prefs.bot_chat_id || '').trim(),
          balance_notify:
            typeof prefs.bot_balance_notify === 'boolean'
              ? prefs.bot_balance_notify
              : Boolean(prefs.bot_notification),
          digest_daily: hasExplicitDigest ? Boolean(prefs.digest_daily) : true,
          digest_weekly: hasExplicitDigest ? Boolean(prefs.digest_weekly) : true,
          digest_monthly: hasExplicitDigest ? Boolean(prefs.digest_monthly) : true,
          push_time: normalizePushTime(prefs.push_time),
        });
      }
    }

    const legacyDigestActive =
      typeof prefs.digest_enabled === 'boolean'
        ? prefs.digest_enabled
        : Boolean(prefs.digest_daily || prefs.digest_weekly || prefs.digest_monthly);
    const botEnabled =
      bots.length === 0
        ? false
        : typeof prefs.bot_enabled === 'boolean'
          ? prefs.bot_enabled
          : Array.isArray(prefs.bots)
            ? bots.some((b) => b.enabled)
            : Boolean(prefs.bot_notification || legacyDigestActive);

    return {
      web_notification: prefs.web_notification ?? true,
      email_notification: prefs.email_notification ?? false,
      push_notification: prefs.push_notification ?? false,
      sms_notification: prefs.sms_notification ?? false,
      bot_enabled: botEnabled,
      bots,
      low_balance_threshold: prefs.low_balance_threshold ?? defaultThreshold,
      do_not_disturb: prefs.do_not_disturb ?? muteAll,
    };
  } catch {
    return { ...DEFAULTS, bots: [], low_balance_threshold: defaultThreshold };
  }
}

function isDndActive(prefs: NotificationPreferences, site?: SiteNotificationFlags | null): boolean {
  // 管理端关闭勿扰能力时，不生效用户勿扰
  if (site?.do_not_disturb_enabled === false) return false;
  return prefs.do_not_disturb;
}

/** 是否在控制台展示站内通知（铃铛 / Banner） */
export function shouldShowWebNotifications(
  prefs: NotificationPreferences,
  site?: SiteNotificationFlags | null,
): boolean {
  if (site?.web_notification_enabled === false) return false;
  return !isDndActive(prefs, site) && prefs.web_notification;
}

/** 是否允许浏览器 Push 提示 */
function shouldShowBrowserPush(
  prefs: NotificationPreferences,
  site?: SiteNotificationFlags | null,
): boolean {
  if (site?.push_notification_enabled === false) return false;
  return !isDndActive(prefs, site) && prefs.push_notification;
}

/** 有新公告时尝试弹出系统通知（需已授权） */
export function maybeShowBrowserPush(
  title: string,
  body: string,
  prefs: NotificationPreferences,
  site?: SiteNotificationFlags | null,
) {
  if (!shouldShowBrowserPush(prefs, site)) return;
  if (typeof window === 'undefined' || !('Notification' in window)) return;
  if (Notification.permission !== 'granted') return;
  try {
    new Notification(title, { body, silent: false });
  } catch {
    // ignore
  }
}
