/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import i18n from '../../i18n';

export interface TeamMember {
  user_id: string;
  uid?: string;
  name: string;
  role: string;
  daily_quota_limit?: number;
  weekly_quota_limit?: number;
  monthly_quota_limit?: number;
  daily_quota_used?: number;
  weekly_quota_used?: number;
  monthly_quota_used?: number;
  model_limit_mode?: number;
  allowed_models?: string[];
}

export interface TeamAvailableModel {
  model_id: string;
  mid?: string;
  name: string;
  logo?: string | null;
  provider_logo?: string | null;
  type_name?: string;
  provider_name?: string;
  in_playground_2026?: boolean;
}

export const DEFAULT_TEAM_MODEL_ICON = '/assets/icons/lobe/default-model.svg';

const BRAND_ICON_MAP: Record<string, string> = {
  火山引擎: 'volcengine',
  字节跳动: 'bytedance',
  字节: 'bytedance',
  豆包: 'doubao',
  谷歌: 'google',
  阿里云: 'alibaba',
  阿里: 'alibaba',
  通义千问: 'qwen',
  通义: 'qwen',
  腾讯云: 'tencent',
  腾讯: 'tencent',
  可灵: 'kling',
  快手: 'kling',
  智谱: 'zhipu',
  百川: 'baichuan',
  百度: 'baidu',
  文心: 'baidu',
  月之暗面: 'kimi',
  阶跃星辰: 'stepfun',
  零一万物: 'yi',
  商汤: 'sensenova',
  深度求索: 'deepseek',
  海螺: 'minimax',
  volcengine: 'volcengine',
  bytedance: 'bytedance',
  doubao: 'doubao',
  seedream: 'doubao',
  seedance: 'doubao',
  alibaba: 'alibaba',
  qwen: 'qwen',
  tencent: 'tencent',
  hunyuan: 'hunyuan',
  google: 'google',
  gemini: 'gemini',
  kling: 'kling',
  zhipu: 'zhipu',
  glm: 'glm',
  chatglm: 'chatglm',
  baichuan: 'baichuan',
  baidu: 'baidu',
  stepfun: 'stepfun',
  sensenova: 'sensenova',
  deepseek: 'deepseek',
  minimax: 'minimax',
  hailuo: 'minimax',
  openai: 'openai',
  gpt: 'openai',
  sora: 'sora',
  anthropic: 'anthropic',
  claude: 'claude',
  meta: 'meta',
  llama: 'meta',
  mistral: 'mistral',
  cohere: 'cohere',
  stability: 'stability',
  midjourney: 'midjourney',
  runway: 'runway',
  suno: 'suno',
  udio: 'udio',
  kimi: 'kimi',
  moonshot: 'kimi',
  grok: 'grok',
  xai: 'xai',
  flux: 'flux',
  vidu: 'vidu',
  luma: 'luma',
  pika: 'pika',
};

function resolveDirectIcon(candidate?: string | null): string | null {
  const raw = (candidate || '').trim();
  if (!raw) return null;
  if (
    raw.startsWith('http://') ||
    raw.startsWith('https://') ||
    raw.startsWith('/') ||
    raw.startsWith('data:')
  ) {
    return raw;
  }
  const cleaned = raw.replace(/\.svg$/i, '').trim();
  if (/^[a-z0-9_-]+$/i.test(cleaned)) {
    return `/assets/icons/lobe/${cleaned}.svg`;
  }
  return null;
}

export function resolveTeamModelIconSrc(model?: Partial<TeamAvailableModel> | null): string {
  if (!model) return DEFAULT_TEAM_MODEL_ICON;
  const direct = resolveDirectIcon(model.logo) || resolveDirectIcon(model.provider_logo);
  if (direct) return direct;

  const candidates = [model.logo, model.provider_logo, model.provider_name, model.name, model.model_id];
  for (const item of candidates) {
    const raw = (item || '').replace(/\.svg$/i, '').trim().toLowerCase();
    if (!raw) continue;
    if (BRAND_ICON_MAP[raw]) {
      return `/assets/icons/lobe/${BRAND_ICON_MAP[raw]}.svg`;
    }
    for (const [key, slug] of Object.entries(BRAND_ICON_MAP)) {
      if (key.length < 2) continue;
      if (/^[a-z0-9_-]+$/i.test(key)) {
        const idx = raw.indexOf(key);
        if (idx === -1) continue;
        const before = idx === 0 ? '' : raw[idx - 1];
        if (before && /[a-z]/i.test(before)) continue;
        return `/assets/icons/lobe/${slug}.svg`;
      }
      if (raw.includes(key)) {
        return `/assets/icons/lobe/${slug}.svg`;
      }
    }
  }
  return DEFAULT_TEAM_MODEL_ICON;
}

