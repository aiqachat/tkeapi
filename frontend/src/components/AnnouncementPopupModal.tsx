/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Modal } from 'antd';
import { ArrowUp, Bell, Check, CheckCheck, X } from 'lucide-react';
import type { Announcement } from '../types';
import ConsoleNotificationFeed, { type ConsoleTeamInvite } from './ConsoleNotificationFeed';

interface AnnouncementPopupModalProps {
  announcements: Announcement[];
  dismissNoticeIds?: number[];
  teamInvites?: ConsoleTeamInvite[];
  acceptingInviteId?: number | null;
  onAcceptTeamInvite?: (inv: ConsoleTeamInvite) => void;
  onDeclineTeamInvite?: (inviteId: number) => void;
  onNavigateTeamInvite?: (inv: ConsoleTeamInvite) => void;
  unreadIds?: Set<number>;
  onMarkRead?: (id: number) => void;
  onMarkAllRead?: () => void;
  browseMode?: boolean;
  focusAnnouncementId?: number | null;
  focusTrigger?: number;
  siteName?: string;
  open: boolean;
  onClose: (dontShowToday: boolean, noticeIds: number[]) => void;
  themeMode: 'light' | 'dark';
}

const AnnouncementPopupModal: React.FC<AnnouncementPopupModalProps> = ({
  announcements,
  dismissNoticeIds,
  teamInvites = [],
  acceptingInviteId = null,
  onAcceptTeamInvite,
  onDeclineTeamInvite,
  onNavigateTeamInvite,
  unreadIds,
  onMarkRead,
  onMarkAllRead,
  browseMode = false,
  focusAnnouncementId = null,
  focusTrigger = 0,
  siteName,
  open,
  onClose,
  themeMode,
}) => {
  const { t } = useTranslation();
  const [dontShowToday, setDontShowToday] = useState(false);
  const [showBackToLatest, setShowBackToLatest] = useState(false);
  const [scrollLatestTrigger, setScrollLatestTrigger] = useState(0);

  const bellIconRef = useRef<HTMLSpanElement>(null);
  const bellPhysicsRef = useRef<{
    angle: number;
    vel: number;
    rafId: number | null;
    lastTs: number;
    lastImpulseTs: number;
  }>({
    angle: 0,
    vel: 0,
    rafId: null,
    lastTs: 0,
    lastImpulseTs: 0,
  });

  const resetBellSwing = useCallback(() => {
    const p = bellPhysicsRef.current;
    if (p.rafId !== null) {
      window.cancelAnimationFrame(p.rafId);
      p.rafId = null;
    }
    p.angle = 0;
    p.vel = 0;
    p.lastTs = 0;
    if (bellIconRef.current) {
      bellIconRef.current.style.transform = 'rotate(0deg)';
    }
  }, []);

  useEffect(() => () => resetBellSwing(), [resetBellSwing]);

  const triggerBellSwing = useCallback((deltaY: number, directTouch = false) => {
    const absDelta = Math.abs(deltaY);
    if (!directTouch && absDelta < 0.6) return;

    const now = performance.now();
    const p = bellPhysicsRef.current;
    if (!directTouch && now - p.lastImpulseTs < 34) return;
    p.lastImpulseTs = now;

    // 悬吊小铃铛阻尼单摆：以顶部挂环为支点轻摆，停止滑动后随阻尼余振缓慢停稳
    const STIFFNESS = 0.058;
    const DAMPING = 0.938;
    const currentAmp = Math.sqrt(p.angle * p.angle + (p.vel * p.vel) / STIFFNESS);
    const targetAmp = directTouch
      ? Math.min(18, Math.max(currentAmp + 5, 13.5))
      : Math.min(18.5, 4.2 + absDelta * 0.58);

    if (currentAmp < 1.2) {
      const dir = deltaY >= 0 ? 1 : -1;
      p.vel = dir * targetAmp * Math.sqrt(STIFFNESS);
    } else if (currentAmp < targetAmp) {
      const swingDir =
        Math.abs(p.vel) > 0.08
          ? Math.sign(p.vel)
          : -Math.sign(p.angle || (deltaY >= 0 ? -1 : 1));
      const desiredVelMag = Math.sqrt(
        Math.max(0, targetAmp * targetAmp - p.angle * p.angle) * STIFFNESS,
      );
      const boost = Math.min(1.4, Math.max(0.24, (desiredVelMag - Math.abs(p.vel)) * 0.6));
      if (boost > 0) {
        p.vel = Math.max(-4.6, Math.min(4.6, p.vel + swingDir * boost));
      }
    }

    if (p.rafId === null) {
      p.lastTs = 0;
      const step = (ts: number) => {
        const dt = p.lastTs ? Math.min(2, Math.max(0.1, (ts - p.lastTs) / 16.667)) : 1;
        p.lastTs = ts;

        p.vel = (p.vel - STIFFNESS * p.angle * dt) * Math.pow(DAMPING, dt);
        p.angle = Math.max(-21, Math.min(21, p.angle + p.vel * dt));

        if (Math.abs(p.angle) < 0.06 && Math.abs(p.vel) < 0.04) {
          p.angle = 0;
          p.vel = 0;
          p.rafId = null;
          p.lastTs = 0;
          if (bellIconRef.current) {
            bellIconRef.current.style.transform = 'rotate(0deg)';
          }
          return;
        }

        if (bellIconRef.current) {
          bellIconRef.current.style.transform = `rotate(${p.angle.toFixed(2)}deg)`;
        }
        p.rafId = window.requestAnimationFrame(step);
      };
      p.rafId = window.requestAnimationFrame(step);
    }
  }, []);

  const isLight = themeMode === 'light';

  const tc = {
    text: isLight ? '#111827' : '#f4f4f5',
    textSub: isLight ? '#6b7280' : 'rgba(255, 255, 255, 0.48)',
    btnBg: isLight ? 'rgba(0, 0, 0, 0.035)' : 'rgba(255, 255, 255, 0.05)',
    btnHoverBg: isLight ? 'rgba(0, 0, 0, 0.07)' : 'rgba(255, 255, 255, 0.1)',
    btnBorder: isLight ? 'rgba(0, 0, 0, 0.09)' : 'rgba(255, 255, 255, 0.12)',
    btnText: isLight ? '#374151' : '#e5e5e5',
    primaryBg: isLight ? '#18181b' : '#fafafa',
    primaryText: isLight ? '#fafafa' : '#18181b',
    separator: isLight ? '1px solid rgba(0, 0, 0, 0.06)' : '1px solid rgba(255, 255, 255, 0.08)',
  };

  const effectiveDismissIds = useMemo(
    () =>
      dismissNoticeIds && dismissNoticeIds.length > 0
        ? dismissNoticeIds
        : announcements.map((a) => a.id),
    [announcements, dismissNoticeIds],
  );

  const highlightSet = useMemo(
    () => (!browseMode && dismissNoticeIds?.length ? new Set(dismissNoticeIds) : undefined),
    [browseMode, dismissNoticeIds],
  );

  const handleClose = useCallback(() => {
    const shouldDismissToday = !browseMode && dontShowToday;
    resetBellSwing();
    setDontShowToday(false);
    setShowBackToLatest(false);
    onClose(shouldDismissToday, effectiveDismissIds);
  }, [browseMode, dontShowToday, effectiveDismissIds, onClose, resetBellSwing]);

  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        handleClose();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [open, handleClose]);

  if (!announcements.length && !teamInvites.length) return null;

  const totalCount = announcements.length + teamInvites.length;
  const unreadTotal = (unreadIds?.size ?? 0) + teamInvites.length;

  return (
    <>
      <style>{`
        .custom-premium-announcement-modal-root .console-notice-glass-modal.ant-modal {
          top: 0 !important;
        }
        @keyframes announcement-check-pop {
          0% {
            transform: scale(0.85);
          }
          60% {
            transform: scale(1.15);
          }
          100% {
            transform: scale(1);
          }
        }
        .announcement-check-active {
          animation: announcement-check-pop 0.22s cubic-bezier(0.16, 1, 0.3, 1) forwards;
        }
      `}</style>

      <Modal
        open={open}
        onCancel={handleClose}
        footer={null}
        closable={false}
        focusable={{ trap: false }}
        maskClosable
        centered
        width="min(640px, 94vw)"
        className="custom-premium-announcement-modal console-notice-glass-modal"
        rootClassName="custom-premium-announcement-modal-root"
        transitionName="announcement-zoom"
        maskTransitionName="announcement-mask-fade"
        mousePosition={null}
        styles={{
          container: {
            padding: 0,
            background: 'transparent',
            boxShadow: 'none',
          },
          body: {
            padding: 0,
            background: 'transparent',
          },
        }}
        modalRender={(node) => (
          <div className="custom-premium-announcement-modal-shell">{node}</div>
        )}
      >
        <div style={{ width: '100%', display: 'flex', flexDirection: 'column' }}>
          {/* 顶部标题栏 */}
          <div
            style={{
              padding: '15px 20px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 12,
              borderBottom: tc.separator,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
              <div
                onMouseEnter={() => triggerBellSwing(14, true)}
                onClick={() => triggerBellSwing(20, true)}
                style={{
                  width: 32,
                  height: 32,
                  borderRadius: 9,
                  background: isLight ? 'rgba(24, 24, 27, 0.06)' : 'rgba(255, 255, 255, 0.09)',
                  color: tc.text,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  flexShrink: 0,
                  cursor: 'pointer',
                }}
              >
                <span
                  ref={bellIconRef}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    transformOrigin: '50% 10%',
                    willChange: 'transform',
                  }}
                >
                  <Bell size={16} />
                </span>
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
                <span
                  style={{
                    fontSize: 16,
                    fontWeight: 600,
                    color: tc.text,
                    lineHeight: 1.35,
                  }}
                >
                  {t('header.announcements_modal_title', '系统提示与公告')}
                </span>
                <span
                  style={{
                    padding: '1px 8px',
                    borderRadius: 999,
                    fontSize: 11.5,
                    fontWeight: 600,
                    background: isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.09)',
                    color: tc.textSub,
                    fontVariantNumeric: 'tabular-nums',
                  }}
                >
                  {totalCount}
                </span>
              </div>
            </div>

            <button
              type="button"
              onClick={handleClose}
              aria-label={t('common.close', '关闭')}
              style={{
                flexShrink: 0,
                width: 30,
                height: 30,
                borderRadius: 999,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                border: 'none',
                background: 'transparent',
                color: tc.textSub,
                cursor: 'pointer',
                transition: 'all 0.18s ease',
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.backgroundColor = tc.btnHoverBg;
                e.currentTarget.style.color = tc.text;
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = 'transparent';
                e.currentTarget.style.color = tc.textSub;
              }}
            >
              <X size={16} />
            </button>
          </div>

          {/* 主体：吸顶置顶栏 + 最新在前的聊天时间流 */}
          <ConsoleNotificationFeed
            announcements={announcements}
            teamInvites={browseMode ? teamInvites : []}
            acceptingInviteId={acceptingInviteId}
            onAcceptTeamInvite={onAcceptTeamInvite}
            onDeclineTeamInvite={onDeclineTeamInvite}
            onNavigateTeamInvite={(inv) => {
              handleClose();
              onNavigateTeamInvite?.(inv);
            }}
            unreadIds={unreadIds}
            highlightIds={highlightSet}
            focusAnnouncementId={focusAnnouncementId}
            focusTrigger={focusTrigger}
            scrollToLatestTrigger={scrollLatestTrigger}
            onScrolledDownChange={setShowBackToLatest}
            onScrollActivity={triggerBellSwing}
            onMarkRead={onMarkRead}
            themeMode={themeMode}
            siteName={siteName}
            variant="modal"
            maxHeight="min(460px, 56vh)"
          />

          {/* 底部操作栏 */}
          <div
            style={{
              padding: '12px 20px 16px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 12,
              borderTop: tc.separator,
            }}
          >
            {!browseMode ? (
              <label
                onClick={(e) => {
                  e.preventDefault();
                  setDontShowToday((prev) => !prev);
                }}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 8,
                  cursor: 'pointer',
                  userSelect: 'none',
                }}
              >
                <div
                  style={{
                    width: 16,
                    height: 16,
                    borderRadius: 4,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    border: dontShowToday
                      ? `1.5px solid ${isLight ? '#18181b' : '#ffffff'}`
                      : `1.5px solid ${isLight ? '#d1d5db' : 'rgba(255,255,255,0.28)'}`,
                    backgroundColor: dontShowToday
                      ? isLight
                        ? '#18181b'
                        : '#ffffff'
                      : 'transparent',
                    transition: 'all 0.2s cubic-bezier(0.16, 1, 0.3, 1)',
                    flexShrink: 0,
                  }}
                >
                  {dontShowToday && (
                    <Check
                      size={11}
                      strokeWidth={3}
                      className="announcement-check-active"
                      style={{ color: isLight ? '#ffffff' : '#18181b' }}
                    />
                  )}
                </div>
                <span style={{ fontSize: 13, color: tc.textSub }}>
                  {t('header.dont_show_today', '今日不再弹出')}
                </span>
              </label>
            ) : (
              <div>
                {unreadTotal > 0 && onMarkAllRead && (
                  <button
                    type="button"
                    onClick={onMarkAllRead}
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 5,
                      height: 34,
                      padding: '0 14px',
                      borderRadius: 999,
                      border: `1px solid ${tc.btnBorder}`,
                      background: tc.btnBg,
                      color: tc.btnText,
                      fontSize: 13,
                      fontWeight: 500,
                      cursor: 'pointer',
                      transition: 'all 0.18s ease',
                    }}
                    onMouseEnter={(e) => {
                      e.currentTarget.style.background = tc.btnHoverBg;
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.background = tc.btnBg;
                    }}
                  >
                    <CheckCheck size={14} />
                    <span>{t('header.mark_all_read', '全部已读')}</span>
                  </button>
                )}
              </div>
            )}

            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexShrink: 0 }}>
              {showBackToLatest && (
                <button
                  type="button"
                  onClick={() => setScrollLatestTrigger((n) => n + 1)}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    gap: 5,
                    height: 34,
                    padding: '0 16px',
                    borderRadius: 999,
                    border: `1px solid ${tc.btnBorder}`,
                    background: tc.btnBg,
                    color: tc.btnText,
                    fontSize: 13,
                    fontWeight: 500,
                    cursor: 'pointer',
                    transition: 'all 0.18s ease',
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.background = tc.btnHoverBg;
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.background = tc.btnBg;
                  }}
                >
                  <ArrowUp size={13.5} />
                  <span>{t('header.back_to_latest', '回到最新')}</span>
                </button>
              )}

              <button
                type="button"
                onClick={handleClose}
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  height: 34,
                  padding: '0 20px',
                  borderRadius: 999,
                  fontSize: 13,
                  fontWeight: 500,
                  border: 'none',
                  background: tc.primaryBg,
                  color: tc.primaryText,
                  cursor: 'pointer',
                  transition: 'opacity 0.18s ease, transform 0.1s ease',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.opacity = '0.88';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.opacity = '1';
                }}
                onMouseDown={(e) => {
                  e.currentTarget.style.transform = 'scale(0.97)';
                }}
                onMouseUp={(e) => {
                  e.currentTarget.style.transform = 'scale(1)';
                }}
              >
                {t('header.i_know', '我知道了')}
              </button>
            </div>
          </div>
        </div>
      </Modal>
    </>
  );
};

export default AnnouncementPopupModal;
