/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { ClassificationCount } from '../types';

/** 运营模型 / 模型仓库 → 列表与 stats 共用的查询参数 */
export type ModelSourceFilter = 'custom' | 'library';

/** id=0：未分类芯片，与后端 `Some(0)` / IS NULL 一致 */
export function unclassifiedChip(count = 0) {
  return { id: 0, name: '未分类', name_en: 'Uncategorized', count };
}

/** 与模型管理 /classifications/stats 一致的分类 ID 匹配：null=全部，0=未分类（null/空/0） */
export function matchesClassId(modelVal: unknown, selectedId: number | null): boolean {
  if (selectedId == null) return true;
  if (selectedId === 0) return modelVal == null || modelVal === '' || Number(modelVal) === 0;
  return Number(modelVal) === selectedId;
}

/** 基于当前模型子集与分类元数据计算单维度实时计数，并附带「未分类」芯片 */
export function buildCrossDimStats<T extends ClassificationCount>(
  baseItems: T[],
  subset: Record<string, any>[],
  field: 'provider_id' | 'api_provider_id' | 'type_id',
): ClassificationCount[] {
  const counts = new Map<number, number>();
  let unclassified = 0;
  for (const m of subset) {
    const v = m?.[field];
    if (v == null || v === '' || Number(v) === 0) {
      unclassified += 1;
    } else {
      const id = Number(v);
      counts.set(id, (counts.get(id) || 0) + 1);
    }
  }
  const items: ClassificationCount[] = (baseItems || [])
    .filter((item) => item && Number(item.id) > 0)
    .map((item) => ({ ...item, count: counts.get(Number(item.id)) || 0 }));
  return [...items, unclassifiedChip(unclassified)];
}

export function buildClassificationParams(
  providerId: number | null | undefined,
  apiProviderId: number | null | undefined,
  typeId: number | null | undefined,
  source?: ModelSourceFilter | null,
): Record<string, string | number> {
  const params: Record<string, string | number> = {};
  if (providerId != null) params.provider_id = providerId;
  if (apiProviderId != null) params.api_provider_id = apiProviderId;
  if (typeId != null) params.type_id = typeId;
  if (source === 'library') params.source = 'library';
  else if (source === 'custom') params.source = 'custom';
  return params;
}