export interface TeamInvitedUser {
  id: number;
  user_id: string;
  uid?: string;
  name: string;
  email?: string;
  channel: 'uid' | 'email';
  status: 'pending' | 'declined' | 'joined';
  created_at: string;
  updated_at: string;
  remain_hours?: number;
}

export interface TeamJoinRequest {
  id: number;
  user_id: string;
  uid?: string;
  name: string;
  channel?: 'code' | 'link';
  created_at: string;
}

export interface TeamDetail {
  id: number;
  name: string;
  owner_name?: string;
  role: string;
  max_members?: number;
  invite_code: string;
  invite_link_code?: string;
  join_approval?: number;
  link_join_approval?: number;
  model_limit_enabled?: number;
  allowed_models?: string[];
  email_invite: boolean;
  invited_users?: TeamInvitedUser[];
  join_requests?: TeamJoinRequest[];
  members: TeamMember[];
}

export function describeMemberModelPermission(
  member: TeamMember,
  teamLimitEnabled: number,
  teamAllowedModels: string[] | number = [],
): { label: string; restricted: boolean } {
  const mode = Number(member.model_limit_mode ?? 0);
  const teamList = Array.isArray(teamAllowedModels) ? teamAllowedModels : null;
  const teamAllowedCount = teamList ? teamList.length : Number(teamAllowedModels || 0);
  if (mode === 1) {
    const rawList = Array.isArray(member.allowed_models) ? member.allowed_models : [];
    const count =
      teamLimitEnabled === 1 && teamList
        ? rawList.filter((id) => teamList.includes(id)).length
        : rawList.length;
    return {
      label:
        count > 0
          ? i18n.t('teams.perm_custom_count', '指定 {{count}} 个', { count })
          : i18n.t('teams.perm_custom_none', '未开放模型'),
      restricted: true,
    };
  }
  if (teamLimitEnabled === 1) {
    return {
      label:
        teamAllowedCount > 0
          ? i18n.t('teams.perm_follow_team_count', '团队模型 ({{count}})', { count: teamAllowedCount })
          : i18n.t('teams.perm_follow_team_none', '团队模型 (0)'),
      restricted: true,
    };
  }
  return { label: i18n.t('teams.perm_follow_team_unlimited', '团队模型'), restricted: false };
}

export interface Palette {
  isLight: boolean;
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  cardBg: string;
  cardBorder: string;
  cardHoverBg: string;
  cardHoverBorder: string;
  subtleBg: string;
  subtleBorder: string;
  iconBoxBg: string;
  iconBoxBorder: string;
  iconColor: string;
  modalBg: string;
  modalFooterBg: string;
  inputBg: string;
  inputBorder: string;
  inputFocusRing: string;
  primaryBg: string;
  primaryHoverBg: string;
  primaryText: string;
  primaryDisabledBg: string;
  primaryDisabledText: string;
  outlineBg: string;
  outlineBorder: string;
  outlineHoverBg: string;
  outlineHoverBorder: string;
  outlineText: string;
  badgeBg: string;
  badgeBorder: string;
  badgeText: string;
  dangerBg: string;
  dangerBorder: string;
  dangerText: string;
  divider: string;
}

