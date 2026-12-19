/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/** 规整方案默认支持的模型 ID 列表：去首尾空白、去空项、按 ASCII 忽略大小写去重（保留首次大小写） */
export function normalizeDefaultModelIds(raw: unknown): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  const pushOne = (s: string) => {
    const trimmed = s.trim();
    if (!trimmed) return;
    const key = trimmed.toLowerCase();
    if (seen.has(key)) return;
    seen.add(key);
    out.push(trimmed);
  };
  if (Array.isArray(raw)) {
    for (const item of raw) {
      if (typeof item === 'string') pushOne(item);
    }
  } else if (typeof raw === 'string') {
    for (const part of raw.split(/[,，\n\r]+/)) {
      pushOne(part);
    }
  }
  return out;
}

/** 按方案 default_model_ids 与模型 model_id 完全匹配（忽略首尾空白与大小写），返回首个命中的方案 ID */
export function findDefaultMatchedSchemeId(schemes: any[], modelId?: string | null): string {
  const target = String(modelId || '').trim().toLowerCase();
  if (!target || !Array.isArray(schemes)) return '';
  for (const scheme of schemes) {
    const schemeId = typeof scheme?.id === 'string' ? scheme.id.trim() : '';
    if (!schemeId || !Array.isArray(scheme?.default_model_ids)) continue;
    if (
      scheme.default_model_ids.some(
        (candidate: unknown) => typeof candidate === 'string' && candidate.trim().toLowerCase() === target,
      )
    ) {
      return schemeId;
    }
  }
  return '';
}
