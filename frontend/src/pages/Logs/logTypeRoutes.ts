/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { useState } from 'react';
import { useLocation, useNavigate, useParams } from 'react-router-dom';

const SLUG_TO_LABEL = {
  vision: '视觉',
  '3d': '3D',
  chat: '聊天',
  audio: '音频',
  embedding: '向量',
  rerank: '排序',
  other: '其它',
  all: '全部',
  kling: '扩展接口',
} as const;

type LogTypeSlug = keyof typeof SLUG_TO_LABEL;
type LogListKind = 'logs' | 'task-logs';

const DEFAULT_TYPE_STORAGE_KEY: Record<LogListKind, string> = {
  logs: 'default_log_type',
  'task-logs': 'default_task_log_type',
};

const LABEL_TO_SLUG: Record<string, LogTypeSlug> = {
  视觉: 'vision',
  '3D': '3d',
  '3d': '3d',
  聊天: 'chat',
  音频: 'audio',
  向量: 'embedding',
  排序: 'rerank',
  其它: 'other',
  全部: 'all',
  扩展接口: 'kling',
  vision: 'vision',
  chat: 'chat',
  audio: 'audio',
  embedding: 'embedding',
  rerank: 'rerank',
  other: 'other',
  all: 'all',
  kling: 'kling',
};

function parseLogTypeSlug(raw: string | undefined | null): LogTypeSlug | null {
  if (!raw) return null;
  return LABEL_TO_SLUG[raw] ?? null;
}

function defaultLogTypeSlug(kind: LogListKind): LogTypeSlug {
  const saved = parseLogTypeSlug(localStorage.getItem(DEFAULT_TYPE_STORAGE_KEY[kind]));
  return saved && saved !== 'kling' ? saved : 'vision';
}

function defaultLogTypeLabel(kind: LogListKind): string {
  return SLUG_TO_LABEL[defaultLogTypeSlug(kind)];
}

function logListBasePath(pathname: string, kind: LogListKind): string {
  const normalized = pathname.replace(/\/+$/, '') || '/';
  const marker = kind === 'task-logs' ? '/task-logs' : '/logs';
  const idx = normalized.lastIndexOf(marker);
  if (idx === -1) return normalized;
  return normalized.slice(0, idx + marker.length);
}

const AUDIO_ENDPOINT_RE = /\/(audio|tts|speech)/i;

/** 是否按视频类展示 `含视/无视` 标记（排除图片/音频端点的媒体工具） */
export function isVideoLikeLogAction(actionType?: string | null, endpoint?: string | null): boolean {
  return (
    actionType === '视频' ||
    (actionType === '媒体工具' && !endpoint?.includes('image') && !AUDIO_ENDPOINT_RE.test(endpoint || ''))
  );
}

/** 是否支持任务列表媒体弹窗预览（音频类仅在列表已提取到可播 preview_urls 时显示，避免流式/二进制记录出现无效按钮） */
export function isPreviewableLogAction(
  actionType?: string | null,
  endpoint?: string | null,
  previewUrls?: string[] | null,
): boolean {
  if (
    actionType === '音频' ||
    actionType === 'audio' ||
    (actionType === '媒体工具' && AUDIO_ENDPOINT_RE.test(endpoint || ''))
  ) {
    return (previewUrls?.length ?? 0) > 0;
  }
  return (
    actionType === '图片' ||
    actionType === '图像' ||
    actionType === 'image' ||
    actionType === '视频' ||
    actionType === 'video' ||
    actionType === '3D' ||
    actionType === '3d' ||
    actionType === '媒体工具'
  );
}

export function useLogTypeRoute(kind: LogListKind) {
  const { logType: logTypeParam } = useParams<{ logType?: string }>();
  const location = useLocation();
  const navigate = useNavigate();
  const resolvedSlug = parseLogTypeSlug(logTypeParam);
  const basePath = logListBasePath(location.pathname, kind);
  const actionTypeFilter = SLUG_TO_LABEL[resolvedSlug ?? defaultLogTypeSlug(kind)];
  const [defaultLogType, setDefaultLogTypeState] = useState(() => defaultLogTypeLabel(kind));

  const redirectTo =
    !resolvedSlug || logTypeParam !== resolvedSlug
      ? `${basePath}/${resolvedSlug ?? defaultLogTypeSlug(kind)}${location.search}`
      : null;

  const goLogType = (label: string) => {
    const slug = parseLogTypeSlug(label) ?? defaultLogTypeSlug(kind);
    const next = `${basePath}/${slug}${location.search}`;
    if (`${location.pathname}${location.search}` !== next) {
      navigate(next);
    }
  };

  const setDefaultLogType = (label: string) => {
    const slug = parseLogTypeSlug(label) ?? 'vision';
    const normalized = SLUG_TO_LABEL[slug];
    localStorage.setItem(DEFAULT_TYPE_STORAGE_KEY[kind], normalized);
    setDefaultLogTypeState(normalized);
  };

  return { actionTypeFilter, redirectTo, goLogType, defaultLogType, setDefaultLogType };
}
