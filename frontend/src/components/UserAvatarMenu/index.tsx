/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Avatar, Popover, Button, Tooltip } from 'antd';
import { DashboardOutlined, WalletOutlined, LogoutOutlined, SafetyCertificateOutlined, UserOutlined } from '@ant-design/icons';
import { ArrowLeftRight } from 'lucide-react';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../store/auth';
import useAdminSecurityModalStore from '../../store/adminSecurityModal';
import request from '../../utils/request';
import { exitTeamMemberView, fetchTeamContext, invalidateTeamContext } from '../../utils/teamContext';
import { useThemeStore } from '../../store/theme';
import useSettingsStore from '../../store/settings';
import { solidAccent } from '../../theme/tokens';
import { runWorkspaceZoneTransition } from '../../store/workspaceTransition';
import WorkspaceSwitchModal, { teamMarkOf, type WorkspaceTeamItem } from '../WorkspaceSwitchModal';

interface UserAvatarMenuProps {
  isUserEnd?: boolean;
  agreement?: unknown;
  children?: React.ReactNode;
  workspaceSwitchOpen?: boolean;
  onWorkspaceSwitchOpenChange?: (open: boolean) => void;
}

const UserAvatarMenu: React.FC<UserAvatarMenuProps> = ({
  isUserEnd = true,
  agreement,
  children,
  workspaceSwitchOpen,
  onWorkspaceSwitchOpenChange,
}) => {
  const { user, logout, setUser } = useAuthStore();
  const [teams, setTeams] = React.useState<WorkspaceTeamItem[]>([]);
  const [popoverOpen, setPopoverOpen] = React.useState(false);
  const [internalSwitchModalOpen, setInternalSwitchModalOpen] = React.useState(false);
  const switchModalOpen = workspaceSwitchOpen ?? internalSwitchModalOpen;
  const setSwitchModalOpen = React.useCallback(
    (next: boolean) => {
      setInternalSwitchModalOpen(next);
      onWorkspaceSwitchOpenChange?.(next);
    },
    [onWorkspaceSwitchOpenChange],
  );
  const [switchingId, setSwitchingId] = React.useState<number | null>(null);

  const loadTeams = React.useCallback(() => {
    if (!isUserEnd || !user) return;
    fetchTeamContext()
      .then((res: unknown) => {
        const body = res as { team_enabled?: boolean; current_team_id?: number; teams?: WorkspaceTeamItem[] } | null;
        const list = Array.isArray(body?.teams) ? body.teams : [];
        const inTeam = Number(user.current_team_id || body?.current_team_id || 0) > 0;
        setTeams(body?.team_enabled || inTeam ? list : []);
      })
      .catch(() => {});
  }, [isUserEnd, user]);

  React.useEffect(() => {
    loadTeams();
  }, [loadTeams, switchModalOpen]);

  const navigate = useNavigate();
  const { t, i18n } = useTranslation();
  const { themeMode } = useThemeStore();
  const isLight = themeMode === 'light';
  const { settings } = useSettingsStore();
  const openAdminSecurityModal = useAdminSecurityModalStore((s) => s.openAdminSecurityModal);
  const adminPath = (settings?.site?.admin_path || '').trim();

  const avatarAccent = solidAccent(isLight ? 'light' : 'dark');
  const avatarHoverBg = isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)';

  if (!user) {
    return (
      <>
        <style>
          {`
            .header-avatar-btn:hover {
              background: ${avatarHoverBg};
            }
          `}
        </style>
        <Tooltip
          title={t('menu.login', '登录')}
          placement="bottom"
          color={isLight ? '#fff' : '#2b2b2b'}
          styles={{ container: { color: isLight ? '#1f2937' : '#fff' } }}
        >
          <div
            className="header-avatar-btn"
            onClick={() => navigate('/login')}
            style={{
              display: 'flex', alignItems: 'center', cursor: 'pointer', padding: '4px',
              borderRadius: '50%', transition: 'background 0.2s',
              border: '2px solid transparent'
            }}
          >
            <Avatar
              size={34}
              icon={<UserOutlined />}
              style={{
                backgroundColor: avatarAccent.background,
                color: avatarAccent.color,
                fontSize: 16,
              }}
            />
          </div>
        </Tooltip>
      </>
    );
  }

  const agreementCfg = agreement as {
    tos_mode?: string;
    tos_mode_en?: string;
    tos_link?: string;
    tos_link_en?: string;
    privacy_mode?: string;
    privacy_mode_en?: string;
    privacy_link?: string;
    privacy_link_en?: string;
  } | null | undefined;

  const showAgreement = (type: 'tos' | 'privacy') => {
    setPopoverOpen(false);
    const isZh = Boolean(i18n.language && i18n.language.toLowerCase().startsWith('zh'));
    const fallbackPath = type === 'tos'
      ? (isZh ? '/legal/terms' : '/legal/terms?lang=en')
      : (isZh ? '/legal/privacy' : '/legal/privacy?lang=en');

    if (!agreementCfg) {
      window.open(fallbackPath, '_blank');
      return;
    }
    
    if (type === 'tos') {
      const mode = isZh ? agreementCfg.tos_mode : agreementCfg.tos_mode_en;
      const rawLink = !isZh && agreementCfg.tos_link_en ? agreementCfg.tos_link_en : agreementCfg.tos_link;
      const link = String(rawLink || '').trim();
      if (mode === 'link' && link) {
        const fullUrl = /^https?:\/\//i.test(link) || link.startsWith('/') ? link : `https://${link}`;
        window.open(fullUrl, '_blank');
      } else {
        window.open(fallbackPath, '_blank');
      }
    } else {
      const mode = isZh ? agreementCfg.privacy_mode : agreementCfg.privacy_mode_en;
      const rawLink = !isZh && agreementCfg.privacy_link_en ? agreementCfg.privacy_link_en : agreementCfg.privacy_link;
      const link = String(rawLink || '').trim();
      if (mode === 'link' && link) {
        const fullUrl = /^https?:\/\//i.test(link) || link.startsWith('/') ? link : `https://${link}`;
        window.open(fullUrl, '_blank');
      } else {
        window.open(fallbackPath, '_blank');
      }
    }
  };

  const handleLogout = () => {
    setPopoverOpen(false);
    if (isTeamMemberView) {
      exitTeamMemberView(currentTeamId);
      return;
    }
    const currentAdminEntry = !isUserEnd ? adminPath : '';
    logout();
    if (isUserEnd) {
      navigate('/login');
    } else {
      // 整页跳转清空所有管理端内存态并重新向后端校验入口有效性：
      // 安全地址未变更时进入管理登录页；已被其他终端修改时旧入口直接失效并回落首页
      window.location.replace(currentAdminEntry ? `/${currentAdminEntry}` : '/');
    }
  };

  const userInitial = user?.nickname?.charAt(0)?.toUpperCase() || user?.username?.charAt(0)?.toUpperCase() || '?';
  const displayName = user?.nickname || user?.username || 'User';
  const currentTeamId = Number(user?.current_team_id || 0);
  const isTeamMemberView = Boolean(user?.team_view_readonly);
  const currentTeam = teams.find((team) => team.id === currentTeamId);
  const teamMark = currentTeam ? teamMarkOf(currentTeam.name) : '';
  const canSwitchWorkspace = isUserEnd && !isTeamMemberView && (teams.length > 0 || currentTeamId > 0);

  const handleSelectWorkspace = async (targetTeamId: number) => {
    if (switchingId !== null) return;
    if (targetTeamId === currentTeamId) {
      setSwitchModalOpen(false);
      return;
    }
    setSwitchingId(targetTeamId);
    try {
      await request.post('/user-teams/context', { team_id: targetTeamId });
      invalidateTeamContext();
      setSwitchModalOpen(false);
      runWorkspaceZoneTransition(() => {
        setUser({ ...user, current_team_id: targetTeamId }, Boolean(sessionStorage.getItem('token')));
        navigate('/dashboard');
      });
    } catch {
      // handled by global request interceptor
    } finally {
      setSwitchingId(null);
    }
  };

  // Theme-aware colors
  const tc = {
    text: isLight ? '#1f2937' : '#e5e5e5',
    textSub: isLight ? '#6b7280' : 'rgba(255,255,255,0.45)',
    textMuted: isLight ? '#9ca3af' : 'rgba(255,255,255,0.2)',
    btnBg: isLight ? 'rgba(0,0,0,0.03)' : 'rgba(255,255,255,0.04)',
    btnBorder: isLight ? '#e5e7eb' : 'rgba(255,255,255,0.1)',
    btnText: isLight ? '#374151' : '#e5e5e5',
    btnHoverBg: isLight ? 'rgba(0,0,0,0.06)' : 'rgba(255,255,255,0.1)',
    btnHoverBorder: isLight ? '#d1d5db' : 'rgba(255,255,255,0.2)',
    btnHoverText: isLight ? '#111827' : '#fff',
    avatarHoverBg,
    levelBg: isLight ? 'rgba(0,0,0,0.04)' : 'rgba(255,255,255,0.08)',
    levelBorder: isLight ? 'rgba(0,0,0,0.1)' : 'rgba(255,255,255,0.2)',
    levelText: isLight ? '#4b5563' : '#e5e5e5',
    switchChipBg: isLight ? 'rgba(24,24,27,0.06)' : 'rgba(255,255,255,0.12)',
    switchChipHoverBg: isLight ? 'rgba(24,24,27,0.12)' : 'rgba(255,255,255,0.22)',
    switchChipBorder: isLight ? 'rgba(24,24,27,0.16)' : 'rgba(255,255,255,0.24)',
    switchChipText: isLight ? '#18181b' : '#f4f4f5',
  };

  const profileContent = (
    <div style={{ width: 320, padding: '12px 10px', display: 'flex', flexDirection: 'column', alignItems: 'center' }}>
      <div style={{ marginTop: 8, marginBottom: 20, display: 'flex', alignItems: 'center', gap: 14, width: '100%', padding: '0 6px' }}>
        <Avatar 
          size={56} 
          src={user.avatar || undefined}
          style={{ backgroundColor: avatarAccent.background, color: avatarAccent.color, fontSize: 24, flexShrink: 0, cursor: isTeamMemberView ? 'default' : 'pointer' }}
          onClick={() => {
            if (isTeamMemberView) return;
            setPopoverOpen(false);
            if (isUserEnd) {
              navigate('/profile');
            } else {
              openAdminSecurityModal();
            }
          }}
        >
          {userInitial}
        </Avatar>
        <div style={{ overflow: 'hidden', flex: 1, minWidth: 0 }}>
          <div style={{ fontWeight: 500, fontSize: 16, color: tc.text, whiteSpace: 'nowrap', overflow: 'hidden', display: 'flex', alignItems: 'center', gap: 6 }}>
            <span style={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis' }}>{displayName}</span>
            {(user?.level_name || user?.user_group) && (
              <span style={{ 
                fontSize: 11, padding: '0 6px', background: tc.levelBg, 
                color: tc.levelText, borderRadius: 4, fontWeight: 'normal', flexShrink: 0,
                border: `1px solid ${tc.levelBorder}`, lineHeight: '18px',
                userSelect: 'none'
              }}>
                {user.level_name || (user.user_group === 'default' ? t('profile.membership_default', '普通会员') : user.user_group)}
              </span>
            )}
            {canSwitchWorkspace && (
              <button
                type="button"
                className="avatar-ws-switch-chip"
                title={
                  currentTeam
                    ? t('workspace_switch.current_tip', '当前空间：{{name}}（点击切换）', { name: currentTeam.name })
                    : t('workspace_switch.title', '切换工作空间')
                }
                onClick={() => {
                  setPopoverOpen(false);
                  setSwitchModalOpen(true);
                }}
              >
                <ArrowLeftRight size={11} strokeWidth={2} />
                <span>{t('workspace_switch.switch_btn', '切换')}</span>
              </button>
            )}
          </div>
          <div style={{ fontSize: 14, color: tc.textSub, whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis', marginTop: 2 }}>
            {t('profile.uid', '用户 UID')}:{user?.uid || '-'}
          </div>
          {currentTeam && (
            <div
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                marginTop: 4,
                maxWidth: '100%',
                fontSize: 12,
                lineHeight: '18px',
                color: tc.textSub,
              }}
            >
              <span
                style={{
                  width: 6,
                  height: 6,
                  borderRadius: '50%',
                  background: tc.text,
                  marginRight: 5,
                  flexShrink: 0,
                }}
              />
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0 }}>
                {t('workspace_switch.current_prefix', '当前空间：')}<span style={{ color: tc.text, fontWeight: 500 }}>{currentTeam.name}</span>
              </span>
              {currentTeam.role && (
                <span style={{ flexShrink: 0, whiteSpace: 'nowrap' }}>
                  （{currentTeam.role === 'owner' ? t('teams.role_owner', '创建者') : t('teams.role_member', '成员')}）
                </span>
              )}
            </div>
          )}
        </div>
      </div>

      <div style={{ width: '100%', display: 'flex', flexDirection: 'column', gap: 8 }}>
        {isUserEnd && (
          <Button 
            type="default"
            style={{ 
              height: 48, borderRadius: 24, display: 'flex', alignItems: 'center', justifyContent: 'center',
              background: tc.btnBg, borderColor: tc.btnBorder, color: tc.btnText, fontSize: 15,
              transition: 'all 0.2s'
            }}
            className="hover-bright-btn"
            icon={<DashboardOutlined style={{ fontSize: 18 }} />}
            onClick={() => {
              setPopoverOpen(false);
              navigate('/dashboard');
            }}
          >
            {t('menu.dashboard')}
          </Button>
        )}

        {isUserEnd && !currentTeamId && (
          <Button 
            type="default"
            style={{ 
              height: 48, borderRadius: 24, display: 'flex', alignItems: 'center', justifyContent: 'center',
              background: tc.btnBg, borderColor: tc.btnBorder, color: tc.btnText, fontSize: 15,
              transition: 'all 0.2s'
            }}
            className="hover-bright-btn"
            icon={<WalletOutlined style={{ fontSize: 18 }} />}
            onClick={() => {
              setPopoverOpen(false);
              navigate('/wallet');
            }}
          >
            {t('menu.wallet', '我的钱包')}
          </Button>
        )}
        
        {!isUserEnd && user?.role === 'admin' && (
          <Button
            type="default"
            style={{
              height: 44, borderRadius: 22, display: 'flex', alignItems: 'center', justifyContent: 'center',
              background: tc.btnBg, borderColor: tc.btnBorder, color: tc.btnText, fontSize: 14,
              transition: 'all 0.2s', gap: 6,
            }}
            className="hover-bright-btn"
            icon={<SafetyCertificateOutlined style={{ fontSize: 16, color: user.totp_enabled === 1 ? '#10b981' : '#faad14' }} />}
            onClick={() => {
              setPopoverOpen(false);
              openAdminSecurityModal({
                action: user.totp_enabled === 0 ? 'setup_totp' : undefined,
              });
            }}
          >
            <span>{t('user_settings_modal.admin_2fa_security', '账号与 2FA 安全')}</span>
            <span
              style={{
                fontSize: 11,
                padding: '0 6px',
                borderRadius: 999,
                lineHeight: '18px',
                color: user.totp_enabled === 1 ? '#10b981' : '#d97706',
                background: user.totp_enabled === 1 ? 'rgba(16, 185, 129, 0.14)' : 'rgba(245, 158, 11, 0.14)',
              }}
            >
              {user.totp_enabled === 1
                ? t('profile.totp_bound_short', '2FA 已开启')
                : t('profile.totp_unbound_short', '未绑 2FA')}
            </span>
          </Button>
        )}

        <Button 
          type="default"
          style={{ 
            height: 48, borderRadius: 24, display: 'flex', alignItems: 'center', justifyContent: 'center',
            background: tc.btnBg, borderColor: tc.btnBorder, color: tc.btnText, fontSize: 15,
            transition: 'all 0.2s'
          }}
          className="hover-bright-btn"
          icon={<LogoutOutlined style={{ fontSize: 18 }} />}
          onClick={handleLogout}
        >
          {isTeamMemberView ? t('teams.exit_member_view', '退出查看') : t('common.logout', '退出登录')}
        </Button>
      </div>

      <div style={{ marginTop: 24, display: 'flex', justifyContent: 'center', gap: 24, width: '100%' }}>
        <Button type="link" onClick={() => showAgreement('privacy')} style={{ color: tc.textSub, fontSize: 12, padding: 0 }}>{t('common.privacy_policy', '隐私政策')}</Button>
        <span style={{ color: tc.textMuted }}>•</span>
        <Button type="link" onClick={() => showAgreement('tos')} style={{ color: tc.textSub, fontSize: 12, padding: 0 }}>{t('common.terms_of_service', '服务条款')}</Button>
      </div>
    </div>
  );

  return (
    <>
      <style>
        {`
          .hover-bright-btn:hover {
            background: ${tc.btnHoverBg} !important;
            border-color: ${tc.btnHoverBorder} !important;
            color: ${tc.btnHoverText} !important;
          }
          .header-avatar-btn:hover {
            background: ${tc.avatarHoverBg};
          }
          .avatar-ws-switch-chip {
            display: inline-flex;
            align-items: center;
            gap: 3.5px;
            height: 20px;
            padding: 0 7px;
            border-radius: 5px;
            border: 1px solid ${tc.switchChipBorder};
            background: ${tc.switchChipBg};
            color: ${tc.switchChipText};
            font-size: 11px;
            font-weight: 500;
            line-height: 18px;
            flex-shrink: 0;
            cursor: pointer;
            user-select: none;
            transition: background 0.16s ease, border-color 0.16s ease, transform 0.12s ease;
          }
          .avatar-ws-switch-chip:hover {
            background: ${tc.switchChipHoverBg};
          }
          .avatar-ws-switch-chip:active {
            transform: scale(0.95);
          }
          @keyframes wsAvatarBadgeSpring {
            0% { transform: scale(0.76); opacity: 0.65; }
            100% { transform: scale(1); opacity: 1; }
          }
          .ws-avatar-badge-spring {
            display: inline-flex;
            animation: wsAvatarBadgeSpring 0.32s cubic-bezier(0.34, 1.56, 0.64, 1);
          }
        `}
      </style>
      <Popover 
        content={profileContent} 
        trigger="click" 
        placement="bottomRight"
        overlayClassName="custom-premium-popover"
        open={popoverOpen}
        onOpenChange={(next) => {
          setPopoverOpen(next);
          if (next) loadTeams();
        }}
        forceRender
        destroyOnHidden={false}
        /* 毛玻璃样式由 index.css .custom-premium-popover 统一处理（根节点 blur，兼容 Edge/Chromium） */
        styles={{
          container: {
            padding: 0,
            background: 'transparent',
            boxShadow: 'none',
          },
        }}
        /* 关闭 zoom 动画，避免 Chromium opacity 切断 backdrop-filter */
        motion={{ motionName: '' }}
        arrow={false}
      >
        {children || (
          <div 
            className="header-avatar-btn"
            style={{ 
              display: 'flex', alignItems: 'center', cursor: 'pointer', padding: '4px', 
              borderRadius: '50%', transition: 'background 0.2s',
              border: '2px solid transparent'
            }} 
          >
            <span key={currentTeam ? `team-${currentTeam.id}` : 'personal'} className="ws-avatar-badge-spring">
              <Avatar size={34} src={currentTeam ? undefined : (user.avatar || undefined)} style={{ backgroundColor: avatarAccent.background, color: avatarAccent.color, fontSize: 16 }}>
                {currentTeam ? teamMark : userInitial}
              </Avatar>
            </span>
          </div>
        )}
      </Popover>

      {isUserEnd && (
        <WorkspaceSwitchModal
          open={switchModalOpen}
          switchingId={switchingId}
          currentTeamId={currentTeamId}
          teams={teams}
          userAvatar={user.avatar}
          userInitial={userInitial}
          displayName={displayName}
          onCancel={() => setSwitchModalOpen(false)}
          onSelectWorkspace={(targetId) => void handleSelectWorkspace(targetId)}
          onManageTeams={() => {
            setSwitchModalOpen(false);
            navigate('/teams');
          }}
        />
      )}
    </>
  );
};

const UserAvatarMenuByIdentity: React.FC<UserAvatarMenuProps> = (props) => {
  const { token, user } = useAuthStore();
  return <UserAvatarMenu key={JSON.stringify([token, user?.id])} {...props} />;
};

export default UserAvatarMenuByIdentity;
