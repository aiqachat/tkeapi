/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Button } from 'antd';
import { useTranslation } from 'react-i18next';
import {
  Bell,
  ChevronDown,
  ChevronUp,
  Pin,
} from 'lucide-react';
import type { Announcement } from '../types';
import { getAnnouncementDisplayTime, getAnnouncementLabel } from '../utils/announcement';
import { toDisplayLocale } from '../utils/language';
import { softAccent } from '../theme/tokens';

export interface ConsoleTeamInvite {
  id: number;
  team_id: number;
  team_name: string;
  code: string;
  inviter_name: string;
  created_at: string;
  kind?: 'invite' | 'join_request';
  applicant_uid?: string;
}

interface ConsoleNotificationFeedProps {
  announcements: Announcement[];
  teamInvites?: ConsoleTeamInvite[];
  acceptingInviteId?: number | null;
  onAcceptTeamInvite?: (inv: ConsoleTeamInvite) => void;
  onDeclineTeamInvite?: (inviteId: number) => void;
  onNavigateTeamInvite?: (inv: ConsoleTeamInvite) => void;
  unreadIds?: Set<number>;
  highlightIds?: Set<number>;
  focusAnnouncementId?: number | null;
  focusTrigger?: number;
  scrollToLatestTrigger?: number;
  onScrolledDownChange?: (scrolledDown: boolean) => void;
  onScrollActivity?: (deltaY: number) => void;
  onMarkRead?: (id: number) => void;
  themeMode: 'light' | 'dark';
  siteName?: string;
  variant: 'popover' | 'modal';
  maxHeight?: number | string;
}

type FeedEntry =
  | {
      kind: 'announcement';
      key: string;
      id: number;
      timestampMs: number;
      rawTime: string;
      announcement: Announcement;
    }
  | {
      kind: 'team_invite';
      key: string;
      id: number;
      timestampMs: number;
      rawTime: string;
      invite: ConsoleTeamInvite;
    };

const stripHtmlToText = (html: string): string =>
  html
    .replace(/<style[\s\S]*?<\/style>/gi, ' ')
    .replace(/<script[\s\S]*?<\/script>/gi, ' ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/&nbsp;/gi, ' ')
    .replace(/&amp;/gi, '&')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/\s+/g, ' ')
    .trim();

const parseSafeTimestamp = (raw?: string): number => {
  if (!raw) return 0;
  const ts = new Date(raw).getTime();
  return Number.isFinite(ts) ? ts : 0;
};

const getCalendarDayKey = (ts: number): string => {
  if (!ts) return 'unknown';
  const d = new Date(ts);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
};

interface CollapsibleNoticeBodyProps {
  html: string;
  compact: boolean;
  expanded: boolean;
  onToggleExpand: () => void;
  isLight: boolean;
  contentColor: string;
  expandLabel: string;
  collapseLabel: string;
}

const CollapsibleNoticeBody: React.FC<CollapsibleNoticeBodyProps> = ({
  html,
  compact,
  expanded,
  onToggleExpand,
  isLight,
  contentColor,
  expandLabel,
  collapseLabel,
}) => {
  const bodyRef = useRef<HTMLDivElement>(null);
  const [overflows, setOverflows] = useState(false);

  const isExpanded = !compact || expanded;
  const shouldClamp = compact && overflows;

  useEffect(() => {
    if (!compact) return undefined;
    const measure = () => {
      if (!bodyRef.current) return;
      setOverflows(bodyRef.current.scrollHeight > 164);
    };
    const raf = window.requestAnimationFrame(measure);
    const timer = window.setTimeout(measure, 120);
    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(timer);
    };
  }, [html, compact]);

  return (
    <div style={{ position: 'relative' }}>
      <div
        ref={bodyRef}
        className="quill-content console-chat-notice-body"
        dangerouslySetInnerHTML={{ __html: html }}
        style={{
          color: contentColor,
          fontSize: compact ? 13 : 13.5,
          lineHeight: 1.65,
          background: 'transparent',
          padding: 0,
          overflowWrap: 'break-word',
          wordBreak: 'break-word',
          maxHeight: !isExpanded && shouldClamp ? 148 : undefined,
          overflow: !isExpanded && shouldClamp ? 'hidden' : 'visible',
          maskImage:
            !isExpanded && shouldClamp
              ? 'linear-gradient(to bottom, #000 62%, transparent 100%)'
              : undefined,
          WebkitMaskImage:
            !isExpanded && shouldClamp
              ? 'linear-gradient(to bottom, #000 62%, transparent 100%)'
              : undefined,
          transition: 'max-height 0.25s ease',
        }}
      />
      {shouldClamp && (
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onToggleExpand();
          }}
          style={{
            marginTop: isExpanded ? 8 : 4,
            position: 'relative',
            zIndex: 2,
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            padding: '2px 8px',
            borderRadius: 999,
            border: isLight ? '1px solid rgba(0, 0, 0, 0.08)' : '1px solid rgba(255, 255, 255, 0.12)',
            background: isLight ? 'rgba(0, 0, 0, 0.03)' : 'rgba(255, 255, 255, 0.06)',
            color: isLight ? '#374151' : '#d4d4d8',
            fontSize: 11.5,
            fontWeight: 500,
            cursor: 'pointer',
            transition: 'all 0.18s ease',
          }}
        >
          <span>{isExpanded ? collapseLabel : expandLabel}</span>
          {isExpanded ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
        </button>
      )}
    </div>
  );
};