export function buildPalette(isLight: boolean): Palette {
  if (isLight) {
    return {
      isLight: true,
      textPrimary: '#09090b',
      textSecondary: '#71717a',
      textMuted: '#a1a1aa',
      cardBg: '#ffffff',
      cardBorder: '#e8e8e8',
      cardHoverBg: '#fafafa',
      cardHoverBorder: '#d9d9d9',
      subtleBg: '#fafafa',
      subtleBorder: '#e8e8e8',
      iconBoxBg: '#f4f4f5',
      iconBoxBorder: '#e4e4e7',
      iconColor: '#3f3f46',
      modalBg: '#ffffff',
      modalFooterBg: '#fafafa',
      inputBg: '#fafafa',
      inputBorder: '#d9d9d9',
      inputFocusRing: '0 0 0 2px rgba(24, 24, 27, 0.8)',
      primaryBg: '#18181b',
      primaryHoverBg: '#27272a',
      primaryText: '#fafafa',
      primaryDisabledBg: '#e4e4e7',
      primaryDisabledText: '#a1a1aa',
      outlineBg: '#f4f4f5',
      outlineBorder: '#e4e4e7',
      outlineHoverBg: 'rgba(0, 0, 0, 0.04)',
      outlineHoverBorder: '#d4d4d8',
      outlineText: '#09090b',
      badgeBg: 'rgba(0, 0, 0, 0.04)',
      badgeBorder: 'rgba(0, 0, 0, 0.1)',
      badgeText: '#52525b',
      dangerBg: '#f4f4f5',
      dangerBorder: '#d4d4d8',
      dangerText: '#27272a',
      divider: '#f0f0f0',
    };
  }
  return {
    isLight: false,
    textPrimary: '#fafafa',
    textSecondary: '#a1a1aa',
    textMuted: 'rgba(255, 255, 255, 0.42)',
    cardBg: '#141414',
    cardBorder: '#303030',
    cardHoverBg: '#1a1a1a',
    cardHoverBorder: '#424242',
    subtleBg: '#1a1a1a',
    subtleBorder: '#303030',
    iconBoxBg: 'rgba(255, 255, 255, 0.05)',
    iconBoxBorder: 'rgba(255, 255, 255, 0.1)',
    iconColor: '#e5e5e5',
    modalBg: '#141414',
    modalFooterBg: '#1a1a1a',
    inputBg: 'rgba(255, 255, 255, 0.05)',
    inputBorder: 'rgba(255, 255, 255, 0.12)',
    inputFocusRing: '0 0 0 2px rgba(250, 250, 250, 0.72)',
    primaryBg: '#fafafa',
    primaryHoverBg: '#ffffff',
    primaryText: '#18181b',
    primaryDisabledBg: 'rgba(255, 255, 255, 0.12)',
    primaryDisabledText: 'rgba(255, 255, 255, 0.42)',
    outlineBg: 'rgba(255, 255, 255, 0.04)',
    outlineBorder: 'rgba(255, 255, 255, 0.1)',
    outlineHoverBg: 'rgba(255, 255, 255, 0.04)',
    outlineHoverBorder: 'rgba(255, 255, 255, 0.2)',
    outlineText: '#fafafa',
    badgeBg: 'rgba(255, 255, 255, 0.06)',
    badgeBorder: 'rgba(255, 255, 255, 0.12)',
    badgeText: '#e5e5e5',
    dangerBg: 'rgba(255, 255, 255, 0.05)',
    dangerBorder: 'rgba(255, 255, 255, 0.16)',
    dangerText: '#e4e4e7',
    divider: '#303030',
  };
}

export function formatMoney(v: number | undefined | null): string {
  const num = Number(v || 0);
  if (!Number.isFinite(num) || Math.abs(num) < 1e-9) return '0.00';
  const fixed6 = num.toFixed(6);
  const trimmed = fixed6.replace(/(\.\d*?[1-9])0+$/, '$1').replace(/\.000000$/, '.00');
  const dotIdx = trimmed.indexOf('.');
  if (dotIdx === -1) return `${trimmed}.00`;
  const decimals = trimmed.length - dotIdx - 1;
  return decimals < 2 ? num.toFixed(2) : trimmed;
}

export function getInitialMark(label: string): string {
  const clean = label.trim();
  if (!clean) return 'T';
  return (Array.from(clean)[0] || 'T').toUpperCase();
}
