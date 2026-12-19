/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { ChannelCategory } from '../types';

export interface SplitChannelCategories {
  level1: ChannelCategory[];
  childrenByParent: Map<number, ChannelCategory[]>;
  byId: Map<number, ChannelCategory>;
}

/** 将扁平分类列表拆分为一级分类、按 parent_id 分组的二级分类映射与 ID 索引 */
export function splitChannelCategories(categories: ChannelCategory[]): SplitChannelCategories {
  const byId = new Map<number, ChannelCategory>();
  const level1: ChannelCategory[] = [];
  const childrenByParent = new Map<number, ChannelCategory[]>();

  for (const c of categories) {
    byId.set(c.id, c);
  }
  for (const c of categories) {
    if (c.parent_id && byId.has(c.parent_id)) {
      const list = childrenByParent.get(c.parent_id) ?? [];
      list.push(c);
      childrenByParent.set(c.parent_id, list);
    } else {
      level1.push(c);
    }
  }
  return { level1, childrenByParent, byId };
}

/** 获取分类展示名称（二级分类展示为 "一级 / 二级"） */
export function formatCategoryDisplayName(
  categories: ChannelCategory[],
  categoryId?: number | null,
): string | null {
  if (!categoryId) return null;
  const cat = categories.find(c => c.id === categoryId);
  if (!cat) return null;
  if (cat.parent_id) {
    const parent = categories.find(p => p.id === cat.parent_id);
    if (parent) return `${parent.name} / ${cat.name}`;
  }
  return cat.name;
}

/** 获取某个一级分类及其下属所有二级分类 ID 集合（用于统计计数与一级联动筛选） */
export function getCategoryScopeIds(
  categories: ChannelCategory[],
  level1Id: number,
): Set<number> {
  const ids = new Set<number>([level1Id]);
  for (const c of categories) {
    if (c.parent_id === level1Id) {
      ids.add(c.id);
    }
  }
  return ids;
}

/** 构建层级扁平下拉选项（一级在前、二级以 "一级 / 二级" 紧随其后） */
export function buildCategorySelectOptions(
  categories: ChannelCategory[],
  include: (c: ChannelCategory) => boolean = c => !!c.is_active,
): { label: string; value: number }[] {
  const { level1, childrenByParent } = splitChannelCategories(categories);
  const options: { label: string; value: number }[] = [];
  for (const parent of level1) {
    if (include(parent)) {
      options.push({ label: parent.name, value: parent.id });
    }
    const children = childrenByParent.get(parent.id) ?? [];
    for (const child of children) {
      if (include(child)) {
        options.push({ label: `${parent.name} / ${child.name}`, value: child.id });
      }
    }
  }
  return options;
}
