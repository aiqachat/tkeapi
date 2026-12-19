/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Avatar, Modal, Spin } from 'antd';
import { ArrowLeftRight, ArrowRight, Check, ShieldCheck, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useThemeStore } from '../../store/theme';
import { solidAccent } from '../../theme/tokens';

export interface WorkspaceTeamItem {
  id: number;
  name: string;
  role?: string;
  member_count?: number;
}

interface WorkspaceSwitchModalProps {
  open: boolean;
  switchingId: number | null;
  currentTeamId: number;
  teams: WorkspaceTeamItem[];
  userAvatar?: string | null;
  userInitial: string;
  displayName: string;
  onCancel: () => void;
  onSelectWorkspace: (targetTeamId: number) => void;
  onManageTeams?: () => void;
}

export function teamMarkOf(name: string): string {
  const clean = name.trim();
  if (!clean) return 'T';
  return (Array.from(clean)[0] || 'T').toUpperCase();
}

const WorkspaceSwitchModal: React.FC<WorkspaceSwitchModalProps> = ({
  open,
  switchingId,
  currentTeamId,
  teams,
  userAvatar,
  userInitial,
  displayName,
  onCancel,
  onSelectWorkspace,
  onManageTeams,
}) => {
  const { t } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const avatarAccent = solidAccent(isLight ? 'light' : 'dark');

  const mp = isLight
    ? {
        footerBg: 'rgba(0, 0, 0, 0.025)',
        divider: 'rgba(0, 0, 0, 0.06)',
        cardBg: 'rgba(0, 0, 0, 0.035)',
        cardHoverBg: 'rgba(0, 0, 0, 0.065)',
        activeBg: 'rgba(0, 0, 0, 0.065)',
        iconBoxBg: 'rgba(0, 0, 0, 0.045)',
        iconBoxBorder: 'rgba(0, 0, 0, 0.08)',
        textPrimary: '#18181b',
        textSecondary: '#6b7280',
        badgeBg: 'rgba(0, 0, 0, 0.05)',
        badgeBorder: 'rgba(0, 0, 0, 0.1)',
        badgeText: '#4b5563',
        activeBadgeBg: '#18181b',
        activeBadgeBorder: '#18181b',
        activeBadgeText: '#fafafa',
      }
    : {
        footerBg: 'rgba(255, 255, 255, 0.02)',
        divider: 'rgba(255, 255, 255, 0.08)',
        cardBg: 'rgba(255, 255, 255, 0.045)',
        cardHoverBg: 'rgba(255, 255, 255, 0.09)',
        activeBg: 'rgba(255, 255, 255, 0.09)',
        iconBoxBg: 'rgba(255, 255, 255, 0.06)',
        iconBoxBorder: 'rgba(255, 255, 255, 0.1)',
        textPrimary: '#f4f4f5',
        textSecondary: 'rgba(255, 255, 255, 0.5)',
        badgeBg: 'rgba(255, 255, 255, 0.08)',
        badgeBorder: 'rgba(255, 255, 255, 0.15)',
        badgeText: '#e4e4e7',
        activeBadgeBg: '#f4f4f5',
        activeBadgeBorder: '#f4f4f5',
        activeBadgeText: '#09090b',
      };

  return (
    <>
      <style>{`
        .ws-switch-option-card {
          width: 100%;
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 12px;
          padding: 12px 14px;
          border-radius: 12px;
          border: none;
          background: ${mp.cardBg};
          color: ${mp.textPrimary};
          text-align: left;
          cursor: pointer;
          font: inherit;
          transition: background 0.16s ease, transform 0.14s ease;
        }
        .ws-switch-option-card:hover:not(:disabled) {
          background: ${mp.cardHoverBg};
        }
        .ws-switch-option-card.is-active {
          background: ${mp.activeBg};
        }
        .ws-switch-option-card:disabled {
          opacity: 0.65;
          cursor: wait;
        }
        .ws-switch-option-card .ws-switch-arrow {
          opacity: 0.35;
          transform: translateX(0);
          transition: opacity 0.16s ease, transform 0.16s ease;
        }
        .ws-switch-option-card:hover:not(:disabled) .ws-switch-arrow {
          opacity: 0.9;
          transform: translateX(2px);
        }
        .custom-premium-announcement-modal-root .ws-switch-glass-modal.ant-modal {
          top: 0 !important;
        }
      `}</style>
      <Modal
        open={open}
        onCancel={() => {
          if (switchingId === null) onCancel();
        }}
        footer={null}
        closable={false}
        centered
        width={440}
        zIndex={2200}
        destroyOnHidden
        className="custom-premium-announcement-modal ws-switch-glass-modal"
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
        {/* 弹窗头部 */}
        <div
          style={{
            padding: '22px 22px 16px 24px',
            display: 'flex',
            alignItems: 'flex-start',
            justifyContent: 'space-between',
            gap: 12,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0 }}>
            <div
              style={{
                width: 38,
                height: 38,
                borderRadius: 10,
                background: mp.iconBoxBg,
                border: `1px solid ${mp.iconBoxBorder}`,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                color: mp.textPrimary,
                flexShrink: 0,
              }}
            >
              <ArrowLeftRight size={17} strokeWidth={1.85} />
            </div>
            <div style={{ minWidth: 0 }}>
              <h2
                style={{
                  margin: 0,
                  fontSize: 18,
                  fontWeight: 600,
                  color: mp.textPrimary,
                  letterSpacing: '-0.01em',
                  lineHeight: 1.3,
                }}
              >
                {t('workspace_switch.title', '切换工作空间')}
              </h2>
              <div style={{ fontSize: 12.5, color: mp.textSecondary, marginTop: 3, lineHeight: 1.4 }}>
                {t('workspace_switch.subtitle', '选择要进入的空间区域，令牌、日志与资产相互独立')}
              </div>
            </div>
          </div>

          <button
            type="button"
            aria-label={t('common.close', '关闭')}
            disabled={switchingId !== null}
            onClick={onCancel}
            style={{
              width: 30,
              height: 30,
              borderRadius: 8,
              border: 'none',
              background: 'transparent',
              color: mp.textSecondary,
              display: 'inline-flex',
              alignItems: 'center',
              justifyContent: 'center',
              cursor: 'pointer',
              flexShrink: 0,
            }}
          >
            <X size={16} />
          </button>
        </div>

        {/* 空间选择列表 */}
        <div
          style={{
            padding: '2px 20px 20px',
            maxHeight: '58vh',
            overflowY: 'auto',
            display: 'flex',
            flexDirection: 'column',
            gap: 14,
          }}
        >
          {/* 个人空间 */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
            <div style={{ fontSize: 12, fontWeight: 500, color: mp.textSecondary, padding: '0 2px' }}>
              {t('workspace_switch.personal_section', '个人账号')}
            </div>
            <button
              type="button"
              className={`ws-switch-option-card${currentTeamId === 0 ? ' is-active' : ''}`}
              disabled={switchingId !== null}
              onClick={() => onSelectWorkspace(0)}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0, flex: 1 }}>
                <Avatar
                  size={40}
                  src={userAvatar || undefined}
                  style={{
                    borderRadius: 10,
                    backgroundColor: avatarAccent.background,
                    color: avatarAccent.color,
                    fontSize: 16,
                    fontWeight: 600,
                    flexShrink: 0,
                  }}
                >
                  {userInitial}
                </Avatar>
                <div style={{ minWidth: 0, flex: 1 }}>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                    <span
                      style={{
                        fontSize: 14.5,
                        fontWeight: 600,
                        color: mp.textPrimary,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {t('workspace_switch.personal_title', '个人使用')}
                    </span>
                    <span
                      style={{
                        fontSize: 11,
                        lineHeight: '17px',
                        padding: '0 6px',
                        borderRadius: 4,
                        background: mp.badgeBg,
                        border: `1px solid ${mp.badgeBorder}`,
                        color: mp.badgeText,
                        flexShrink: 0,
                      }}
                    >
                      {t('workspace_switch.personal_badge', '主空间')}
                    </span>
                  </div>
                  {displayName ? (
                    <div
                      style={{
                        fontSize: 12.5,
                        color: mp.textSecondary,
                        marginTop: 2,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {displayName}
                    </div>
                  ) : null}
                </div>
              </div>

              <div style={{ flexShrink: 0, display: 'flex', alignItems: 'center' }}>
                {currentTeamId === 0 ? (
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                      fontSize: 11.5,
                      fontWeight: 500,
                      lineHeight: '20px',
                      padding: '0 8px',
                      borderRadius: 6,
                      background: mp.activeBadgeBg,
                      border: `1px solid ${mp.activeBadgeBorder}`,
                      color: mp.activeBadgeText,
                    }}
                  >
                    <Check size={12.5} strokeWidth={2.4} />
                    {t('workspace_switch.current_badge', '当前空间')}
                  </span>
                ) : switchingId === 0 ? (
                  <Spin size="small" />
                ) : (
                  <ArrowRight size={15} className="ws-switch-arrow" style={{ color: mp.textSecondary }} />
                )}
              </div>
            </button>
          </div>

          {/* 团队空间列表 */}
          {teams.length > 0 && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
              <div style={{ fontSize: 12, fontWeight: 500, color: mp.textSecondary, padding: '0 2px' }}>
                {t('workspace_switch.teams_section', '团队空间 ({{count}})', { count: teams.length })}
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {teams.map((team) => {
                  const isCurrent = currentTeamId === team.id;
                  return (
                    <button
                      key={team.id}
                      type="button"
                      className={`ws-switch-option-card${isCurrent ? ' is-active' : ''}`}
                      disabled={switchingId !== null}
                      onClick={() => onSelectWorkspace(team.id)}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 12, minWidth: 0, flex: 1 }}>
                        <div
                          style={{
                            width: 40,
                            height: 40,
                            borderRadius: 10,
                            background: mp.iconBoxBg,
                            border: `1px solid ${mp.iconBoxBorder}`,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            fontSize: 15,
                            fontWeight: 600,
                            color: mp.textPrimary,
                            flexShrink: 0,
                          }}
                        >
                          {teamMarkOf(team.name)}
                        </div>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                            <span
                              style={{
                                fontSize: 14.5,
                                fontWeight: 600,
                                color: mp.textPrimary,
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {team.name}
                            </span>
                            {team.role && (
                              <span
                                style={{
                                  fontSize: 11,
                                  lineHeight: '17px',
                                  padding: '0 6px',
                                  borderRadius: 4,
                                  background: mp.badgeBg,
                                  border: `1px solid ${mp.badgeBorder}`,
                                  color: mp.badgeText,
                                  flexShrink: 0,
                                }}
                              >
                                {team.role === 'owner' ? t('teams.role_owner', '创建者') : t('teams.role_member', '成员')}
                              </span>
                            )}
                          </div>
                          {team.member_count ? (
                            <div
                              style={{
                                fontSize: 12.5,
                                color: mp.textSecondary,
                                marginTop: 2,
                                overflow: 'hidden',
                                textOverflow: 'ellipsis',
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {t('workspace_switch.member_count', '{{count}} 位成员', { count: team.member_count })}
                            </div>
                          ) : null}
                        </div>
                      </div>

                      <div style={{ flexShrink: 0, display: 'flex', alignItems: 'center' }}>
                        {isCurrent ? (
                          <span
                            style={{
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 4,
                              fontSize: 11.5,
                              fontWeight: 500,
                              lineHeight: '20px',
                              padding: '0 8px',
                              borderRadius: 6,
                              background: mp.activeBadgeBg,
                              border: `1px solid ${mp.activeBadgeBorder}`,
                              color: mp.activeBadgeText,
                            }}
                          >
                            <Check size={12.5} strokeWidth={2.4} />
                            {t('workspace_switch.current_badge', '当前空间')}
                          </span>
                        ) : switchingId === team.id ? (
                          <Spin size="small" />
                        ) : (
                          <ArrowRight size={15} className="ws-switch-arrow" style={{ color: mp.textSecondary }} />
                        )}
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        {/* 弹窗底部栏 */}
        <div
          style={{
            padding: '11px 20px',
            background: mp.footerBg,
            borderTop: `1px solid ${mp.divider}`,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 10,
            fontSize: 12,
            color: mp.textSecondary,
          }}
        >
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5 }}>
            <ShieldCheck size={13.5} strokeWidth={1.8} />
            {t('workspace_switch.footer_isolation', '空间数据与计费池严格隔离')}
          </span>
          {currentTeamId === 0 && onManageTeams && (
            <button
              type="button"
              onClick={onManageTeams}
              style={{
                border: 'none',
                background: 'transparent',
                padding: 0,
                fontSize: 12,
                fontWeight: 500,
                color: mp.textPrimary,
                cursor: 'pointer',
              }}
            >
              {t('workspace_switch.manage_teams_link', '管理团队空间 →')}
            </button>
          )}
        </div>
      </Modal>
    </>
  );
};

export default WorkspaceSwitchModal;
