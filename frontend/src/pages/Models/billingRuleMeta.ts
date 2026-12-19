/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { TFunction } from 'i18next';

export interface BillingRuleGuideItem {
  value: string;
  labelKey?: string;
  fallbackLabel: string;
  hintKey: string;
  fallbackHint: string;
  keywords?: string;
  category: 'general' | 'vendor';
  pluginOnly?: boolean;
}

type RuleDef = readonly [
  value: string,
  fallbackLabel: string,
  fallbackHint: string,
  category: 'general' | 'vendor',
  labelKey?: string,
  keywords?: string,
  hintKey?: string,
  pluginOnly?: boolean,
];

const toItems = (defs: readonly RuleDef[]): BillingRuleGuideItem[] =>
  defs.map(([value, fallbackLabel, fallbackHint, category, labelKey, keywords, hintKey, pluginOnly]) => ({
    value,
    fallbackLabel,
    fallbackHint,
    category,
    labelKey,
    keywords,
    hintKey: hintKey ?? `billing_rules.hint_${value}`,
    pluginOnly,
  }));

export const BILLING_RULE_GUIDE_META: Record<string, BillingRuleGuideItem[]> = {
  tokens: toItems([
    ['standard', '标准计费', 'DeepSeek V4、Grok 4.6、Qwen 3.7 · 输入/输出/读缓', 'general', 'models.rule_standard', 'standard deepseek v4 grok 4.6 qwen 3.7 千问 通用 对话'],
    ['gpt_chat', '阶梯缓存 (30m/12h)', 'GPT-6 Astra、GPT-5、Responses · 30m/12h 写缓', 'general', 'models.rule_gpt_chat', 'gpt 6 astra 5 o3 o4 openai chat responses 30m 12h'],
    ['claude', '阶梯缓存 (5m/1h)', 'Claude Fable 5、千问 4、MiniMax · 5m/1h 写缓', 'general', 'models.rule_claude', 'claude fable 5 opus sonnet haiku anthropic qwen 4 千问 4 minimax 5m 1h'],
    ['gemini', '多模态阶梯缓存', 'Gemini 4、Nano Banana 2.1 · 音频入/出图', 'general', 'models.rule_gemini', 'gemini 4 3 2.5 google nano banana 2.1 音频 图片'],
    ['kimi_chat', '上下文缓存 (5m/1h)', 'Kimi K2 等 · 5m/1h 写缓（无阶梯）', 'general', 'models.rule_kimi_chat', 'kimi k2 moonshot 月之暗面 5m 1h'],
    ['tiered', '上下文阶梯', '通用长上下文 · 按入/出长度分档', 'general', 'models.rule_tiered', 'tiered 阶梯 上下文 长文本'],
    ['multimodal', '多模态计费', '视觉/排序模型 · 图文入/出独立定价', 'general', 'models.rule_multimodal', 'multimodal 多模态 图文 rerank 排序 视觉'],
    ['doubao_chat', '双维阶梯计费', '豆包 2.0 等 · 音频/低延迟双维阶梯', 'general', 'rate_display.doubao_chat', 'doubao 2.0 豆包 火山 方舟 低延迟 音频'],
    ['gpt_billing', '图片分项计费', 'GPT Image 2 / 1.5 · 按项开关定价', 'vendor', 'rate_display.gpt_billing', 'gpt image 2 1.5 openai 图片 生图'],
    ['seedance2.0', 'Seedance 2 规则', 'Seedance 2.0 / Fast · 按分辨率', 'vendor', 'billing_rules.rule_seedance2', 'seedance 2.0 fast 火山 视频', 'billing_rules.hint_seedance2'],
    ['seedance1.5pro', 'Seedance 1.5 规则', 'Seedance 1.5 Pro · 含/无语音', 'vendor', 'billing_rules.rule_seedance15', 'seedance 1.5 pro 火山 视频', 'billing_rules.hint_seedance15'],
    ['seedance1.0', 'Seedance 1 规则', 'Seedance 1.0 · 在线/离线', 'vendor', 'billing_rules.rule_seedance10', 'seedance 1.0 火山 视频', 'billing_rules.hint_seedance10'],
    ['glm_5_3', 'GLM 5.3 规则', 'GLM 5.3 / 5.2 · 智谱含缓存拆账', 'vendor', undefined, 'glm 5.3 5.2 智谱'],
  ]),
  requests: toItems([
    ['fixed', '固定费率', 'Embedding、通用接口 · 按次/千次', 'general', 'rate_display.fixed', 'fixed embedding 向量 固定 按次 千次'],
    ['per_image', '按张收费', 'FLUX、Midjourney 等 · 按张收费', 'general', 'rate_display.per_image_rule', 'per_image flux midjourney mj 生图 按张 图片'],
    ['image_resolution', '分辨率 K', 'Seedream 5.0 等 · 输出 1K/2K/4K', 'general', 'rate_display.image_resolution', 'image_resolution seedream 5.0 1k 2k 4k 分辨率 生图'],
    ['image_resolution_io', '分辨率 K(双向)', '修图/重绘模型 · 入/出分辨率分档', 'general', 'rate_display.image_resolution_io', 'image_resolution_io 修图 重绘 双向 分辨率 1k 2k 4k'],
    ['image_size_pixel', '分辨率像素', 'GPT Image 等 · 按宽×高像素分档', 'general', 'rate_display.image_size_pixel', 'image_size_pixel gpt image 像素 尺寸 生图'],
    ['characters', '字符计费', 'Doubao TTS 3、Qwen Audio 3.1 · 按万字', 'general', 'rate_display.characters', 'characters tts doubao 3 qwen audio 3.1 语音 合成 万字'],
    ['vidu_image', 'Vidu 图片', 'Vidu Q3/Q4 生图 · 属性×分辨率查表', 'vendor', 'rate_display.vidu_image', 'vidu q3 q4 image 图片 生图'],
    ['volc_seedream_pro', '火山Seedream', 'Seedream 5.0 Pro · 规格/图层计费', 'vendor', 'billing_rules.rule_volc_seedream_pro', 'volc seedream 5.0 pro 火山 生图 图层'],
    ['volc_image_enhance', '火山图像增强', 'MediaKit 图像增强 · 按版本/千次查表', 'vendor', 'rate_display.volc_image_enhance', 'volc mediakit enhance image 火山 图像增强 画质增强 标准 专业 大模型'],
  ]),
  duration: toItems([
    ['standard', '固定时长', 'MAGI-2、Sora、Veo 等 · 按秒/分钟', 'general', 'billing_rules.rule_fixed_duration', 'standard magi 2 sora veo runway 时长 按秒 按分钟 视频', 'billing_rules.hint_duration_standard'],
    ['video_resolution', '分辨率阶梯', 'MAGI-2、Veo、Wan 等 · 分辨率秒价', 'general', 'rate_display.video_resolution', 'video_resolution magi 2 veo wan 万相 分辨率 秒价 视频'],
    ['video_res_ref', '分辨率 + 参考视频', '通用视频 · 按分辨率/参考视频秒价', 'general', 'rate_display.video_res_ref', 'video_res_ref 参考视频 分辨率 秒价 第三方 火山 视频'],
    ['video_seconds_io', '双向秒价 + 参考图', 'HappyWan、Wan 3.0 等 · 入/出秒价+参考图', 'general', 'rate_display.video_seconds_io', 'video_seconds_io happywan prime wan 3.0 阿里 万相 参考图 双向 秒价 视频'],
    ['video_seconds_ref', '双向秒价 + 参考视频', '参考视频生成 · 入/出秒价+参考视频', 'general', 'rate_display.video_seconds_ref', 'video_seconds_ref 参考视频 双向 秒价 视频'],
    ['video_quality', '画质与帧率', 'Arklin DetailX、超分/插帧 · 画质帧率', 'general', 'rate_display.video_quality', 'video_quality arklin detailx 超分 插帧 画质 帧率 视频增强'],
    ['minimax_h3', 'MiniMax (秒价+参考图)', 'MiniMax Hailuo H3 · 秒价+输入图', 'vendor', 'billing_rules.rule_minimax_h3', 'minimax hailuo h3 海螺 视频'],
    ['fal_ref_video', 'fal H3-MAX', 'fal H3-MAX · 成片秒价+参考超额', 'vendor', undefined, 'fal h3 max minimax 视频'],
    ['kling_video', '可灵视频', '可灵 1.5/2.0/3.0 · 模式/声音查表', 'vendor', 'rate_display.kling_video', 'kling 可灵 1.5 2.0 3.0 视频'],
    ['kling4_video', '可灵 4.0 视频', '可灵 4.0 · 分辨率矩阵计费', 'vendor', 'rate_display.kling4_video', 'kling 4.0 kling4 可灵 4.0 视频'],
    ['vidu_video', 'Vidu 视频', 'Vidu Q3/Q4 视频 · 属性×分辨率秒价', 'vendor', 'rate_display.vidu_video', 'vidu q3 q4 video 视频'],
    ['volc_audio_gen', '火山音频生成 1.5', 'SeedAudio 1.5 · 音频按任务查表', 'vendor', 'rate_display.volc_audio_gen', 'volc seed audio 1.5 seedaudio 火山 音频'],
    ['volc_enhance_cascade', '火山级联封装', '火山级联增强插件专用 · 视频超分', 'vendor', 'rate_display.volc_enhance_cascade', 'volc enhance cascade 火山 级联 增强 超分', undefined, true],
  ]),
};

export const getBillingRuleItemLabel = (t: TFunction, item: BillingRuleGuideItem): string =>
  item.labelKey ? t(item.labelKey, item.fallbackLabel) : item.fallbackLabel;

export const getBillingRuleItemHint = (t: TFunction, item: BillingRuleGuideItem): string =>
  t(item.hintKey, item.fallbackHint);

export const getBillingRuleLabel = (
  t: TFunction,
  billingRule: string,
  billingType?: string,
): string => {
  const lists =
    billingType && BILLING_RULE_GUIDE_META[billingType]
      ? [BILLING_RULE_GUIDE_META[billingType]]
      : [
          BILLING_RULE_GUIDE_META.tokens,
          BILLING_RULE_GUIDE_META.requests,
          BILLING_RULE_GUIDE_META.duration,
        ];
  for (const list of lists) {
    const found = list.find((item) => item.value === billingRule);
    if (found) return getBillingRuleItemLabel(t, found);
  }
  return billingRule;
};
