/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

/** 从详情 plugin_tag 解析展开展示字段（列表不返回该列） */
export function parsePluginTagMeta(pluginTag?: string | null): {
  clientCt?: string;
  cascadeS1TaskId?: string;
  cascadePixel?: boolean;
  upstreamTaskId?: string;
  upstreamModel?: string;
} {
  if (!pluginTag) return {};
  try {
    const tag = JSON.parse(pluginTag);
    const s1 = tag?.cascade?.s1_task_id;
    const upstream = tag?.upstream_task;
    const upstreamModel = tag?.upstream_model;
    return {
      clientCt: typeof tag?.client_ct === 'string' && tag.client_ct ? tag.client_ct : undefined,
      cascadeS1TaskId: typeof s1 === 'string' && s1 ? s1 : undefined,
      cascadePixel: tag?.cascade?.token_mode === 'pixel' ? true : undefined,
      upstreamTaskId: typeof upstream === 'string' && upstream ? upstream : undefined,
      upstreamModel: typeof upstreamModel === 'string' && upstreamModel ? upstreamModel : undefined,
    };
  } catch {
    return {};
  }
}