const ConsoleNotificationFeed: React.FC<ConsoleNotificationFeedProps> = ({
  announcements,
  teamInvites = [],
  acceptingInviteId = null,
  onAcceptTeamInvite,
  onDeclineTeamInvite,
  onNavigateTeamInvite,
  unreadIds,
  highlightIds,
  focusAnnouncementId = null,
  focusTrigger = 0,
  scrollToLatestTrigger = 0,
  onScrolledDownChange,
  onScrollActivity,
  onMarkRead,
  themeMode,
  siteName,
  variant,
  maxHeight = 460,
}) => {
  const { t, i18n } = useTranslation();
  const isLight = themeMode === 'light';
  const isCompact = variant === 'popover';
  const scrollRef = useRef<HTMLDivElement>(null);
  const spotlightTimerRef = useRef<number | null>(null);
  const scrolledDownRef = useRef(false);
  const lastScrollTopRef = useRef(0);
  const lastTouchYRef = useRef<number | null>(null);

  const [activePinnedIndex, setActivePinnedIndex] = useState(0);
  const [pinnedDrawerOpen, setPinnedDrawerOpen] = useState(false);
  const [spotlightId, setSpotlightId] = useState<number | null>(null);
  const [expandedIds, setExpandedIds] = useState<Set<number>>(() => new Set());

  const toggleExpandedId = useCallback((noticeId: number) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(noticeId)) {
        next.delete(noticeId);
      } else {
        next.add(noticeId);
      }
      return next;
    });
  }, []);

  useEffect(
    () => () => {
      if (spotlightTimerRef.current) {
        window.clearTimeout(spotlightTimerRef.current);
      }
    },
    [],
  );

  // 1. 置顶栏列表（保持后台配置的置顶优先级顺序）
  const pinnedAnnouncements = useMemo(() => {
    const seen = new Set<number>();
    const result: Announcement[] = [];
    for (const item of announcements) {
      if (item.is_pinned === 1 && !seen.has(item.id)) {
        seen.add(item.id);
        result.push(item);
      }
    }
    return result;
  }, [announcements]);

  const safePinnedIndex =
    activePinnedIndex < pinnedAnnouncements.length ? activePinnedIndex : 0;
  const isPinnedDrawerVisible = pinnedAnnouncements.length > 1 && pinnedDrawerOpen;

  // 2. 聊天时间流列表（严格按展示时间倒序：最新发布的排在最前面，不受置顶干扰）
  const timelineEntries = useMemo<FeedEntry[]>(() => {
    const list: FeedEntry[] = [];
    for (const inv of teamInvites) {
      list.push({
        kind: 'team_invite',
        key: `team-invite-${inv.id}`,
        id: inv.id,
        timestampMs: parseSafeTimestamp(inv.created_at),
        rawTime: inv.created_at,
        invite: inv,
      });
    }
    const seenIds = new Set<number>();
    for (const item of announcements) {
      if (seenIds.has(item.id)) continue;
      seenIds.add(item.id);
      const rawTime = getAnnouncementDisplayTime(item);
      list.push({
        kind: 'announcement',
        key: `notice-${item.id}`,
        id: item.id,
        timestampMs: parseSafeTimestamp(rawTime),
        rawTime,
        announcement: item,
      });
    }
    list.sort((a, b) => {
      if (b.timestampMs !== a.timestampMs) {
        return b.timestampMs - a.timestampMs;
      }
      return b.id - a.id;
    });
    return list;
  }, [announcements, teamInvites]);

  // 定位并高亮指定通知气泡
  const jumpToAnnouncement = useCallback(
    (noticeId: number) => {
      const container = scrollRef.current;
      if (!container) return;

      setExpandedIds((prev) => {
        if (prev.has(noticeId)) return prev;
        const next = new Set(prev);
        next.add(noticeId);
        return next;
      });
      onMarkRead?.(noticeId);

      const pinnedIdx = pinnedAnnouncements.findIndex((p) => p.id === noticeId);
      if (pinnedIdx >= 0) {
        setActivePinnedIndex(pinnedIdx);
      }

      const targetEl = container.querySelector<HTMLElement>(`[data-notice-id="${noticeId}"]`);
      if (targetEl) {
        const containerRect = container.getBoundingClientRect();
        const targetRect = targetEl.getBoundingClientRect();
        const offsetInside = targetRect.top - containerRect.top + container.scrollTop;
        const desiredTop = Math.max(0, offsetInside - 18);
        container.scrollTo({ top: desiredTop, behavior: 'smooth' });
      }

      setSpotlightId(noticeId);
      if (spotlightTimerRef.current) {
        window.clearTimeout(spotlightTimerRef.current);
      }
      spotlightTimerRef.current = window.setTimeout(() => {
        setSpotlightId((curr) => (curr === noticeId ? null : curr));
      }, 2200);
    },
    [onMarkRead, pinnedAnnouncements],
  );

  // 外部传入 focusAnnouncementId 时自动平滑滚动定位
  useEffect(() => {
    if (!focusAnnouncementId) return;
    const timer = window.setTimeout(() => {
      jumpToAnnouncement(focusAnnouncementId);
    }, 90);
    return () => window.clearTimeout(timer);
  }, [focusAnnouncementId, focusTrigger, jumpToAnnouncement]);

  const handleScroll = useCallback(
    (e: React.UIEvent<HTMLDivElement>) => {
      const currTop = e.currentTarget.scrollTop;
      const deltaY = currTop - lastScrollTopRef.current;
      lastScrollTopRef.current = currTop;
      if (deltaY !== 0) {
        onScrollActivity?.(deltaY);
      }

      const next = currTop > 180;
      if (scrolledDownRef.current !== next) {
        scrolledDownRef.current = next;
        onScrolledDownChange?.(next);
      }
    },
    [onScrollActivity, onScrolledDownChange],
  );

  const handleWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (!onScrollActivity || e.deltaY === 0) return;
      const el = e.currentTarget;
      const canScrollDown = e.deltaY > 0 && el.scrollTop + el.clientHeight < el.scrollHeight - 1;
      const canScrollUp = e.deltaY < 0 && el.scrollTop > 1;
      if (!canScrollDown && !canScrollUp) {
        onScrollActivity(e.deltaY * 0.45);
      }
    },
    [onScrollActivity],
  );

  const handleTouchStart = useCallback((e: React.TouchEvent<HTMLDivElement>) => {
    if (e.touches.length > 0) {
      lastTouchYRef.current = e.touches[0].clientY;
    }
  }, []);

  const handleTouchMove = useCallback(
    (e: React.TouchEvent<HTMLDivElement>) => {
      if (!onScrollActivity || e.touches.length === 0) return;
      const currY = e.touches[0].clientY;
      const prevY = lastTouchYRef.current;
      lastTouchYRef.current = currY;
      if (prevY === null) return;
      const deltaY = prevY - currY;
      if (deltaY === 0) return;
      const el = e.currentTarget;
      const canScrollDown = deltaY > 0 && el.scrollTop + el.clientHeight < el.scrollHeight - 1;
      const canScrollUp = deltaY < 0 && el.scrollTop > 1;
      if (!canScrollDown && !canScrollUp) {
        onScrollActivity(deltaY * 0.5);
      }
    },
    [onScrollActivity],
  );

  useEffect(() => {
    if (!scrollToLatestTrigger) return;
    scrollRef.current?.scrollTo({ top: 0, behavior: 'smooth' });
  }, [scrollToLatestTrigger]);

  const localeStr = toDisplayLocale(i18n.language);

  const formatChatTime = useCallback(
    (ts: number): string => {
      if (!ts) return '';
      const now = new Date();
      const diffSec = Math.floor((now.getTime() - ts) / 1000);
      if (diffSec >= 0 && diffSec < 60) {
        return t('header.time_just_now', '刚刚');
      }
      if (diffSec >= 60 && diffSec < 3600) {
        return t('header.time_minutes_ago', {
          count: Math.max(1, Math.floor(diffSec / 60)),
          defaultValue: `${Math.max(1, Math.floor(diffSec / 60))} 分钟前`,
        });
      }
      const d = new Date(ts);
      const todayKey = getCalendarDayKey(now.getTime());
      const yesterdayDate = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
      const yesterdayKey = getCalendarDayKey(yesterdayDate.getTime());
      const itemKey = getCalendarDayKey(ts);
      const hm = d.toLocaleTimeString(localeStr, { hour: '2-digit', minute: '2-digit' });

      if (itemKey === todayKey) {
        return hm;
      }
      if (itemKey === yesterdayKey) {
        return `${t('header.date_yesterday', '昨天')} ${hm}`;
      }
      if (d.getFullYear() === now.getFullYear()) {
        const md = d.toLocaleDateString(localeStr, { month: '2-digit', day: '2-digit' });
        return `${md} ${hm}`;
      }
      return d.toLocaleDateString(localeStr, {
        year: 'numeric',
        month: '2-digit',
        day: '2-digit',
      });
    },
    [localeStr, t],
  );

  const formatDateGroupLabel = useCallback(
    (ts: number): string => {
      if (!ts) return '';
      const now = new Date();
      const todayKey = getCalendarDayKey(now.getTime());
      const yesterdayDate = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
      const yesterdayKey = getCalendarDayKey(yesterdayDate.getTime());
      const itemKey = getCalendarDayKey(ts);

      if (itemKey === todayKey) return t('header.date_today', '今天');
      if (itemKey === yesterdayKey) return t('header.date_yesterday', '昨天');

      const d = new Date(ts);
      if (d.getFullYear() === now.getFullYear()) {
        return d.toLocaleDateString(localeStr, { month: 'short', day: 'numeric' });
      }
      return d.toLocaleDateString(localeStr, { year: 'numeric', month: 'short', day: 'numeric' });
    },
    [localeStr, t],
  );

  // 配色系统（严格遵循全站 shadcn / zinc 黑白灰半透明毛玻璃规范）
  const palette = {
    pinnedBarBg: isLight ? 'rgba(24, 24, 27, 0.035)' : 'rgba(255, 255, 255, 0.042)',
    pinnedBarHoverBg: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(255, 255, 255, 0.072)',
    pinnedBorder: isLight ? 'rgba(24, 24, 27, 0.07)' : 'rgba(255, 255, 255, 0.08)',
    bubbleBg: isLight ? 'rgba(24, 24, 27, 0.028)' : 'rgba(255, 255, 255, 0.044)',
    bubbleHoverBg: isLight ? 'rgba(24, 24, 27, 0.052)' : 'rgba(255, 255, 255, 0.068)',
    bubbleBorder: isLight ? 'rgba(24, 24, 27, 0.08)' : 'rgba(255, 255, 255, 0.085)',
    spotlightBg: isLight ? 'rgba(24, 24, 27, 0.065)' : 'rgba(255, 255, 255, 0.095)',
    spotlightBorder: isLight ? 'rgba(24, 24, 27, 0.28)' : 'rgba(255, 255, 255, 0.34)',
    title: isLight ? '#18181b' : '#f4f4f5',
    sender: isLight ? '#52525b' : 'rgba(255, 255, 255, 0.62)',
    content: isLight ? '#3f3f46' : 'rgba(255, 255, 255, 0.78)',
    sub: isLight ? '#71717a' : 'rgba(255, 255, 255, 0.45)',
    datePillBg: isLight ? 'rgba(24, 24, 27, 0.045)' : 'rgba(255, 255, 255, 0.06)',
    datePillBorder: isLight ? 'rgba(24, 24, 27, 0.08)' : 'rgba(255, 255, 255, 0.09)',
    datePillText: isLight ? '#52525b' : 'rgba(255, 255, 255, 0.56)',
    milestoneDot: isLight ? 'rgba(24, 24, 27, 0.36)' : 'rgba(255, 255, 255, 0.42)',
    nodeActiveOuterBorder: isLight ? 'rgba(24, 24, 27, 0.28)' : 'rgba(255, 255, 255, 0.34)',
    nodeActiveOuterBg: isLight ? 'rgba(24, 24, 27, 0.05)' : 'rgba(255, 255, 255, 0.07)',
    nodeActiveCore: isLight ? '#18181b' : '#fafafa',
    nodeMutedBorder: isLight ? 'rgba(24, 24, 27, 0.26)' : 'rgba(255, 255, 255, 0.28)',
    accentBar: isLight ? '#18181b' : '#fafafa',
    accentBarMuted: isLight ? 'rgba(24, 24, 27, 0.18)' : 'rgba(255, 255, 255, 0.2)',
  };
  const verticalDotBg = `url("data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="4" height="6" viewBox="0 0 4 6"><circle cx="2" cy="3" r="1" fill="${
      isLight ? '#18181b' : '#ffffff'
    }" fill-opacity="${isLight ? '0.3' : '0.36'}"/></svg>`,
  )}")`;

  const activePinned = pinnedAnnouncements[safePinnedIndex] || pinnedAnnouncements[0] || null;
  const channelSenderLabel = siteName?.trim() || t('header.official_channel', '系统通知');

  if (timelineEntries.length === 0) {
    return (
      <div
        style={{
          padding: isCompact ? '56px 24px' : '68px 24px',
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'center',
          justifyContent: 'center',
          textAlign: 'center',
        }}
      >
        <div
          style={{
            width: 56,
            height: 56,
            borderRadius: 18,
            background: isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.06)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            marginBottom: 16,
            color: isLight ? '#9ca3af' : 'rgba(255, 255, 255, 0.32)',
          }}
        >
          <Bell size={26} />
        </div>
        <div style={{ color: palette.title, fontSize: 15, fontWeight: 600, marginBottom: 6 }}>
          {t('header.no_notifications', '你的通知将出现在这里')}
        </div>
        <div style={{ color: palette.sub, fontSize: 13, lineHeight: 1.6, maxWidth: 260 }}>
          {t('header.no_notifications_desc', '平台重要公告及更新内容将在这里展示，即可第一时间收到通知。')}
        </div>
      </div>
    );
  }

  return (
    <div style={{ position: 'relative', display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      <style>{`
        .console-notice-feed-scroll::-webkit-scrollbar {
          width: 5px;
        }
        .console-notice-feed-scroll::-webkit-scrollbar-track {
          background: transparent;
        }
        .console-notice-feed-scroll::-webkit-scrollbar-thumb {
          background: ${isLight ? 'rgba(0, 0, 0, 0.14)' : 'rgba(255, 255, 255, 0.16)'};
          border-radius: 9999px;
        }
        .console-notice-feed-scroll::-webkit-scrollbar-thumb:hover {
          background: ${isLight ? 'rgba(0, 0, 0, 0.24)' : 'rgba(255, 255, 255, 0.28)'};
        }
        .console-chat-notice-body p {
          margin: 0 0 0.45em 0;
        }
        .console-chat-notice-body p:last-child {
          margin-bottom: 0;
        }
        .console-chat-notice-body img {
          max-width: 100%;
          height: auto;
          border-radius: 8px;
          margin: 6px 0;
        }
        .console-chat-notice-body a {
          color: ${isLight ? '#18181b' : '#f4f4f5'};
          text-decoration: underline;
          text-underline-offset: 2px;
        }
        @keyframes consoleNoticeSpotlightPulse {
          0% {
            transform: translate3d(0, 0, 0) scale(1);
          }
          28% {
            transform: translate3d(0, -1px, 0) scale(1.008);
          }
          100% {
            transform: translate3d(0, 0, 0) scale(1);
          }
        }
        .console-chat-bubble-spotlight {
          animation: consoleNoticeSpotlightPulse 0.55s cubic-bezier(0.16, 1, 0.3, 1);
        }
      `}</style>

      {/* 顶部吸顶置顶栏（仿 IM 频道置顶条：点击快速滚动定位至对应消息气泡） */}
      {activePinned && (
        <div
          style={{
            flexShrink: 0,
            borderBottom: `1px solid ${palette.pinnedBorder}`,
            background: palette.pinnedBarBg,
            transition: 'background 0.2s ease',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 10,
              padding: isCompact ? '9px 14px' : '10px 20px',
            }}
          >
            {/* 左侧分段进度竖条 */}
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: 2,
                height: 30,
                width: 3,
                flexShrink: 0,
              }}
            >
              {pinnedAnnouncements.map((p, idx) => (
                <span
                  key={p.id}
                  style={{
                    flex: 1,
                    minHeight: 4,
                    borderRadius: 999,
                    background: idx === safePinnedIndex ? palette.accentBar : palette.accentBarMuted,
                    transition: 'background 0.2s ease',
                  }}
                />
              ))}
            </div>

            {/* 点击置顶主区域：定位到当前置顶内容，多条时再次点击自动轮换定位下一条 */}
            <button
              type="button"
              onClick={() => {
                const target = activePinned;
                jumpToAnnouncement(target.id);
                if (pinnedAnnouncements.length > 1) {
                  const nextIdx = (safePinnedIndex + 1) % pinnedAnnouncements.length;
                  setActivePinnedIndex(nextIdx);
                }
              }}
              title={t('header.jump_to_content', '查看详细')}
              style={{
                flex: 1,
                minWidth: 0,
                display: 'flex',
                flexDirection: 'column',
                gap: 1,
                padding: '2px 6px',
                margin: '-2px -6px',
                border: 'none',
                borderRadius: 8,
                background: 'transparent',
                textAlign: 'left',
                cursor: 'pointer',
                transition: 'background 0.18s ease',
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.background = palette.pinnedBarHoverBg;
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.background = 'transparent';
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                <Pin
                  size={12}
                  style={{
                    flexShrink: 0,
                    color: palette.title,
                    transform: 'rotate(35deg)',
                  }}
                />
                <span
                  style={{
                    fontSize: 11.5,
                    fontWeight: 600,
                    color: palette.title,
                    flexShrink: 0,
                  }}
                >
                  {t('header.pinned_bar_label', '置顶通知')}
                  {pinnedAnnouncements.length > 1
                    ? ` #${safePinnedIndex + 1}`
                    : ''}
                </span>
                <span
                  style={{
                    fontSize: 12.5,
                    fontWeight: 600,
                    color: palette.title,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    minWidth: 0,
                  }}
                >
                  {getAnnouncementLabel(activePinned.title)}
                </span>
              </div>
              <div
                style={{
                  fontSize: 12,
                  color: palette.sub,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  lineHeight: 1.35,
                }}
              >
                {stripHtmlToText(getAnnouncementLabel(activePinned.content)) ||
                  t('header.jump_to_content', '查看详细')}
              </div>
            </button>

            {/* 多条置顶展开按钮 / 单条快捷定位提示 */}
            {pinnedAnnouncements.length > 1 ? (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  setPinnedDrawerOpen((prev) => !prev);
                }}
                style={{
                  flexShrink: 0,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 4,
                  height: 26,
                  padding: '0 9px',
                  borderRadius: 999,
                  border: `1px solid ${palette.pinnedBorder}`,
                  background: isLight ? 'rgba(255, 255, 255, 0.7)' : 'rgba(255, 255, 255, 0.06)',
                  color: palette.sender,
                  fontSize: 11.5,
                  fontWeight: 500,
                  cursor: 'pointer',
                  transition: 'all 0.18s ease',
                }}
              >
                <span>
                  {t('header.pinned_all_count', {
                    count: pinnedAnnouncements.length,
                    defaultValue: `共 ${pinnedAnnouncements.length} 条置顶`,
                  })}
                </span>
                {isPinnedDrawerVisible ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
              </button>
            ) : (
              <button
                type="button"
                onClick={() => jumpToAnnouncement(activePinned.id)}
                style={{
                  flexShrink: 0,
                  height: 25,
                  padding: '0 9px',
                  borderRadius: 999,
                  border: `1px solid ${palette.pinnedBorder}`,
                  background: isLight ? 'rgba(255, 255, 255, 0.7)' : 'rgba(255, 255, 255, 0.06)',
                  color: palette.sender,
                  fontSize: 11.5,
                  fontWeight: 500,
                  cursor: 'pointer',
                  transition: 'all 0.18s ease',
                }}
              >
                {t('header.jump_to_content', '查看详细')}
              </button>
            )}
          </div>

          {/* 多条置顶展开面板：直接点选任意置顶项快速跳转 */}
          {isPinnedDrawerVisible && (
            <div
              style={{
                padding: isCompact ? '2px 12px 10px' : '2px 18px 10px',
                display: 'flex',
                flexDirection: 'column',
                gap: 4,
                maxHeight: 156,
                overflowY: 'auto',
              }}
              className="console-notice-feed-scroll"
            >
              {pinnedAnnouncements.map((item, idx) => {
                const selected = idx === safePinnedIndex;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      setActivePinnedIndex(idx);
                      setPinnedDrawerOpen(false);
                      jumpToAnnouncement(item.id);
                    }}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 10,
                      width: '100%',
                      padding: '6px 10px',
                      borderRadius: 8,
                      border: 'none',
                      background: selected
                        ? isLight
                          ? 'rgba(0, 0, 0, 0.055)'
                          : 'rgba(255, 255, 255, 0.09)'
                        : 'transparent',
                      color: selected ? palette.title : palette.content,
                      fontSize: 12.5,
                      fontWeight: selected ? 600 : 400,
                      textAlign: 'left',
                      cursor: 'pointer',
                      transition: 'background 0.15s ease',
                    }}
                    onMouseEnter={(e) => {
                      if (!selected) {
                        e.currentTarget.style.background = isLight
                          ? 'rgba(0, 0, 0, 0.03)'
                          : 'rgba(255, 255, 255, 0.045)';
                      }
                    }}
                    onMouseLeave={(e) => {
                      if (!selected) {
                        e.currentTarget.style.background = 'transparent';
                      }
                    }}
                  >
                    <span
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: 6,
                        minWidth: 0,
                        flex: 1,
                      }}
                    >
                      <Pin size={11} style={{ flexShrink: 0, opacity: 0.72 }} />
                      <span
                        style={{
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {getAnnouncementLabel(item.title)}
                      </span>
                    </span>
                    <span style={{ flexShrink: 0, fontSize: 11, color: palette.sub }}>
                      {formatChatTime(parseSafeTimestamp(getAnnouncementDisplayTime(item)))}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* 纵向虚线时间轴通知流（最新通知始终在最顶部，按日期分组串联展示） */}
      <div
        ref={scrollRef}
        onScroll={handleScroll}
        onWheel={handleWheel}
        onTouchStart={handleTouchStart}
        onTouchMove={handleTouchMove}
        className="console-notice-feed-scroll"
        style={{
          maxHeight,
          overflowY: 'auto',
          padding: isCompact ? '12px 14px 16px' : '14px 20px 20px',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {timelineEntries.map((entry, idx) => {
          const isFirst = idx === 0;
          const isLast = idx === timelineEntries.length - 1;
          const prevEntry = idx > 0 ? timelineEntries[idx - 1] : null;
          const currDayKey = getCalendarDayKey(entry.timestampMs);
          const prevDayKey = prevEntry ? getCalendarDayKey(prevEntry.timestampMs) : '';
          const showDateHeader = isFirst || currDayKey !== prevDayKey;
          const dateLabel = formatDateGroupLabel(entry.timestampMs);
          const railAxisLeft = 7;
          const nodeTopPx = 19;

          const renderDateDivider = () => {
            if (!showDateHeader || !dateLabel) return null;
            const dateNodeY = isFirst ? 10 : 19;
            return (
              <div style={{ display: 'flex', alignItems: 'stretch' }}>
                <div
                  style={{
                    width: 22,
                    position: 'relative',
                    flexShrink: 0,
                  }}
                >
                  {!isFirst && (
                    <span
                      style={{
                        position: 'absolute',
                        top: 0,
                        height: 12,
                        left: railAxisLeft,
                        width: 4,
                        transform: 'translateX(-50%)',
                        backgroundImage: verticalDotBg,
                        backgroundSize: '4px 6px',
                        backgroundRepeat: 'no-repeat repeat',
                        backgroundPosition: 'center top',
                      }}
                    />
                  )}
                  <span
                    style={{
                      position: 'absolute',
                      top: dateNodeY,
                      left: railAxisLeft,
                      width: 8,
                      height: 8,
                      borderRadius: '50%',
                      background: palette.milestoneDot,
                      transform: 'translate(-50%, -50%)',
                    }}
                  />
                  <span
                    style={{
                      position: 'absolute',
                      top: dateNodeY + 7,
                      bottom: 0,
                      left: railAxisLeft,
                      width: 4,
                      transform: 'translateX(-50%)',
                      backgroundImage: verticalDotBg,
                      backgroundSize: '4px 6px',
                      backgroundRepeat: 'no-repeat repeat',
                      backgroundPosition: 'center top',
                    }}
                  />
                </div>
                <div
                  style={{
                    flex: 1,
                    display: 'flex',
                    alignItems: 'center',
                    padding: isFirst ? '0 0 9px' : '9px 0 9px',
                  }}
                >
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      height: 20,
                      padding: '0 8px',
                      borderRadius: 6,
                      background: palette.datePillBg,
                      border: `1px solid ${palette.datePillBorder}`,
                      color: palette.datePillText,
                      fontSize: 11,
                      fontWeight: 500,
                      letterSpacing: '0.01em',
                      userSelect: 'none',
                    }}
                  >
                    {dateLabel}
                  </span>
                </div>
              </div>
            );
          };

          const renderTimelineRail = (isActiveNode: boolean) => {
            const hasUpperLine = !isFirst || Boolean(showDateHeader && dateLabel);
            return (
              <div
                style={{
                  width: 22,
                  position: 'relative',
                  flexShrink: 0,
                }}
              >
                {hasUpperLine && (
                  <span
                    style={{
                      position: 'absolute',
                      top: 0,
                      height: 12,
                      left: railAxisLeft,
                      width: 4,
                      transform: 'translateX(-50%)',
                      backgroundImage: verticalDotBg,
                      backgroundSize: '4px 6px',
                      backgroundRepeat: 'no-repeat repeat',
                      backgroundPosition: 'center top',
                    }}
                  />
                )}
                {!isLast ? (
                  <span
                    style={{
                      position: 'absolute',
                      top: nodeTopPx + 7,
                      bottom: 0,
                      left: railAxisLeft,
                      width: 4,
                      transform: 'translateX(-50%)',
                      backgroundImage: verticalDotBg,
                      backgroundSize: '4px 6px',
                      backgroundRepeat: 'no-repeat space',
                      backgroundPosition: 'center top',
                    }}
                  />
                ) : (
                  <span
                    style={{
                      position: 'absolute',
                      top: nodeTopPx + 7,
                      height: 24,
                      left: railAxisLeft,
                      width: 4,
                      transform: 'translateX(-50%)',
                      backgroundImage: verticalDotBg,
                      backgroundSize: '4px 6px',
                      backgroundRepeat: 'no-repeat repeat',
                      backgroundPosition: 'center top',
                      maskImage: 'linear-gradient(to bottom, rgba(0,0,0,0.9) 0%, transparent 100%)',
                      WebkitMaskImage:
                        'linear-gradient(to bottom, rgba(0,0,0,0.9) 0%, transparent 100%)',
                    }}
                  />
                )}

                {/* 节点圆环（透明呼吸留白，不遮挡毛玻璃底色） */}
                {isActiveNode ? (
                  <span
                    style={{
                      position: 'absolute',
                      top: nodeTopPx,
                      left: railAxisLeft,
                      transform: 'translate(-50%, -50%)',
                      zIndex: 1,
                      width: 11,
                      height: 11,
                      borderRadius: '50%',
                      border: `1px solid ${palette.nodeActiveOuterBorder}`,
                      background: palette.nodeActiveOuterBg,
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                    }}
                  >
                    <span
                      style={{
                        width: 4.5,
                        height: 4.5,
                        borderRadius: '50%',
                        background: palette.nodeActiveCore,
                      }}
                    />
                  </span>
                ) : (
                  <span
                    style={{
                      position: 'absolute',
                      top: nodeTopPx,
                      left: railAxisLeft,
                      transform: 'translate(-50%, -50%)',
                      zIndex: 1,
                      width: 7,
                      height: 7,
                      borderRadius: '50%',
                      border: `1.25px solid ${palette.nodeMutedBorder}`,
                      background: 'transparent',
                    }}
                  />
                )}
              </div>
            );
          };

          if (entry.kind === 'team_invite') {
            const inv = entry.invite;
            return (
              <React.Fragment key={entry.key}>
                {renderDateDivider()}

                <div style={{ display: 'flex', alignItems: 'stretch' }}>
                  {renderTimelineRail(true)}

                  <div style={{ flex: 1, minWidth: 0, paddingBottom: isLast ? 0 : 12 }}>
                    <div
                      onClick={() => onNavigateTeamInvite?.(inv)}
                      style={{
                        background: palette.bubbleBg,
                        border: `1px solid ${palette.bubbleBorder}`,
                        borderRadius: 12,
                        padding: isCompact ? '11px 13px' : '13px 16px',
                        cursor: onNavigateTeamInvite ? 'pointer' : 'default',
                        transition: 'background 0.2s ease, border-color 0.2s ease',
                      }}
                      onMouseEnter={(e) => {
                        e.currentTarget.style.background = palette.bubbleHoverBg;
                      }}
                      onMouseLeave={(e) => {
                        e.currentTarget.style.background = palette.bubbleBg;
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          marginBottom: 6,
                        }}
                      >
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                          <span
                            style={{
                              ...softAccent(isLight ? 'light' : 'dark'),
                              fontSize: 11,
                              fontWeight: 500,
                              padding: '1px 6px',
                              borderRadius: 5,
                              flexShrink: 0,
                            }}
                          >
                            {inv.kind === 'join_request'
                              ? t('header.team_join_request_badge', '入团申请')
                              : t('header.team_invite_badge', '团队邀请')}
                          </span>
                        </div>
                        <span style={{ fontSize: 11.5, color: palette.sub, flexShrink: 0 }}>
                          {formatChatTime(entry.timestampMs)}
                        </span>
                      </div>

                      <div
                        style={{
                          color: palette.title,
                          fontSize: isCompact ? 14 : 14.5,
                          fontWeight: 600,
                          lineHeight: 1.45,
                          marginBottom: 6,
                        }}
                      >
                        {inv.kind === 'join_request'
                          ? t('header.team_join_request_title', '{{name}}{{uidPart}} 申请加入「{{team}}」', {
                              name: inv.inviter_name,
                              uidPart: inv.applicant_uid ? ` (UID: ${inv.applicant_uid})` : '',
                              team: inv.team_name,
                            })
                          : t('header.team_invite_title', {
                              inviter: inv.inviter_name,
                              team: inv.team_name,
                              defaultValue: `${inv.inviter_name} 邀请你加入「${inv.team_name}」`,
                            })}
                      </div>

                      <div style={{ color: palette.content, fontSize: 12.5, lineHeight: 1.55, marginBottom: 10 }}>
                        {inv.kind === 'join_request'
                          ? t('header.team_join_request_desc', '该用户通过团队邀请码提交了加入申请，请确认是否同意加入。')
                          : t('header.team_invite_desc', '进入后或直接点击下方按钮确认即可加入该团队协作空间。')}
                      </div>

                      <div
                        style={{ display: 'flex', alignItems: 'center', justifyContent: 'flex-end', gap: 8 }}
                        onClick={(e) => e.stopPropagation()}
                      >
                        {onDeclineTeamInvite && (
                          <Button
                            size="small"
                            style={{ borderRadius: 999 }}
                            onClick={() => onDeclineTeamInvite(inv.id)}
                          >
                            {t('header.reject', '拒绝')}
                          </Button>
                        )}
                        {onAcceptTeamInvite && (
                          <Button
                            type="primary"
                            size="small"
                            style={{ borderRadius: 999 }}
                            loading={acceptingInviteId === inv.id}
                            onClick={() => onAcceptTeamInvite(inv)}
                          >
                            {inv.kind === 'join_request' ? t('header.approve', '同意') : t('header.accept_join', '同意加入')}
                          </Button>
                        )}
                      </div>
                    </div>
                  </div>
                </div>
              </React.Fragment>
            );
          }

          const item = entry.announcement;
          const isUnread = unreadIds ? unreadIds.has(item.id) : false;
          const isHighlighted = highlightIds ? highlightIds.has(item.id) : false;
          const isSpotlight = spotlightId === item.id;
          const isLatestItem = isFirst;
          const showNewBadge = isUnread || isHighlighted;
          const isActiveNode = isFirst || isUnread || isSpotlight;

          return (
            <React.Fragment key={entry.key}>
              {renderDateDivider()}

              <div
                data-notice-id={item.id}
                onClick={() => onMarkRead?.(item.id)}
                style={{
                  display: 'flex',
                  alignItems: 'stretch',
                }}
              >
                {renderTimelineRail(isActiveNode)}

                {/* 右侧通知气泡卡片 */}
                <div style={{ flex: 1, minWidth: 0, paddingBottom: isLast ? 0 : 12 }}>
                  <div
                    className={isSpotlight ? 'console-chat-bubble-spotlight' : undefined}
                    style={{
                      background: isSpotlight ? palette.spotlightBg : palette.bubbleBg,
                      border: `1px solid ${isSpotlight ? palette.spotlightBorder : palette.bubbleBorder}`,
                      boxShadow: isSpotlight
                        ? isLight
                          ? '0 0 0 3px rgba(24, 24, 27, 0.06)'
                          : '0 0 0 3px rgba(255, 255, 255, 0.09)'
                        : 'none',
                      borderRadius: 12,
                      padding: isCompact ? '11px 13px' : '13px 16px',
                      transition:
                        'background 0.25s ease, border-color 0.25s ease, box-shadow 0.25s ease',
                    }}
                    onMouseEnter={(e) => {
                      if (!isSpotlight) {
                        e.currentTarget.style.background = palette.bubbleHoverBg;
                      }
                    }}
                    onMouseLeave={(e) => {
                      if (!isSpotlight) {
                        e.currentTarget.style.background = palette.bubbleBg;
                      }
                    }}
                  >
                    {/* 气泡顶部信息栏：频道名称 + 黑白灰标签 + 聊天时间戳 */}
                    <div
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        marginBottom: 6,
                      }}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: 6,
                          minWidth: 0,
                          flexWrap: 'wrap',
                        }}
                      >
                        <span
                          style={{
                            fontSize: 12,
                            fontWeight: 600,
                            color: palette.sender,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                            maxWidth: 150,
                          }}
                        >
                          {channelSenderLabel}
                        </span>

                        {item.is_pinned === 1 && (
                          <span
                            style={{
                              ...softAccent(isLight ? 'light' : 'dark'),
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 3,
                              fontSize: 10.5,
                              fontWeight: 500,
                              padding: '1px 6px',
                              borderRadius: 5,
                              flexShrink: 0,
                            }}
                          >
                            <Pin size={10} style={{ transform: 'rotate(35deg)' }} />
                            {t('common.pinned', '置顶')}
                          </span>
                        )}

                        {(showNewBadge || isLatestItem) && (
                          <span
                            style={{
                              ...softAccent(isLight ? 'light' : 'dark'),
                              display: 'inline-flex',
                              alignItems: 'center',
                              fontSize: 10.5,
                              fontWeight: 500,
                              padding: '1px 6px',
                              borderRadius: 5,
                              flexShrink: 0,
                            }}
                          >
                            {t('header.badge_new', '最新')}
                          </span>
                        )}
                      </div>

                      <span
                        style={{
                          fontSize: 11.5,
                          color: palette.sub,
                          flexShrink: 0,
                          fontVariantNumeric: 'tabular-nums',
                        }}
                        title={
                          entry.timestampMs
                            ? new Date(entry.timestampMs).toLocaleString(localeStr)
                            : undefined
                        }
                      >
                        {formatChatTime(entry.timestampMs)}
                      </span>
                    </div>

                    {/* 消息标题 */}
                    <div
                      style={{
                        color: palette.title,
                        fontSize: isCompact ? 14 : 15,
                        fontWeight: 600,
                        lineHeight: 1.45,
                        marginBottom: 6,
                        wordBreak: 'break-word',
                      }}
                    >
                      {getAnnouncementLabel(item.title)}
                    </div>

                    {/* 消息富文本正文 */}
                    <CollapsibleNoticeBody
                      html={getAnnouncementLabel(item.content)}
                      compact={isCompact}
                      expanded={expandedIds.has(item.id)}
                      onToggleExpand={() => toggleExpandedId(item.id)}
                      isLight={isLight}
                      contentColor={palette.content}
                      expandLabel={t('header.expand_content', '展开全文')}
                      collapseLabel={t('header.collapse_content', '收起')}
                    />
                  </div>
                </div>
              </div>
            </React.Fragment>
          );
        })}
      </div>
    </div>
  );
};

export default ConsoleNotificationFeed;
