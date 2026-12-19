/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import { Dropdown, Modal, Spin, message, type MenuProps } from 'antd';
import {
  ArrowLeft,
  Check,
  Clock,
  Copy,
  LogIn,
  Mail,
  MoreHorizontal,
  Pencil,
  RefreshCw,
  Send,
  Trash2,
  UserPlus,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import i18n from '../../i18n';
import request from '../../utils/request';
import { enterTeamSpaceContext, notifyTeamContextUpdated } from '../../utils/teamContext';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import TeamMembersQuotaSection from './TeamMembersQuotaSection';
import {
  buildPalette,
  getInitialMark,
  type TeamAvailableModel,
  type TeamDetail,
  type TeamInvitedUser,
  type TeamJoinRequest,
} from './shared';

function formatDeclineRemain(hours?: number): string {
  const h = Number(hours ?? 72);
  if (h <= 1) return i18n.t('teams.decline_remain_soon', '即将移除');
  if (h < 24) return i18n.t('teams.decline_remain_hours', '{{hours}} 小时后移除', { hours: h });
  return i18n.t('teams.decline_remain_days', '{{days}} 天后移除', { days: Math.ceil(h / 24) });
}

const TeamManagePage: React.FC = () => {
  const { t } = useTranslation();
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();
  const teamId = Number(id || 0);

  const { user, setUser } = useAuthStore();
  const { settings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const p = useMemo(() => buildPalette(themeMode === 'light'), [themeMode]);
  const currencySymbol = settings?.currency?.currency_symbol || '$';

  const invalidTeamId = !Number.isFinite(teamId) || teamId <= 0;
  const [detail, setDetail] = useState<TeamDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(!invalidTeamId);
  const [loadError, setLoadError] = useState<string | null>(
    invalidTeamId ? t('teams.invalid_team_id', '无效的团队 ID') : null,
  );

  const [availableModels, setAvailableModels] = useState<TeamAvailableModel[]>([]);
  const [loadingModels, setLoadingModels] = useState(!invalidTeamId);

  const [editingName, setEditingName] = useState(false);
  const [teamNameDraft, setTeamNameDraft] = useState('');
  const [renaming, setRenaming] = useState(false);

  const [inviteTarget, setInviteTarget] = useState('');
  const [sendingInvite, setSendingInvite] = useState(false);
  const [savingModeTarget, setSavingModeTarget] = useState<'code' | 'link' | null>(null);
  const [actingRowId, setActingRowId] = useState<number | null>(null);
  const [rotatingTarget, setRotatingTarget] = useState<'code' | 'link' | null>(null);
  const [confirmRotateTarget, setConfirmRotateTarget] = useState<'code' | 'link' | null>(null);
  const [disbandConfirmOpen, setDisbandConfirmOpen] = useState(false);
  const [disbandContentAction, setDisbandContentAction] = useState<'transfer' | 'delete'>('transfer');
  const [disbanding, setDisbanding] = useState(false);
  const [enteringSpace, setEnteringSpace] = useState(false);

  const handleEnterTeamSpace = async () => {
    if (enteringSpace || disbanding || invalidTeamId) return;
    setEnteringSpace(true);
    try {
      await enterTeamSpaceContext(teamId, () => navigate('/dashboard'));
    } catch {
      // handled by global interceptor
    } finally {
      setEnteringSpace(false);
    }
  };

  const fetchDetail = useCallback(async (showSpinner = true) => {
    if (!Number.isFinite(teamId) || teamId <= 0) {
      setLoadError(t('teams.invalid_team_id', '无效的团队 ID'));
      setLoadingDetail(false);
      return;
    }
    if (showSpinner) setLoadingDetail(true);
    setLoadError(null);
    try {
      const res = await (request.get(`/user-teams/${teamId}`) as Promise<TeamDetail>);
      if (res.role !== 'owner') {
        setDetail(null);
        setLoadError(t('teams.owner_only_manage', '仅团队创建者可管理该团队'));
        return;
      }
      setDetail(res);
      setTeamNameDraft(res.name || '');
    } catch {
      setDetail(null);
      setLoadError(t('teams.load_failed_not_found', '无法加载团队信息'));
    } finally {
      setLoadingDetail(false);
    }
  }, [teamId, t]);

  useEffect(() => {
    let cancelled = false;
    if (invalidTeamId) {
      return undefined;
    }
    request
      .get(`/user-teams/${teamId}`)
      .then((raw) => {
        if (cancelled) return;
        const res = raw as unknown as TeamDetail;
        if (res.role !== 'owner') {
          setDetail(null);
          setLoadError(t('teams.owner_only_manage', '仅团队创建者可管理该团队'));
          return;
        }
        setDetail(res);
        setTeamNameDraft(res.name || '');
      })
      .catch(() => {
        if (!cancelled) {
          setDetail(null);
          setLoadError(t('teams.load_failed_not_found', '无法加载团队信息'));
        }
      })
      .finally(() => {
        if (!cancelled) setLoadingDetail(false);
      });

    request
      .get(`/user-teams/${teamId}/available-models`)
      .then((raw) => {
        if (cancelled) return;
        const res = raw as unknown as { models?: TeamAvailableModel[] };
        setAvailableModels(Array.isArray(res?.models) ? res.models : []);
      })
      .catch(() => {
        if (!cancelled) setAvailableModels([]);
      })
      .finally(() => {
        if (!cancelled) setLoadingModels(false);
      });

    return () => {
      cancelled = true;
    };
  }, [teamId, invalidTeamId, t]);

  const emailSupported = Boolean(detail?.email_invite);
  const codeJoinApproval: 0 | 1 = Number(detail?.join_approval ?? 0) === 1 ? 1 : 0;
  const linkJoinApproval: 0 | 1 = Number(detail?.link_join_approval ?? 0) === 1 ? 1 : 0;
  const currentCode = detail?.invite_code || '';
  const currentLinkCode = detail?.invite_link_code || currentCode;
  const inviteLink = currentLinkCode ? `${window.location.origin}/teams/join?code=${currentLinkCode}` : '';
  const invitedUsers: TeamInvitedUser[] = detail?.invited_users || [];
  const joinRequests: TeamJoinRequest[] = detail?.join_requests || [];
  const members = detail?.members || [];
  const maxMembers = detail?.max_members;
  const teamFull = typeof maxMembers === 'number' && maxMembers >= 0 && members.length >= maxMembers;

  const savedTeamLimitEnabled: 0 | 1 = Number(detail?.model_limit_enabled ?? 0) === 1 ? 1 : 0;
  const savedTeamAllowedModels = useMemo(
    () => (Array.isArray(detail?.allowed_models) ? detail.allowed_models : []),
    [detail],
  );

  const handleRename = async () => {
    const clean = teamNameDraft.trim();
    if (!clean || clean.length > 32) {
      message.warning(t('teams.name_length_warn', '团队名称需 1~32 个字符'));
      return;
    }
    if (renaming) return;
    if (clean === detail?.name) {
      setEditingName(false);
      return;
    }
    setRenaming(true);
    try {
      await request.post(`/user-teams/${teamId}/rename`, { name: clean });
      message.success(t('teams.name_updated', '团队名称已更新'));
      setEditingName(false);
      notifyTeamContextUpdated();
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setRenaming(false);
    }
  };

  const handleCopyText = async (text: string, successMsg: string) => {
    try {
      await navigator.clipboard.writeText(text);
      message.success(successMsg);
    } catch {
      message.error(t('common.copy_failed', '复制失败'));
    }
  };

  const handleToggleJoinMode = async (target: 'code' | 'link', nextMode: 0 | 1) => {
    const currentMode = target === 'code' ? codeJoinApproval : linkJoinApproval;
    if (savingModeTarget !== null || nextMode === currentMode) return;
    setSavingModeTarget(target);
    try {
      const res = await (request.post(`/user-teams/${teamId}/join-mode`, {
        target,
        mode: nextMode,
      }) as Promise<{ join_approval: number; link_join_approval: number }>);
      setDetail((prev) =>
        prev
          ? {
              ...prev,
              join_approval: res.join_approval,
              link_join_approval: res.link_join_approval,
            }
          : prev,
      );
      message.success(t('common.saved', '已更新'));
      notifyTeamContextUpdated();
    } catch {
      // handled by global interceptor
    } finally {
      setSavingModeTarget(null);
    }
  };

  const handleRotateInvite = async (target: 'code' | 'link') => {
    if (rotatingTarget !== null) return;
    setRotatingTarget(target);
    try {
      const res = await (request.post(`/user-teams/${teamId}/invite`, {
        target,
      }) as Promise<{ invite_code: string; invite_link_code: string }>);
      setDetail((prev) =>
        prev
          ? {
              ...prev,
              invite_code: res.invite_code,
              invite_link_code: res.invite_link_code,
            }
          : prev,
      );
      message.success(
        target === 'code'
          ? t('teams.rotate_code_success', '已更换邀请码')
          : t('teams.rotate_link_success', '已更换邀请链接'),
      );
      setConfirmRotateTarget(null);
      notifyTeamContextUpdated();
    } catch {
      // handled by global interceptor
    } finally {
      setRotatingTarget(null);
    }
  };

  const handleSendInvite = async () => {
    const trimmed = inviteTarget.trim();
    if (!trimmed || sendingInvite) return;
    setSendingInvite(true);
    try {
      const res = await (request.post(`/user-teams/${teamId}/invite-member`, {
        method: 'auto',
        target: trimmed,
        origin: window.location.origin,
      }) as Promise<{
        auto_joined?: boolean;
        target_name?: string;
      }>);
      setInviteTarget('');
      if (res?.auto_joined) {
        message.success(
          t('teams.invite_auto_joined', '{{name}} 已加入团队', {
            name: res.target_name || trimmed,
          }),
        );
        notifyTeamContextUpdated();
      } else {
        message.success(
          t('teams.invite_sent_short', '已向 {{name}} 发送邀请', {
            name: res?.target_name || trimmed,
          }),
        );
      }
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setSendingInvite(false);
    }
  };

  const handleResendInvite = async (inv: TeamInvitedUser) => {
    if (actingRowId !== null) return;
    setActingRowId(inv.id);
    try {
      const res = await (request.post(`/user-teams/${teamId}/invites/${inv.id}/resend`, {
        origin: window.location.origin,
      }) as Promise<{ auto_joined?: boolean }>);
      if (res?.auto_joined) {
        message.success(t('teams.resend_auto_joined', '{{name}} 已加入团队', { name: inv.name }));
        notifyTeamContextUpdated();
      } else {
        message.success(t('teams.resend_success', '已重发邀请'));
      }
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setActingRowId(null);
    }
  };

  const handleCancelInvite = async (inv: TeamInvitedUser) => {
    if (actingRowId !== null) return;
    setActingRowId(inv.id);
    try {
      await request.post(`/user-teams/${teamId}/invites/${inv.id}/cancel`);
      message.success(
        inv.status === 'declined'
          ? t('teams.invite_record_removed', '已移除')
          : t('teams.invite_revoked', '已撤回'),
      );
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setActingRowId(null);
    }
  };

  const handleApproveJoinRequest = async (req: TeamJoinRequest) => {
    if (actingRowId !== null) return;
    setActingRowId(req.id);
    try {
      await request.post(`/user-teams/${teamId}/requests/${req.id}/approve`);
      message.success(t('teams.approve_request_success', '已同意 {{name}} 加入', { name: req.name }));
      notifyTeamContextUpdated();
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setActingRowId(null);
    }
  };

  const handleRejectJoinRequest = async (req: TeamJoinRequest) => {
    if (actingRowId !== null) return;
    setActingRowId(req.id);
    try {
      await request.post(`/user-teams/${teamId}/requests/${req.id}/reject`);
      message.success(t('teams.reject_request_success', '已拒绝'));
      notifyTeamContextUpdated();
      await fetchDetail(false);
    } catch {
      // handled by global interceptor
    } finally {
      setActingRowId(null);
    }
  };

  const handleDisband = async () => {
    setDisbanding(true);
    try {
      await request.post(`/user-teams/${teamId}/disband`, {
        content_action: disbandContentAction,
      });
      if (user && user.current_team_id === teamId) {
        setUser({ ...user, current_team_id: 0 });
      }
      notifyTeamContextUpdated();
      message.success(
        disbandContentAction === 'transfer'
          ? t('teams.disband_success_transferred', '团队已解散，团队创作内容已复制到主账号个人空间')
          : t('teams.disband_success_deleted', '团队已解散，团队创作内容正在后台异步彻底清理'),
      );
      navigate('/teams', { replace: true });
    } catch {
      // handled by global interceptor
    } finally {
      setDisbanding(false);
    }
  };

  const modalStyles = useMemo(
    () => ({
      container: {
        padding: 0,
        borderRadius: 8,
        overflow: 'hidden' as const,
        background: p.modalBg,
        border: `1px solid ${p.cardBorder}`,
        boxShadow: p.isLight
          ? '0 20px 48px rgba(0, 0, 0, 0.12)'
          : '0 28px 64px rgba(0, 0, 0, 0.72)',
      },
      body: { padding: 0 },
    }),
    [p],
  );

  const renderInviteMenu = (target: 'code' | 'link', copyValue: string, currentMode: 0 | 1) => {
    const busy = savingModeTarget !== null || rotatingTarget !== null;
    const items: MenuProps['items'] = [
      {
        key: 'copy',
        icon: <Copy size={14} />,
        label: t('common.copy', '复制'),
        disabled: !copyValue,
        onClick: () =>
          void handleCopyText(
            copyValue,
            target === 'code'
              ? t('teams.invite_code_copied', '已复制')
              : t('teams.invite_link_copied', '已复制'),
          ),
      },
      { type: 'divider' },
      {
        key: 'mode-direct',
        icon: <Check size={14} style={{ opacity: currentMode === 0 ? 1 : 0 }} />,
        label: (
          <span style={{ fontWeight: currentMode === 0 ? 600 : 400 }}>
            {t('teams.join_mode_direct', '直接加入')}
          </span>
        ),
        disabled: busy,
        onClick: () => void handleToggleJoinMode(target, 0),
      },
      {
        key: 'mode-approval',
        icon: <Check size={14} style={{ opacity: currentMode === 1 ? 1 : 0 }} />,
        label: (
          <span style={{ fontWeight: currentMode === 1 ? 600 : 400 }}>
            {t('teams.join_mode_approval', '需审核')}
          </span>
        ),
        disabled: busy,
        onClick: () => void handleToggleJoinMode(target, 1),
      },
      { type: 'divider' },
      {
        key: 'rotate',
        icon: <RefreshCw size={14} />,
        label:
          target === 'code'
            ? t('teams.rotate_code_menu', '更换邀请码')
            : t('teams.rotate_link_menu', '更换邀请链接'),
        disabled: busy,
        onClick: () => setConfirmRotateTarget(target),
      },
    ];

    return (
      <Dropdown trigger={['click']} placement="bottomRight" menu={{ items }}>
        <button type="button" className="tm-icon-btn" aria-label={t('common.more', '更多')}>
          <MoreHorizontal size={15} />
        </button>
      </Dropdown>
    );
  };

  return (
    <div className="tm-page-wrap">
      <style>
        {`
          .tm-page-wrap {
            max-width: 1200px;
            margin: 0 auto;
            padding: 10px 0 32px 0;
          }
          .tm-primary-btn {
            height: 30px;
            min-width: 60px;
            padding: 0 14px;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid transparent;
            background: ${p.primaryBg};
            color: ${p.primaryText};
            font-size: 12.5px;
            font-weight: 500;
            line-height: 1;
            cursor: pointer;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
            white-space: nowrap;
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            -webkit-tap-highlight-color: transparent;
          }
          .tm-primary-btn:hover:not(:disabled) { background: ${p.primaryHoverBg}; }
          .tm-primary-btn:active:not(:disabled),
          .tm-outline-btn:active:not(:disabled),
          .tm-danger-btn:active:not(:disabled),
          .tm-icon-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .tm-primary-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tm-outline-btn {
            height: 30px;
            min-width: 60px;
            padding: 0 14px;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid ${p.outlineBorder};
            background: ${p.outlineBg};
            color: ${p.outlineText};
            font-size: 12.5px;
            font-weight: 500;
            line-height: 1;
            cursor: pointer;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
            white-space: nowrap;
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            -webkit-tap-highlight-color: transparent;
          }
          .tm-outline-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
          }
          .tm-outline-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tm-danger-btn {
            height: 30px;
            min-width: 60px;
            padding: 0 14px;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid ${p.dangerBorder};
            background: ${p.dangerBg};
            color: ${p.dangerText};
            font-size: 12.5px;
            font-weight: 500;
            line-height: 1;
            cursor: pointer;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
            white-space: nowrap;
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            -webkit-tap-highlight-color: transparent;
          }
          .tm-danger-btn:hover:not(:disabled) {
            border-color: ${p.outlineHoverBorder};
            background: ${p.outlineHoverBg};
          }
          .tm-danger-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tm-icon-btn {
            width: 30px;
            height: 30px;
            padding: 0;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid ${p.outlineBorder};
            background: ${p.outlineBg};
            color: ${p.outlineText};
            cursor: pointer;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            flex-shrink: 0;
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            -webkit-tap-highlight-color: transparent;
          }
          .tm-icon-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
            color: ${p.textPrimary};
          }
          .tm-icon-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tm-modal-body {
            padding: 20px 22px 16px;
          }
          .tm-modal-footer {
            padding: 12px 22px;
            background: ${p.modalFooterBg};
            border-top: 1px solid ${p.divider};
            display: flex;
            align-items: center;
            justify-content: flex-end;
            gap: 8px;
          }
          .tm-disband-options {
            margin-top: 14px;
            display: flex;
            flex-direction: column;
            gap: 8px;
          }
          .tm-disband-opt {
            width: 100%;
            text-align: left;
            padding: 11px 13px;
            border-radius: 10px;
            border: 1px solid ${p.outlineBorder};
            background: ${p.outlineBg};
            color: ${p.textPrimary};
            cursor: pointer;
            display: flex;
            align-items: flex-start;
            gap: 10px;
            transition: border-color 0.16s ease, background 0.16s ease;
          }
          .tm-disband-opt:hover:not(:disabled) {
            border-color: ${p.outlineHoverBorder};
            background: ${p.outlineHoverBg};
          }
          .tm-disband-opt.is-selected {
            border-color: ${p.textPrimary};
            background: ${p.outlineHoverBg};
          }
          .tm-disband-opt.is-danger.is-selected {
            border-color: ${p.dangerBorder};
            background: ${p.dangerBg};
          }
          .tm-disband-opt:disabled {
            opacity: 0.55;
            cursor: not-allowed;
          }
          .tm-disband-radio {
            width: 15px;
            height: 15px;
            border-radius: 50%;
            border: 1.5px solid ${p.textMuted};
            margin-top: 2px;
            flex-shrink: 0;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            box-sizing: border-box;
          }
          .tm-disband-opt.is-selected .tm-disband-radio {
            border-color: ${p.textPrimary};
          }
          .tm-disband-opt.is-danger.is-selected .tm-disband-radio {
            border-color: ${p.dangerText};
          }
          .tm-disband-radio-dot {
            width: 7px;
            height: 7px;
            border-radius: 50%;
            background: ${p.textPrimary};
          }
          .tm-disband-opt.is-danger.is-selected .tm-disband-radio-dot {
            background: ${p.dangerText};
          }
          .tm-input-box {
            height: 30px;
            border-radius: 8px !important;
          }
          .tm-row {
            padding: 15px 24px;
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 10px;
            flex-wrap: nowrap;
          }
          .tm-label {
            font-size: 13.5px;
            font-weight: 500;
            color: ${p.textSecondary};
            min-width: 96px;
            flex-shrink: 0;
            white-space: nowrap;
          }
          .tm-section-card {
            padding: 16px 24px;
          }
          @media (max-width: 767px) {
            .tm-page-wrap {
              padding: 8px 0 20px 0;
            }
          }
          @media (max-width: 640px) {
            .tm-primary-btn,
            .tm-outline-btn,
            .tm-danger-btn {
              height: 32px;
              min-width: auto;
              padding: 0 12px;
              font-size: 13px;
              border-radius: 8px;
              gap: 5px;
            }
            .tm-icon-btn {
              width: 32px;
              height: 32px;
            }
            .tm-modal-body {
              padding: 16px 16px 14px;
            }
            .tm-modal-footer {
              padding: 10px 16px;
            }
            .tm-input-box {
              height: 32px;
            }
            .tm-row {
              padding: 12px 14px;
              gap: 8px;
            }
            .tm-label {
              font-size: 12.5px;
              min-width: 60px;
            }
            .tm-section-card {
              padding: 12px 14px !important;
            }
          }
        `}
      </style>

      <Spin spinning={loadingDetail}>
        {loadError && !detail ? (
          <div
            style={{
              borderRadius: 8,
              padding: '32px 24px',
              background: p.cardBg,
              border: `1px solid ${p.cardBorder}`,
              textAlign: 'center',
            }}
          >
            <div style={{ fontSize: 15, fontWeight: 600, color: p.textPrimary }}>{loadError}</div>
            <button
              type="button"
              className="tm-primary-btn"
              style={{ marginTop: 14 }}
              onClick={() => navigate('/teams')}
            >
              {t('teams.back_to_teams', '返回团队空间')}
            </button>
          </div>
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            {/* 页头：返回 + 团队信息 + 进入空间 */}
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, marginBottom: 4 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                <button
                  type="button"
                  className="tm-outline-btn"
                  aria-label={t('common.back', '返回')}
                  style={{ width: 32, minWidth: 32, height: 32, padding: 0, flexShrink: 0 }}
                  onClick={() => navigate('/teams')}
                >
                  <ArrowLeft size={15} />
                </button>
                <div
                  style={{
                    width: 32,
                    height: 32,
                    borderRadius: 8,
                    background: p.iconBoxBg,
                    border: `1px solid ${p.iconBoxBorder}`,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    fontSize: 14,
                    fontWeight: 600,
                    color: p.textPrimary,
                    flexShrink: 0,
                  }}
                >
                  {getInitialMark(detail?.name || t('teams.team_fallback', '团队'))}
                </div>
                <h1
                  style={{
                    margin: 0,
                    fontSize: 22,
                    fontWeight: 700,
                    letterSpacing: '-0.025em',
                    color: p.textPrimary,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    maxWidth: 480,
                    lineHeight: 1.25,
                    minWidth: 0,
                  }}
                >
                  {detail?.name || `#${teamId}`}
                </h1>
              </div>
              <button
                type="button"
                className="tm-outline-btn"
                disabled={enteringSpace || disbanding || !detail}
                style={{ flexShrink: 0 }}
                onClick={() => void handleEnterTeamSpace()}
              >
                <LogIn size={13} />
                {enteringSpace
                  ? t('teams.entering_member_space', '进入中...')
                  : t('teams.enter_space_btn', '进入空间')}
              </button>
            </div>

            {/* 待审核入团申请（有申请时置顶展示） */}
            {joinRequests.length > 0 && (
              <div
                className="tm-section-card"
                style={{
                  borderRadius: 8,
                  background: p.cardBg,
                  border: `1px solid ${p.cardBorder}`,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 10,
                }}
              >
                <div style={{ fontSize: 13.5, fontWeight: 600, color: p.textPrimary }}>
                  {t('teams.pending_requests_count', '入团申请 ({{count}})', { count: joinRequests.length })}
                </div>
                <div
                  style={{
                    borderRadius: 6,
                    border: `1px solid ${p.cardBorder}`,
                    background: p.subtleBg,
                    overflow: 'hidden',
                  }}
                >
                  {joinRequests.map((req, idx) => (
                    <div
                      key={req.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 8,
                        padding: '9px 12px',
                        borderTop: idx === 0 ? 'none' : `1px solid ${p.divider}`,
                        flexWrap: 'nowrap',
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                        <div
                          style={{
                            width: 32,
                            height: 32,
                            borderRadius: '50%',
                            background: p.iconBoxBg,
                            border: `1px solid ${p.iconBoxBorder}`,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            fontSize: 13,
                            fontWeight: 600,
                            color: p.textPrimary,
                            flexShrink: 0,
                          }}
                        >
                          {getInitialMark(req.name)}
                        </div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0, flex: 1 }}>
                          <span
                            style={{
                              fontSize: 13.5,
                              fontWeight: 500,
                              color: p.textPrimary,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                            }}
                          >
                            {req.name}
                          </span>
                          <span
                            style={{
                              fontSize: 11,
                              lineHeight: '18px',
                              padding: '0 6px',
                              borderRadius: 4,
                              background: p.badgeBg,
                              border: `1px solid ${p.badgeBorder}`,
                              color: p.badgeText,
                              whiteSpace: 'nowrap',
                              flexShrink: 0,
                            }}
                          >
                            {req.channel === 'link'
                              ? t('teams.request_channel_link', '邀请链接')
                              : t('teams.request_channel_code', '邀请码')}
                          </span>
                        </div>
                      </div>

                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                        <Dropdown
                          trigger={['click']}
                          placement="bottomRight"
                          menu={{
                            items: [
                              {
                                key: 'approve',
                                icon: <Check size={14} />,
                                label: t('header.approve', '同意'),
                                disabled: actingRowId !== null,
                                onClick: () => void handleApproveJoinRequest(req),
                              },
                              { type: 'divider' },
                              {
                                key: 'reject',
                                icon: <X size={14} />,
                                label: t('header.reject', '拒绝'),
                                disabled: actingRowId !== null,
                                onClick: () => void handleRejectJoinRequest(req),
                              },
                            ],
                          }}
                        >
                          <button
                            type="button"
                            className="tm-icon-btn"
                            aria-label={t('common.more', '更多')}
                            disabled={actingRowId !== null}
                          >
                            <MoreHorizontal size={15} />
                          </button>
                        </Dropdown>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* 1. 基础设置与成员邀请 */}
            <div
              style={{
                borderRadius: 8,
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
                overflow: 'hidden',
              }}
            >
              {/* 团队名称 */}
              <div className="tm-row">
                <span className="tm-label">
                  {t('teams.team_name_label', '团队名称')}
                </span>
                <div
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                    gap: 8,
                    flex: 1,
                    minWidth: 0,
                  }}
                >
                  <span
                    style={{
                      fontSize: 13.5,
                      fontWeight: 500,
                      color: p.textPrimary,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                      minWidth: 0,
                    }}
                  >
                    {detail?.name || '—'}
                  </span>
                  <Dropdown
                    trigger={['click']}
                    placement="bottomRight"
                    menu={{
                      items: [
                        {
                          key: 'edit',
                          icon: <Pencil size={14} />,
                          label: t('teams.rename_team_title', '修改团队名称'),
                          onClick: () => {
                            setTeamNameDraft(detail?.name || '');
                            setEditingName(true);
                          },
                        },
                        { type: 'divider' },
                        {
                          key: 'disband',
                          icon: <Trash2 size={14} />,
                          label: disbanding
                            ? t('teams.disbanding', '解散中...')
                            : t('teams.disband_btn', '解散团队'),
                          disabled: disbanding,
                          onClick: () => {
                            setDisbandContentAction('transfer');
                            setDisbandConfirmOpen(true);
                          },
                        },
                      ],
                    }}
                  >
                    <button
                      type="button"
                      className="tm-icon-btn"
                      aria-label={t('common.more', '更多')}
                    >
                      <MoreHorizontal size={15} />
                    </button>
                  </Dropdown>
                </div>
              </div>

              {/* 邀请码（独立成行） */}
              <div className="tm-row" style={{ borderTop: `1px solid ${p.divider}` }}>
                <span className="tm-label">
                  {t('teams.team_invite_code_short', '邀请码')}
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, flexWrap: 'nowrap', minWidth: 0 }}>
                  <div
                    className="tm-input-box"
                    style={{
                      flex: 1,
                      minWidth: 0,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 6,
                      padding: '0 8px 0 10px',
                      borderRadius: 6,
                      background: p.inputBg,
                      border: `1px solid ${p.inputBorder}`,
                    }}
                  >
                    <span
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: 12.5,
                        fontWeight: 500,
                        letterSpacing: '0.02em',
                        color: p.textPrimary,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                      }}
                    >
                      {currentCode}
                    </span>
                    <span
                      style={{
                        fontSize: 11,
                        lineHeight: '19px',
                        padding: '0 6px',
                        borderRadius: 4,
                        background:
                          codeJoinApproval === 1
                            ? p.iconBoxBg
                            : p.badgeBg,
                        color:
                          codeJoinApproval === 1
                            ? p.textPrimary
                            : p.textSecondary,
                        whiteSpace: 'nowrap',
                        flexShrink: 0,
                      }}
                    >
                      {codeJoinApproval === 1
                        ? t('teams.join_mode_approval', '需审核')
                        : t('teams.join_mode_direct', '直接加入')}
                    </span>
                  </div>
                  {renderInviteMenu('code', currentCode, codeJoinApproval)}
                </div>
              </div>

              {/* 邀请链接（独立成行） */}
              <div className="tm-row" style={{ borderTop: `1px solid ${p.divider}` }}>
                <span className="tm-label">
                  {t('teams.member_invite_link_short', '邀请链接')}
                </span>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, flexWrap: 'nowrap', minWidth: 0 }}>
                  <div
                    className="tm-input-box"
                    style={{
                      flex: 1,
                      minWidth: 0,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 6,
                      padding: '0 8px 0 10px',
                      borderRadius: 6,
                      background: p.inputBg,
                      border: `1px solid ${p.inputBorder}`,
                    }}
                  >
                    <span
                      style={{
                        flex: 1,
                        minWidth: 0,
                        fontSize: 12.5,
                        color: p.textPrimary,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                      }}
                    >
                      {inviteLink}
                    </span>
                    <span
                      style={{
                        fontSize: 11,
                        lineHeight: '19px',
                        padding: '0 6px',
                        borderRadius: 4,
                        background:
                          linkJoinApproval === 1
                            ? p.iconBoxBg
                            : p.badgeBg,
                        color:
                          linkJoinApproval === 1
                            ? p.textPrimary
                            : p.textSecondary,
                        whiteSpace: 'nowrap',
                        flexShrink: 0,
                      }}
                    >
                      {linkJoinApproval === 1
                        ? t('teams.join_mode_approval', '需审核')
                        : t('teams.join_mode_direct', '直接加入')}
                    </span>
                  </div>
                  {renderInviteMenu('link', inviteLink, linkJoinApproval)}
                </div>
              </div>

              {/* 定向邀请成员 */}
              <div
                className="tm-section-card"
                style={{
                  borderTop: `1px solid ${p.divider}`,
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 10,
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'nowrap' }}>
                  <span className="tm-label">
                    {t('teams.invite_member_short', '邀请成员')}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, flex: 1, minWidth: 0, flexWrap: 'nowrap' }}>
                    <div
                      style={{
                        flex: 1,
                        minWidth: 0,
                        position: 'relative',
                        display: 'flex',
                        alignItems: 'center',
                      }}
                    >
                      {inviteTarget.includes('@') ? (
                        <Mail
                          size={13.5}
                          style={{
                            position: 'absolute',
                            left: 9,
                            color: p.textMuted,
                            pointerEvents: 'none',
                          }}
                        />
                      ) : (
                        <UserPlus
                          size={13.5}
                          style={{
                            position: 'absolute',
                            left: 9,
                            color: p.textMuted,
                            pointerEvents: 'none',
                          }}
                        />
                      )}
                      <input
                        type="text"
                        className="tm-input-box"
                        value={inviteTarget}
                        disabled={teamFull}
                        placeholder={
                          teamFull
                            ? (maxMembers ?? 0) <= 1
                              ? t('teams.invite_disabled_by_level', '不可邀请成员')
                              : t('teams.invite_full_placeholder', '人数已满 ({{count}}/{{max}})', {
                                  count: members.length,
                                  max: maxMembers,
                                })
                            : t('teams.invite_auto_placeholder', '输入用户 UID 或邮箱')
                        }
                        onChange={(e) => setInviteTarget(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' && !teamFull && inviteTarget.trim()) {
                            void handleSendInvite();
                          }
                        }}
                        style={{
                          width: '100%',
                          padding: '0 10px 0 28px',
                          borderRadius: 6,
                          border: `1px solid ${p.inputBorder}`,
                          background: p.inputBg,
                          color: p.textPrimary,
                          fontSize: 12.5,
                          outline: 'none',
                          opacity: teamFull ? 0.6 : 1,
                        }}
                      />
                    </div>

                    <button
                      type="button"
                      className="tm-primary-btn"
                      disabled={teamFull || !inviteTarget.trim() || sendingInvite}
                      onClick={() => void handleSendInvite()}
                    >
                      <Send size={13} />
                      {sendingInvite ? t('teams.sending_invite', '发送中...') : t('teams.send_invite_btn', '发送邀请')}
                    </button>
                  </div>
                </div>

                {invitedUsers.length > 0 && (
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 6, marginTop: 2 }}>
                    <span style={{ fontSize: 12, fontWeight: 500, color: p.textSecondary }}>
                      {t('teams.invited_users_short', '已邀记录 ({{count}})', { count: invitedUsers.length })}
                    </span>
                    <div
                      style={{
                        borderRadius: 6,
                        border: `1px solid ${p.cardBorder}`,
                        background: p.subtleBg,
                        overflow: 'hidden',
                      }}
                    >
                      {invitedUsers.map((inv, idx) => (
                        <div
                          key={inv.id}
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'space-between',
                            gap: 8,
                            padding: '10px 14px',
                            borderTop: idx === 0 ? 'none' : `1px solid ${p.divider}`,
                            flexWrap: 'nowrap',
                          }}
                        >
                          <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                            <div
                              style={{
                                width: 32,
                                height: 32,
                                borderRadius: '50%',
                                background: p.iconBoxBg,
                                border: `1px solid ${p.iconBoxBorder}`,
                                display: 'flex',
                                alignItems: 'center',
                                justifyContent: 'center',
                                fontSize: 13,
                                fontWeight: 600,
                                color: p.textPrimary,
                                flexShrink: 0,
                              }}
                            >
                              {getInitialMark(inv.name)}
                            </div>
                            <div style={{ minWidth: 0, flex: 1 }}>
                              <div
                                style={{
                                  fontSize: 13.5,
                                  fontWeight: 500,
                                  color: p.textPrimary,
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {inv.name}
                              </div>
                              <div
                                style={{
                                  fontSize: 12,
                                  color: p.textSecondary,
                                  overflow: 'hidden',
                                  textOverflow: 'ellipsis',
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {inv.email || (inv.uid ? `UID: ${inv.uid}` : '')}
                              </div>
                            </div>
                          </div>

                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0, flexWrap: 'nowrap' }}>
                            {inv.status === 'pending' && (
                              <>
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    gap: 4,
                                    height: 24,
                                    fontSize: 12,
                                    padding: '0 8px',
                                    borderRadius: 5,
                                    background: p.badgeBg,
                                    border: `1px solid ${p.badgeBorder}`,
                                    color: p.textSecondary,
                                    fontWeight: 500,
                                  }}
                                >
                                  <Clock size={12} />
                                  {t('teams.invite_status_pending', '待确认')}
                                </span>
                                <Dropdown
                                  trigger={['click']}
                                  placement="bottomRight"
                                  menu={{
                                    items: [
                                      ...(inv.channel === 'email' && emailSupported
                                        ? [
                                            {
                                              key: 'resend',
                                              icon: <RefreshCw size={14} />,
                                              label: t('teams.resend_btn', '重发'),
                                              disabled: actingRowId !== null,
                                              onClick: () => void handleResendInvite(inv),
                                            },
                                            { type: 'divider' as const },
                                          ]
                                        : []),
                                      {
                                        key: 'revoke',
                                        icon: <X size={14} />,
                                        label: t('teams.revoke_btn', '撤回'),
                                        disabled: actingRowId !== null,
                                        onClick: () => void handleCancelInvite(inv),
                                      },
                                    ],
                                  }}
                                >
                                  <button
                                    type="button"
                                    className="tm-icon-btn"
                                    aria-label={t('common.more', '更多')}
                                    disabled={actingRowId !== null}
                                  >
                                    <MoreHorizontal size={15} />
                                  </button>
                                </Dropdown>
                              </>
                            )}

                            {inv.status === 'declined' && (
                              <>
                                <span
                                  style={{
                                    display: 'inline-flex',
                                    alignItems: 'center',
                                    height: 24,
                                    fontSize: 12,
                                    padding: '0 8px',
                                    borderRadius: 5,
                                    background: p.dangerBg,
                                    border: `1px solid ${p.dangerBorder}`,
                                    color: p.dangerText,
                                    fontWeight: 500,
                                  }}
                                >
                                  {t('teams.invite_status_declined', '已拒绝')} · {formatDeclineRemain(inv.remain_hours)}
                                </span>
                                <Dropdown
                                  trigger={['click']}
                                  placement="bottomRight"
                                  menu={{
                                    items: [
                                      {
                                        key: 'reinvite',
                                        icon: <RefreshCw size={14} />,
                                        label: t('teams.reinvite_btn', '重邀'),
                                        disabled: actingRowId !== null,
                                        onClick: () => void handleResendInvite(inv),
                                      },
                                    ],
                                  }}
                                >
                                  <button
                                    type="button"
                                    className="tm-icon-btn"
                                    aria-label={t('common.more', '更多')}
                                    disabled={actingRowId !== null}
                                  >
                                    <MoreHorizontal size={15} />
                                  </button>
                                </Dropdown>
                              </>
                            )}

                            {inv.status === 'joined' && (
                              <span
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  height: 24,
                                  fontSize: 12,
                                  padding: '0 8px',
                                  borderRadius: 5,
                                  background: p.badgeBg,
                                  border: `1px solid ${p.badgeBorder}`,
                                  color: p.textPrimary,
                                  fontWeight: 500,
                                }}
                              >
                                <Check size={12} />
                                {t('teams.invite_status_joined', '已加入')}
                              </span>
                            )}
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>

            {/* 2. 成员与权限配额（团队默认模型权限 + 个人模型权限 + 消费限额 + 移除） */}
            <div
              className="tm-section-card"
              style={{
                borderRadius: 8,
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
              }}
            >
              <TeamMembersQuotaSection
                teamId={teamId}
                members={members}
                maxMembers={maxMembers}
                palette={p}
                currencySymbol={currencySymbol}
                availableModels={availableModels}
                loadingAvailableModels={loadingModels}
                teamModelLimitEnabled={savedTeamLimitEnabled}
                teamAllowedModels={savedTeamAllowedModels}
                onEnterTeamSpace={handleEnterTeamSpace}
                enteringTeamSpace={enteringSpace}
                onRefreshDetail={() => fetchDetail(false)}
                onMemberRemoved={async () => {
                  notifyTeamContextUpdated();
                  await fetchDetail(false);
                }}
              />
            </div>
          </div>
        )}
      </Spin>

      {/* 修改团队名称弹窗 */}
      <Modal
        open={editingName}
        onCancel={() => {
          if (!renaming) {
            setTeamNameDraft(detail?.name || '');
            setEditingName(false);
          }
        }}
        footer={null}
        closable={false}
        centered
        width="min(400px, calc(100vw - 24px))"
        destroyOnHidden
        styles={modalStyles}
      >
        <div className="tm-modal-body">
          <h3
            style={{
              margin: 0,
              fontSize: 16,
              fontWeight: 600,
              color: p.textPrimary,
              letterSpacing: '-0.01em',
            }}
          >
            {t('teams.rename_team_title', '修改团队名称')}
          </h3>
          <input
            type="text"
            maxLength={32}
            autoFocus
            value={teamNameDraft}
            onChange={(e) => setTeamNameDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') void handleRename();
              if (e.key === 'Escape' && !renaming) {
                setTeamNameDraft(detail?.name || '');
                setEditingName(false);
              }
            }}
            placeholder={t('teams.team_name_placeholder_short', '输入团队名称')}
            style={{
              width: '100%',
              marginTop: 14,
              height: 36,
              padding: '0 10px',
              boxSizing: 'border-box',
              borderRadius: 8,
              border: `1px solid ${p.inputBorder}`,
              background: p.inputBg,
              color: p.textPrimary,
              fontSize: 13,
              outline: 'none',
            }}
          />
        </div>
        <div className="tm-modal-footer">
          <button
            type="button"
            className="tm-outline-btn"
            disabled={renaming}
            onClick={() => {
              setTeamNameDraft(detail?.name || '');
              setEditingName(false);
            }}
          >
            {t('common.cancel', '取消')}
          </button>
          <button
            type="button"
            className="tm-primary-btn"
            disabled={renaming || !teamNameDraft.trim()}
            onClick={() => void handleRename()}
          >
            {renaming ? t('notifications.saving', '保存中...') : t('common.save', '保存')}
          </button>
        </div>
      </Modal>

      {/* 更换邀请码 / 邀请链接二次确认弹窗 */}
      <Modal
        open={confirmRotateTarget !== null}
        onCancel={() => {
          if (rotatingTarget === null) setConfirmRotateTarget(null);
        }}
        footer={null}
        closable={false}
        centered
        width="min(400px, calc(100vw - 24px))"
        destroyOnHidden
        styles={modalStyles}
      >
        {confirmRotateTarget && (
          <>
            <div className="tm-modal-body">
              <h3
                style={{
                  margin: 0,
                  fontSize: 16,
                  fontWeight: 600,
                  color: p.textPrimary,
                  letterSpacing: '-0.01em',
                }}
              >
                {confirmRotateTarget === 'code'
                  ? t('teams.rotate_code_confirm_title', '作废当前团队邀请码并重新生成？')
                  : t('teams.rotate_link_confirm_title', '作废当前成员邀请链接并重新生成？')}
              </h3>
              <p style={{ margin: '10px 0 0', fontSize: 13, color: p.textSecondary, lineHeight: 1.55 }}>
                {confirmRotateTarget === 'code'
                  ? t('teams.rotate_code_confirm_desc', '更换后旧邀请码立即失效，不影响成员邀请链接与已发出的定向邀请。')
                  : t('teams.rotate_link_confirm_desc', '更换后旧邀请链接立即失效，不影响团队邀请码与已发出的定向邀请。')}
              </p>
            </div>
            <div className="tm-modal-footer">
              <button
                type="button"
                className="tm-outline-btn"
                disabled={rotatingTarget !== null}
                onClick={() => setConfirmRotateTarget(null)}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="tm-danger-btn"
                disabled={rotatingTarget !== null}
                onClick={() => void handleRotateInvite(confirmRotateTarget)}
              >
                <RefreshCw size={13} />
                {t('teams.confirm_rotate_btn', '确认更换')}
              </button>
            </div>
          </>
        )}
      </Modal>

      {/* 解散团队二次确认弹窗（可选复制内容到主账号或异步硬删除） */}
      <Modal
        open={disbandConfirmOpen}
        onCancel={() => {
          if (!disbanding) setDisbandConfirmOpen(false);
        }}
        footer={null}
        closable={false}
        centered
        width="min(460px, calc(100vw - 24px))"
        destroyOnHidden
        styles={modalStyles}
      >
        <div className="tm-modal-body">
          <h3
            style={{
              margin: 0,
              fontSize: 16,
              fontWeight: 600,
              color: p.textPrimary,
              letterSpacing: '-0.01em',
            }}
          >
            {t('teams.disband_confirm_title', '确认解散团队「{{name}}」？', { name: detail?.name || '' })}
          </h3>
          <p style={{ margin: '10px 0 0', fontSize: 13, color: p.textSecondary, lineHeight: 1.55 }}>
            {t(
              'teams.disband_confirm_short',
              '解散后团队令牌将立即停用且成员无法访问，请选择如何处理该团队的创作中心2026内容：',
            )}
          </p>
          <div className="tm-disband-options" role="radiogroup">
            <button
              type="button"
              role="radio"
              aria-checked={disbandContentAction === 'transfer'}
              disabled={disbanding}
              className={`tm-disband-opt${disbandContentAction === 'transfer' ? ' is-selected' : ''}`}
              onClick={() => setDisbandContentAction('transfer')}
            >
              <span className="tm-disband-radio">
                {disbandContentAction === 'transfer' && <span className="tm-disband-radio-dot" />}
              </span>
              <span style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
                <span style={{ fontSize: 13.5, fontWeight: 600, color: p.textPrimary, lineHeight: 1.35 }}>
                  {t('teams.disband_opt_transfer_title', '复制内容到我的主账号')}
                </span>
                <span style={{ fontSize: 12, color: p.textSecondary, lineHeight: 1.5 }}>
                  {t(
                    'teams.disband_opt_transfer_desc',
                    '将团队空间内的作品、上传素材、工作流与 AI 对话归并复制到主账号个人空间，解散后仍可正常管理',
                  )}
                </span>
              </span>
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={disbandContentAction === 'delete'}
              disabled={disbanding}
              className={`tm-disband-opt is-danger${disbandContentAction === 'delete' ? ' is-selected' : ''}`}
              onClick={() => setDisbandContentAction('delete')}
            >
              <span className="tm-disband-radio">
                {disbandContentAction === 'delete' && <span className="tm-disband-radio-dot" />}
              </span>
              <span style={{ display: 'flex', flexDirection: 'column', gap: 3, minWidth: 0 }}>
                <span
                  style={{
                    fontSize: 13.5,
                    fontWeight: 600,
                    color: disbandContentAction === 'delete' ? p.dangerText : p.textPrimary,
                    lineHeight: 1.35,
                  }}
                >
                  {t('teams.disband_opt_delete_title', '直接硬删除全部团队内容')}
                </span>
                <span style={{ fontSize: 12, color: p.textSecondary, lineHeight: 1.5 }}>
                  {t(
                    'teams.disband_opt_delete_desc',
                    '解散后由后台异步彻底硬删除该团队全部作品、工作流、AI 对话与云端文件，不可恢复并立即释放存储配额',
                  )}
                </span>
              </span>
            </button>
          </div>
        </div>
        <div className="tm-modal-footer">
          <button
            type="button"
            className="tm-outline-btn"
            disabled={disbanding}
            onClick={() => setDisbandConfirmOpen(false)}
          >
            {t('common.cancel', '取消')}
          </button>
          <button
            type="button"
            className={disbandContentAction === 'delete' ? 'tm-danger-btn' : 'tm-primary-btn'}
            disabled={disbanding}
            onClick={() => void handleDisband()}
          >
            {disbandContentAction === 'delete' ? <Trash2 size={13} /> : <Copy size={13} />}
            {disbanding
              ? t('teams.disbanding', '解散中...')
              : disbandContentAction === 'delete'
                ? t('teams.confirm_disband_delete_btn', '确认硬删除并解散')
                : t('teams.confirm_disband_transfer_btn', '确认复制并解散')}
          </button>
        </div>
      </Modal>
    </div>
  );
};

export default TeamManagePage;
