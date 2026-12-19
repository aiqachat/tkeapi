/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Tag } from 'antd';
import {
  Cuboid,
  Image as ImageIcon,
  ListOrdered,
  MessageSquare,
  Box,
  Mic,
  Sparkles,
  Video,
  Wrench,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';

const TYPE_TAG_ICON_SIZE = 11;

const TYPE_TAG_STYLE: React.CSSProperties = {
  margin: 0,
  borderRadius: 4,
  display: 'inline-flex',
  alignItems: 'center',
  gap: 3,
  fontSize: 10,
  lineHeight: '16px',
  padding: '1px 6px',
  whiteSpace: 'nowrap',
};

interface LogActionTypeMeta {
  labelKey?: string;
  defaultLabel: string;
  color: string;
  icon: React.ReactNode;
}

function resolveLogActionTypeMeta(
  actionType: string | null | undefined,
  visionOnly: boolean,
): LogActionTypeMeta | null {
  const raw = actionType || '';
  if (raw === '图片' || raw === '图像' || raw === 'image') {
    return { labelKey: 'logs.type_image', defaultLabel: '图片', color: 'purple', icon: <ImageIcon size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '视频' || raw === 'video') {
    return { labelKey: 'logs.type_video', defaultLabel: '视频', color: 'orange', icon: <Video size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '媒体工具' || raw === 'media_tool' || raw === '封装') {
    return { labelKey: 'logs.type_media_tool', defaultLabel: '媒体工具', color: 'volcano', icon: <Sparkles size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (visionOnly) {
    return null;
  }
  if (raw === '3d') {
    return { labelKey: 'logs.type_3d', defaultLabel: '3D', color: 'cyan', icon: <Box size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '聊天' || raw === 'chat') {
    return { labelKey: 'logs.type_chat', defaultLabel: '聊天', color: 'blue', icon: <MessageSquare size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '音频' || raw === 'audio') {
    return { labelKey: 'logs.type_audio', defaultLabel: '音频', color: 'green', icon: <Mic size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '向量' || raw === 'embedding') {
    return { labelKey: 'logs.type_embedding', defaultLabel: '向量', color: 'cyan', icon: <Cuboid size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw === '排序' || raw === 'rerank') {
    return { labelKey: 'logs.type_rerank', defaultLabel: '排序', color: 'geekblue', icon: <ListOrdered size={TYPE_TAG_ICON_SIZE} /> };
  }
  if (raw) {
    return { defaultLabel: raw, color: 'default', icon: <Wrench size={TYPE_TAG_ICON_SIZE} /> };
  }
  return { labelKey: 'logs.type_other', defaultLabel: '其它', color: 'default', icon: <Wrench size={TYPE_TAG_ICON_SIZE} /> };
}

interface LogActionTypeTagProps {
  actionType?: string | null;
  /** 仅渲染视觉类（图片 / 视频 / 媒体工具）标签，非视觉类型返回 fallback */
  visionOnly?: boolean;
  fallback?: React.ReactNode;
}

/** 日志记录与任务列表共用的类型标签（统一图标、字号与内边距） */
export const LogActionTypeTag: React.FC<LogActionTypeTagProps> = ({
  actionType,
  visionOnly = false,
  fallback = null,
}) => {
  const { t } = useTranslation();
  const meta = resolveLogActionTypeMeta(actionType, visionOnly);
  if (!meta) return <>{fallback}</>;

  return (
    <Tag color={meta.color} style={TYPE_TAG_STYLE}>
      {meta.icon}
      <span>{meta.labelKey ? t(meta.labelKey, meta.defaultLabel) : meta.defaultLabel}</span>
    </Tag>
  );
};
