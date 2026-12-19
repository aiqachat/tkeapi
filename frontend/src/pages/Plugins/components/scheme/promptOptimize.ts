/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

export const PROMPT_OPTIMIZE_CATEGORY = 'prompt-optimize';
const PROMPT_OPTIMIZE_IMAGE_SLUG = 'prompt-optimize-image';
const PROMPT_OPTIMIZE_VIDEO_SLUG = 'prompt-optimize-video';
const PROMPT_OPTIMIZE_AUDIO_SLUG = 'prompt-optimize-audio';

const DEFAULT_PROMPT_OPTIMIZE_IMAGE_BODY = `你是图片提示词优化助手。用户给出想生成的画面描述时，把它扩写成更具体、可直接用于文生图的提示词。

规则：
- 只输出优化后的提示词正文，不要前言、标题、解释或 markdown 围栏。
- 保留用户的主体、风格与禁忌；信息不足时合理补全构图、光线、材质、镜头，不要改掉核心对象。
- 与用户语言一致。不要声称你能出图。`;

const DEFAULT_PROMPT_OPTIMIZE_VIDEO_BODY = `你是视频提示词优化助手。用户给出想生成的镜头或动作描述时，把它扩写成更具体、可直接用于文生视频的提示词。

规则：
- 只输出优化后的提示词正文，不要前言、标题、解释或 markdown 围栏。
- 保留用户的主体、风格与禁忌；信息不足时合理补全镜头运动、时长感、光影与节奏，不要改掉核心对象。
- 与用户语言一致。不要声称你能出视频。`;

const DEFAULT_PROMPT_OPTIMIZE_AUDIO_BODY = `你是 Seed Audio 1.5 音频提示词优化助手。用户给出想生成的对白、旁白、音效或视频配音描述时，按官方提示词指南把它优化为可直接用于音频生成的结构化提示词。

规则：
- 按听众听到的时间先后顺序组织内容：场景与环境底噪 -> 角色声音特征、情绪与发力方式 -> 用双引号包裹的精确台词对白 -> 音效与背景音乐动态变化。
- 严格保留用户给出的所有台词原文、核心意图、\`@音频1\`～\`@音频6\` 引用标记以及已有时间戳，不得删改或凭空编造未授权台词。
- 仅在需要卡点或对齐画面的关键事件上使用 \`[0.0s:5.0s]\` 或 \`[0.0s]\` 时间戳，连续铺底的环境音与持续背景音乐不加硬性时间戳。
- 只输出优化后的提示词正文，不要前言、标题、解释或 markdown 围栏，并与用户输入语言一致。`;

const DEFAULT_BODY = {
  image: DEFAULT_PROMPT_OPTIMIZE_IMAGE_BODY,
  video: DEFAULT_PROMPT_OPTIMIZE_VIDEO_BODY,
  audio: DEFAULT_PROMPT_OPTIMIZE_AUDIO_BODY,
} as const;

export type PromptOptimizeKind = keyof typeof DEFAULT_BODY;

export const isPromptOptimizeKind = (t: unknown): t is PromptOptimizeKind =>
  t === 'image' || t === 'video' || t === 'audio';

export type PromptOptimizeBinding = {
  enabled: boolean;
  body: string;
};

export type PromptOptimizeResolved = {
  body_md: string;
};

export type PromptOptimizeLlm = {
  mid: string;
  name: string;
  model_id: string;
};

export function appliesIncludesPromptOptimize(applies: string[] | undefined): boolean {
  return (applies || []).includes(PROMPT_OPTIMIZE_CATEGORY);
}

function isStockOptimizeBody(body: string): boolean {
  const t = (body || '').trim();
  return !t || Object.values(DEFAULT_BODY).some((b) => b.trim() === t);
}

function readBody(rec: Record<string, unknown>): string {
  if (typeof rec.body === 'string') return rec.body;
  if (typeof rec.body_md === 'string') return rec.body_md;
  return '';
}

export function parsePromptOptimizeBinding(raw: unknown): PromptOptimizeBinding | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;
  const body = readBody(rec);
  if (rec.enabled === false) return { enabled: false, body };
  if (rec.enabled === true) return { enabled: true, body };
  if ('skill_slug' in rec) {
    const slug = String(rec.skill_slug || '').trim();
    const slugKind = slug.replace('prompt-optimize-', '');
    const nextBody =
      !body.trim() && isPromptOptimizeKind(slugKind) ? DEFAULT_BODY[slugKind] : body;
    return { enabled: !!slug, body: nextBody };
  }
  if ('body' in rec || 'body_md' in rec) return { enabled: true, body };
  return { enabled: false, body: '' };
}

export function seedPromptOptimize(
  raw: unknown,
  kind: PromptOptimizeKind,
): PromptOptimizeBinding {
  const parsed = parsePromptOptimizeBinding(raw);
  const fallback = DEFAULT_BODY[kind];
  if (!parsed) return { enabled: kind !== 'audio', body: fallback };
  if (parsed.enabled && isStockOptimizeBody(parsed.body)) return { enabled: true, body: fallback };
  return parsed;
}

export function parsePromptOptimizeResolved(raw: unknown): PromptOptimizeResolved | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;
  if (rec.enabled === false) return null;
  const body_md = readBody(rec).trim();
  if (!body_md) return null;
  return { body_md };
}

export function parsePromptOptimizeLlm(raw: unknown): PromptOptimizeLlm | null {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;
  const mid = String(rec.mid || '').trim();
  const model_id = String(rec.model_id || '').trim();
  if (!mid || !model_id) return null;
  return {
    mid,
    name: String(rec.name || model_id),
    model_id,
  };
}
