/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { Dropdown, Modal, Spin, Tooltip, message } from 'antd';
import {
  BarChart3,
  Check,
  Clock,
  Info,
  LogIn,
  LogOut,
  MoreHorizontal,
  Plus,
  Settings,
  Share2,
  Shield,
  ShieldCheck,
  UserPlus,
  Users,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import {
  TEAM_CONTEXT_UPDATED_EVENT,
  enterTeamSpaceContext,
  fetchTeamContext,
  notifyTeamContextUpdated,
} from '../../utils/teamContext';
import useAuthStore from '../../store/auth';
import { useThemeStore } from '../../store/theme';
import PageHeader from '../../components/PageHeader';
import {
  buildPalette,
  getInitialMark,
} from './shared';

interface TeamRow {
  id: number;
  name: string;
  role: string;
  invite_code: string;
  invite_link_code?: string;
  join_approval?: number;
  link_join_approval?: number;
  member_count: number;
  pending_request_count?: number;
}

interface PendingInviteRow {
  id: number;
  team_id: number;
  team_name: string;
  code: string;
  inviter_name: string;
  created_at: string;
}

interface OutgoingRequestRow {
  id: number;
  team_id: number;
  team_name: string;
  owner_name: string;
  created_at: string;
}

interface ContextBody {
  team_enabled: boolean;
  max_owned: number;
  max_joined: number;
  owned_count: number;
  joined_count: number;
  current_team_id?: number;
  teams: TeamRow[];
  pending_invites?: PendingInviteRow[];
  outgoing_requests?: OutgoingRequestRow[];
}

function extractInviteCode(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return '';
  try {
    if (trimmed.includes('code=')) {
      const qIndex = trimmed.indexOf('?');
      const search = qIndex >= 0 ? trimmed.slice(qIndex) : `?${trimmed}`;
      const params = new URLSearchParams(search);
      const code = params.get('code');
      if (code && code.trim()) return code.trim();
    }
  } catch {
    // fallback to raw string
  }
  return trimmed;
}

const FEATURES = [
  {
    icon: Users,
    titleKey: 'teams.feat_collab_title',
    title: '成员协作',
    descKey: 'teams.feat_collab_desc',
    desc: '通过链接或账号快速邀请成员加入',
  },
  {
    icon: BarChart3,
    titleKey: 'teams.feat_usage_title',
    title: '用量总览',
    descKey: 'teams.feat_usage_desc',
    desc: '创建者可汇总查看全员调用与消耗',
  },
  {
    icon: Shield,
    titleKey: 'teams.feat_quota_title',
    title: '额度管控',
    descKey: 'teams.feat_quota_desc',
    desc: '共享创建者余额，支持按日/周/月设限',
  },
  {
    icon: Share2,
    titleKey: 'teams.feat_isolation_title',
    title: '数据隔离',
    descKey: 'teams.feat_isolation_desc',
    desc: '团队令牌、日志与作品独立隔离',
  },
];

const TeamsPage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { user, setUser } = useAuthStore();
  const { themeMode } = useThemeStore();
  const p = useMemo(() => buildPalette(themeMode === 'light'), [themeMode]);

  const [ctx, setCtx] = useState<ContextBody | null>(null);
  const [loading, setLoading] = useState(true);
  const [enteringId, setEnteringId] = useState<number | null>(null);
  const [leavingId, setLeavingId] = useState<number | null>(null);
  const [leaveTarget, setLeaveTarget] = useState<TeamRow | null>(null);
  const [actingInviteId, setActingInviteId] = useState<number | null>(null);
  const [cancelingReqId, setCancelingReqId] = useState<number | null>(null);

  const [createOpen, setCreateOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [teamName, setTeamName] = useState('');
  const [nameFocused, setNameFocused] = useState(false);

  const [joining, setJoining] = useState(false);
  const [inviteInput, setInviteInput] = useState('');
  const [joinFocused, setJoinFocused] = useState(false);

  const load = useCallback(async (force = true) => {
    try {
      const res = (await fetchTeamContext(force)) as ContextBody;
      setCtx(res);
    } catch {
      // handled by global interceptor
    } finally {
      setLoading(false);
    }
  }, []);

  const syncAfterMutation = useCallback(async () => {
    notifyTeamContextUpdated();
    await load(false);
  }, [load]);

  useEffect(() => {
    void load(true);
  }, [load]);

  useEffect(() => {
    const onExternalUpdate = () => {
      void load(false);
    };
    window.addEventListener(TEAM_CONTEXT_UPDATED_EVENT, onExternalUpdate);
    return () => window.removeEventListener(TEAM_CONTEXT_UPDATED_EVENT, onExternalUpdate);
  }, [load]);

  const openCreateModal = () => {
    setTeamName('');
    setNameFocused(false);
    setCreateOpen(true);
  };

  const closeNameModal = () => {
    if (creating) return;
    setCreateOpen(false);
    setNameFocused(false);
  };

  const handleSubmitTeamName = async () => {
    const trimmed = teamName.trim();
    if (!trimmed || creating) return;
    setCreating(true);
    try {
      await request.post('/user-teams', { name: trimmed });
      message.success(t('teams.created_success', '团队已创建'));
      setTeamName('');
      setCreateOpen(false);
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setCreating(false);
    }
  };

  const handleJoinTeam = async () => {
    const code = extractInviteCode(inviteInput);
    if (!code || joining) return;
    setJoining(true);
    try {
      const res = await (request.post('/user-teams/join', { code }) as Promise<{
        id: number;
        name?: string;
        joined?: boolean;
        status?: string;
      }>);
      setInviteInput('');
      if (res?.joined === false || res?.status === 'pending_approval') {
        message.success(
          t('teams.join_request_pending_short', '已提交加入「{{name}}」的申请，等待创建者同意', {
            name: res?.name || t('teams.team_fallback', '团队'),
          }),
        );
      } else {
        message.success(
          t('teams.joined_team_name', '已加入「{{name}}」', {
            name: res?.name || t('teams.team_fallback', '团队'),
          }),
        );
      }
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setJoining(false);
    }
  };

  const handleEnterTeamSpace = async (teamId: number) => {
    if (enteringId !== null) return;
    setEnteringId(teamId);
    try {
      await enterTeamSpaceContext(teamId, () => navigate('/dashboard'), ctx?.current_team_id);
    } catch {
      // handled by global interceptor
    } finally {
      setEnteringId(null);
    }
  };

  const handleLeaveTeam = async (teamId: number) => {
    setLeavingId(teamId);
    try {
      await request.post(`/user-teams/${teamId}/leave`);
      if (user && user.current_team_id === teamId) {
        setUser({ ...user, current_team_id: 0 }, Boolean(sessionStorage.getItem('token')));
      }
      setLeaveTarget(null);
      message.success(t('teams.left_team_short', '已退出团队'));
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setLeavingId(null);
    }
  };

  const handleAcceptReceivedInvite = async (inv: PendingInviteRow) => {
    if (actingInviteId !== null) return;
    setActingInviteId(inv.id);
    try {
      const res = await (request.post('/user-teams/join', { code: inv.code }) as Promise<{ name?: string }>);
      message.success(
        t('teams.joined_team_name', '已加入「{{name}}」', {
          name: res?.name || inv.team_name,
        }),
      );
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setActingInviteId(null);
    }
  };

  const handleDeclineReceivedInvite = async (inviteId: number) => {
    if (actingInviteId !== null) return;
    setActingInviteId(inviteId);
    try {
      await request.post(`/user-teams/invites/${inviteId}/decline`);
      message.success(t('header.team_invite_declined', '已拒绝该团队邀请'));
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setActingInviteId(null);
    }
  };

  const handleCancelMyRequest = async (reqId: number) => {
    if (cancelingReqId !== null) return;
    setCancelingReqId(reqId);
    try {
      await request.post(`/user-teams/requests/${reqId}/cancel`);
      message.success(t('teams.request_withdrawn', '已撤回入团申请'));
      await syncAfterMutation();
    } catch {
      // handled by global interceptor
    } finally {
      setCancelingReqId(null);
    }
  };

  const owned = useMemo(() => (ctx?.teams || []).filter((t) => t.role === 'owner'), [ctx]);
  const joined = useMemo(() => (ctx?.teams || []).filter((t) => t.role !== 'owner'), [ctx]);
  const pendingInvites = useMemo(() => ctx?.pending_invites || [], [ctx]);
  const outgoingRequests = useMemo(() => ctx?.outgoing_requests || [], [ctx]);
  const manageOnly = Boolean(ctx && !ctx.team_enabled && owned.length > 0);
  const canCreate = Boolean(ctx?.team_enabled && ctx.owned_count < ctx.max_owned);
  const canJoin = Boolean(ctx?.team_enabled && ctx.joined_count < ctx.max_joined);
  const parsedCode = extractInviteCode(inviteInput);

  return (
    <div className="ts-page-wrap">
      <style>
        {`
          .ts-page-wrap {
            max-width: 1200px;
            margin: 0 auto;
            padding: 10px 0 32px 0;
          }
          .ts-primary-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            white-space: nowrap;
            user-select: none;
            -webkit-tap-highlight-color: transparent;
          }
          .ts-primary-btn:hover:not(:disabled) {
            background: ${p.primaryHoverBg};
          }
          .ts-primary-btn:active:not(:disabled),
          .ts-outline-btn:active:not(:disabled),
          .ts-danger-btn:active:not(:disabled),
          .ts-ghost-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .ts-primary-btn:disabled {
            opacity: 0.55;
            cursor: not-allowed;
          }
          .ts-outline-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            white-space: nowrap;
            user-select: none;
            -webkit-tap-highlight-color: transparent;
          }
          .ts-outline-btn:hover:not(:disabled),
          .ts-outline-btn.is-active:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
            color: ${p.textPrimary};
          }
          .ts-outline-btn:disabled {
            opacity: 0.55;
            cursor: not-allowed;
          }
          .ts-icon-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            width: 30px;
            height: 30px;
            padding: 0;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid ${p.outlineBorder};
            background: ${p.outlineBg};
            color: ${p.outlineText};
            cursor: pointer;
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            user-select: none;
            -webkit-tap-highlight-color: transparent;
          }
          .ts-icon-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
            color: ${p.textPrimary};
          }
          .ts-icon-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .ts-icon-btn:disabled {
            opacity: 0.55;
            cursor: not-allowed;
          }
          .ts-danger-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
            white-space: nowrap;
            -webkit-tap-highlight-color: transparent;
          }
          .ts-danger-btn:hover:not(:disabled) {
            border-color: ${p.outlineHoverBorder};
            background: ${p.outlineHoverBg};
          }
          .ts-danger-btn:disabled {
            opacity: 0.55;
            cursor: not-allowed;
          }
          .ts-ghost-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            height: 30px;
            min-width: 60px;
            padding: 0 14px;
            box-sizing: border-box;
            border-radius: 8px;
            border: 1px solid ${p.outlineBorder};
            background: ${p.outlineBg};
            color: ${p.textPrimary};
            font-size: 12.5px;
            font-weight: 500;
            cursor: pointer;
            transition: border-color 0.18s ease, background 0.18s ease, transform 0.12s ease;
          }
          .ts-ghost-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
          }
          .ts-workspace-row {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 16px;
            padding: 16px 24px;
            border-radius: 8px;
            background: ${p.cardBg};
            border: 1px solid ${p.cardBorder};
            transition: border-color 0.18s ease, background 0.18s ease;
          }
          .ts-workspace-row:hover {
            background: ${p.cardHoverBg};
            border-color: ${p.cardHoverBorder};
          }
          .ts-hero-card {
            padding: 16px 24px;
          }
          .ts-features-grid {
            display: grid;
            grid-template-columns: repeat(4, minmax(0, 1fr));
            column-gap: 20px;
            row-gap: 12px;
          }
          .ts-modal-body {
            padding: 24px 26px 20px;
          }
          .ts-modal-footer {
            padding: 12px 26px;
          }
          .ts-modal-badge-box {
            width: 60px;
            height: 60px;
            font-size: 21px;
          }
          .ts-team-left {
            display: flex;
            align-items: center;
            gap: 14px;
            min-width: 0;
            flex: 1;
          }
          .ts-team-avatar {
            width: 40px;
            height: 40px;
            border-radius: 8px;
            font-size: 15px;
          }
          .ts-team-meta-row {
            display: flex;
            align-items: center;
            gap: 8px;
            flex-wrap: nowrap;
            min-width: 0;
          }
          .ts-team-name {
            font-size: 15px;
            font-weight: 600;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
            min-width: 0;
            flex: 0 1 auto;
          }
          .ts-team-badge {
            font-size: 11.5px;
            line-height: 18px;
            padding: 0 7px;
            border-radius: 4px;
            white-space: nowrap;
            flex-shrink: 0;
          }
          .ts-join-inline-form {
            display: flex;
            align-items: center;
            gap: 8px;
            flex: 0 1 340px;
            width: 340px;
          }
          .ts-join-inline-input {
            flex: 1;
            min-width: 0;
            height: 30px;
            padding: 0 12px;
            font-size: 12.5px;
          }
          @media (max-width: 767px) {
            .ts-page-wrap {
              padding: 8px 0 20px 0;
            }
          }
          @media (max-width: 640px) {
            .ts-hero-card {
              padding: 14px 14px;
            }
            .ts-features-grid {
              grid-template-columns: repeat(2, minmax(0, 1fr));
              column-gap: 12px;
              row-gap: 10px;
            }
            .ts-workspace-row {
              flex-direction: row;
              align-items: center;
              gap: 8px;
              padding: 12px 14px;
            }
            .ts-team-left {
              gap: 9px;
            }
            .ts-team-avatar {
              width: 34px;
              height: 34px;
              border-radius: 6px;
              font-size: 14px;
            }
            .ts-team-meta-row {
              gap: 5px;
            }
            .ts-team-name {
              font-size: 13.5px;
            }
            .ts-team-badge {
              font-size: 10.5px;
              line-height: 16px;
              padding: 0 5px;
              border-radius: 4px;
            }
            .ts-workspace-actions {
              width: auto;
              justify-content: flex-end;
            }
            .ts-primary-btn,
            .ts-outline-btn,
            .ts-ghost-btn,
            .ts-danger-btn {
              height: 32px !important;
              min-width: 64px;
              padding: 0 14px !important;
              font-size: 13px !important;
              border-radius: 8px;
            }
            .ts-icon-btn {
              width: 32px;
              height: 32px;
            }
            .ts-banner-row {
              flex-direction: column;
              align-items: stretch !important;
              padding: 14px 14px !important;
              gap: 10px !important;
            }
            .ts-join-inline-form {
              flex: 1 1 auto;
              width: 100%;
              gap: 6px;
            }
            .ts-join-inline-input {
              height: 32px;
              padding: 0 12px;
              font-size: 13px;
              border-radius: 8px !important;
            }
            .ts-modal-body {
              padding: 18px 18px 16px;
            }
            .ts-modal-footer {
              padding: 10px 18px;
            }
            .ts-modal-badge-box {
              width: 48px;
              height: 48px;
              font-size: 18px;
            }
          }
        `}
      </style>

      {/* 统一标准页面头部（严格对齐个人中心 PageHeader 规范） */}
      <PageHeader
        title={
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
            <span>{t('menu.teams', '团队空间')}</span>
            <Tooltip
              placement="right"
              title={t('teams.header_tooltip', '切换至团队空间后，团队调用直扣创建者个人账户余额（含赠送金与信控额度）及可用模型卡券/会员消费额度；API 令牌、调用日志与创作中心 2026 作品按空间严格隔离，成员消费受日/周/月配额约束。')}
            >
              <span
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: p.textSecondary,
                  cursor: 'help',
                }}
              >
                <Info size={16} strokeWidth={1.75} />
              </span>
            </Tooltip>
          </span>
        }
        description={
          manageOnly
            ? t('teams.header_subtitle_manage_only', '当前等级已关闭团队功能。你可以把剩余余额划回自己的账户，然后解散团队。')
            : t('teams.header_subtitle', '与团队成员协同工作，管理你的协作空间并在不同身份间自由切换')
        }
        marginBottom={14}
      />

      {loading ? (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            minHeight: 260,
            borderRadius: 8,
            background: p.cardBg,
            border: `1px solid ${p.cardBorder}`,
          }}
        >
          <Spin />
        </div>
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          {/* 核心协作能力卡片（横向 4 项精简能力 + 创建团队主操作，置顶展示） */}
          <div
            className="ts-hero-card"
            style={{
              borderRadius: 8,
              background: p.cardBg,
              border: `1px solid ${p.cardBorder}`,
            }}
          >
            <div className="ts-features-grid">
              {FEATURES.map((feat) => {
                const IconComp = feat.icon;
                return (
                  <Tooltip key={feat.titleKey} title={t(feat.descKey, feat.desc)}>
                    <div
                      style={{
                        display: 'inline-flex',
                        alignItems: 'center',
                        gap: 10,
                        minWidth: 0,
                        justifySelf: 'start',
                        maxWidth: '100%',
                      }}
                    >
                      <div
                        style={{
                          width: 30,
                          height: 30,
                          borderRadius: 6,
                          background: p.iconBoxBg,
                          border: `1px solid ${p.iconBoxBorder}`,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          color: p.iconColor,
                          flexShrink: 0,
                        }}
                      >
                        <IconComp size={15} strokeWidth={1.75} />
                      </div>
                      <span
                        style={{
                          fontSize: 13.5,
                          fontWeight: 500,
                          color: p.textPrimary,
                          lineHeight: 1.35,
                          minWidth: 0,
                        }}
                      >
                        {t(feat.titleKey, feat.title)}
                      </span>
                    </div>
                  </Tooltip>
                );
              })}
            </div>

            <div
              style={{
                marginTop: 14,
                paddingTop: 14,
                borderTop: `1px solid ${p.divider}`,
                display: 'flex',
                alignItems: 'center',
                flexWrap: 'wrap',
                gap: 14,
              }}
            >
              {ctx?.team_enabled && (
                <button
                  type="button"
                  className="ts-primary-btn"
                  disabled={!canCreate}
                  onClick={openCreateModal}
                >
                  <Plus size={14} />
                  {canCreate
                    ? owned.length > 0
                      ? t('teams.create_new_team_btn', '创建新的团队')
                      : t('teams.create_team_space_btn', '创建团队空间')
                    : t('teams.create_limit_reached', '已达创建上限 ({{owned}}/{{max}})', {
                        owned: ctx.owned_count,
                        max: ctx.max_owned,
                      })}
                </button>
              )}

              <div style={{ fontSize: 13, color: p.textSecondary, lineHeight: 1.5 }}>
                {ctx?.team_enabled ? (
                  <>
                    {t('teams.summary_created_prefix', '已创建')}{' '}
                    <span style={{ color: p.textPrimary, fontWeight: 500 }}>
                      {ctx.owned_count}/{ctx.max_owned}
                    </span>{' '}
                    {t('teams.summary_joined_mid', '个团队 · 已加入')}{' '}
                    <span style={{ color: p.textPrimary, fontWeight: 500 }}>
                      {ctx.joined_count}/{ctx.max_joined}
                    </span>{' '}
                    {t('teams.summary_teams_suffix', '个团队')}
                  </>
                ) : (
                  t('teams.create_disabled_hint', '当前等级暂未开启创建权限，已有团队仍可在下方管理')
                )}
              </div>
            </div>
          </div>

          {/* 我创建的团队空间列表 */}
          {owned.length > 0 && (
            <section style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '0 2px',
                }}
              >
                <span style={{ fontSize: 13, fontWeight: 500, color: p.textSecondary }}>
                  {t('teams.owned_teams_title', '我创建的团队 ({{owned}}/{{max}})', {
                    owned: ctx?.owned_count ?? owned.length,
                    max: ctx?.max_owned ?? 2,
                  })}
                </span>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {owned.map((team) => {
                  const isCurrent = Number(user?.current_team_id || ctx?.current_team_id || 0) === team.id;
                  return (
                    <div key={team.id} className="ts-workspace-row">
                      <div className="ts-team-left">
                        <div
                          className="ts-team-avatar"
                          style={{
                            background: p.iconBoxBg,
                            border: `1px solid ${p.iconBoxBorder}`,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            fontWeight: 600,
                            color: p.textPrimary,
                            flexShrink: 0,
                          }}
                        >
                          {getInitialMark(team.name)}
                        </div>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div className="ts-team-meta-row">
                            <span
                              className="ts-team-name"
                              style={{ color: p.textPrimary }}
                            >
                              {team.name}
                            </span>
                            <span
                              className="ts-team-badge"
                              style={{
                                background: p.badgeBg,
                                border: `1px solid ${p.badgeBorder}`,
                                color: p.badgeText,
                              }}
                            >
                              {t('teams.role_owner', '创建者')}
                            </span>
                            <span
                              className="ts-team-badge"
                              style={{
                                background: p.badgeBg,
                                border: `1px solid ${p.badgeBorder}`,
                                color: p.badgeText,
                              }}
                            >
                              {t('teams.member_count_badge', '{{count}} 名成员', { count: team.member_count })}
                            </span>
                            {isCurrent && (
                              <span
                                className="ts-team-badge"
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  background: p.primaryBg,
                                  border: `1px solid ${p.primaryBg}`,
                                  color: p.primaryText,
                                }}
                              >
                                {t('workspace_switch.current_badge', '当前空间')}
                              </span>
                            )}
                            {(team.pending_request_count ?? 0) > 0 && (
                              <span
                                className="ts-team-badge"
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  background: p.iconBoxBg,
                                  border: `1px solid ${p.outlineHoverBorder}`,
                                  color: p.textPrimary,
                                  fontWeight: 500,
                                }}
                              >
                                {t('teams.pending_approve_count', '{{count}} 条待同意', { count: team.pending_request_count })}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="ts-workspace-actions" style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                        <button
                          type="button"
                          className="ts-outline-btn"
                          onClick={() => navigate(`/teams/${team.id}/manage`)}
                        >
                          <Settings size={13} />
                          {t('common.manage', '管理')}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* 收到的团队邀请（受邀用户可直接在此同意或拒绝） */}
          {pendingInvites.length > 0 && (
            <section style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '0 2px',
                }}
              >
                <span style={{ fontSize: 13, fontWeight: 500, color: p.textSecondary }}>
                  {t('teams.received_invites_title', '收到的团队邀请 ({{count}})', { count: pendingInvites.length })}
                </span>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {pendingInvites.map((inv) => (
                  <div key={inv.id} className="ts-workspace-row">
                    <div className="ts-team-left">
                      <div
                        className="ts-team-avatar"
                        style={{
                          background: p.iconBoxBg,
                          border: `1px solid ${p.iconBoxBorder}`,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontWeight: 600,
                          color: p.textPrimary,
                          flexShrink: 0,
                        }}
                      >
                        {getInitialMark(inv.team_name)}
                      </div>
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                          <span style={{ fontSize: 15, fontWeight: 600, color: p.textPrimary }}>
                            {inv.team_name}
                          </span>
                          <span
                            style={{
                              fontSize: 11.5,
                              lineHeight: '18px',
                              padding: '0 7px',
                              borderRadius: 5,
                              background: p.badgeBg,
                              border: `1px solid ${p.badgeBorder}`,
                              color: p.badgeText,
                            }}
                          >
                            {t('teams.invite_pending_confirm_badge', '待确认邀请')}
                          </span>
                        </div>
                        <div style={{ fontSize: 12.5, color: p.textSecondary, marginTop: 3 }}>
                          {t('teams.inviter_label', '邀请人：{{name}}', { name: inv.inviter_name })}
                        </div>
                      </div>
                    </div>

                    <div className="ts-workspace-actions" style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="ts-primary-btn"
                        disabled={actingInviteId !== null || !canJoin}
                        onClick={() => void handleAcceptReceivedInvite(inv)}
                      >
                        <Check size={13} />
                        {t('header.accept_join', '同意加入')}
                      </button>
                      <button
                        type="button"
                        className="ts-danger-btn"
                        disabled={actingInviteId !== null}
                        onClick={() => void handleDeclineReceivedInvite(inv.id)}
                      >
                        <X size={13} />
                        {t('header.reject', '拒绝')}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* 用户通过邀请码提交、等待创建者同意的入团申请 */}
          {outgoingRequests.length > 0 && (
            <section style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '0 2px',
                }}
              >
                <span style={{ fontSize: 13, fontWeight: 500, color: p.textSecondary }}>
                  {t('teams.my_join_requests_title', '我的入团申请 ({{count}})', { count: outgoingRequests.length })}
                </span>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {outgoingRequests.map((req) => (
                  <div key={req.id} className="ts-workspace-row">
                    <div className="ts-team-left">
                      <div
                        className="ts-team-avatar"
                        style={{
                          background: p.iconBoxBg,
                          border: `1px solid ${p.iconBoxBorder}`,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontWeight: 600,
                          color: p.textPrimary,
                          flexShrink: 0,
                        }}
                      >
                        {getInitialMark(req.team_name)}
                      </div>
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                          <span style={{ fontSize: 15, fontWeight: 600, color: p.textPrimary }}>
                            {req.team_name}
                          </span>
                          <span
                            style={{
                              display: 'inline-flex',
                              alignItems: 'center',
                              gap: 4,
                              fontSize: 11.5,
                              lineHeight: '18px',
                              padding: '0 7px',
                              borderRadius: 5,
                              background: p.iconBoxBg,
                              border: `1px solid ${p.iconBoxBorder}`,
                              color: p.textPrimary,
                            }}
                          >
                            <Clock size={11.5} />
                            {t('teams.waiting_owner_approval', '等待创建者同意')}
                          </span>
                        </div>
                        <div style={{ fontSize: 12.5, color: p.textSecondary, marginTop: 3 }}>
                          {t('teams.owner_label', '创建者：{{name}}', { name: req.owner_name })}
                        </div>
                      </div>
                    </div>

                    <div className="ts-workspace-actions" style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                      <button
                        type="button"
                        className="ts-outline-btn"
                        disabled={cancelingReqId === req.id}
                        onClick={() => void handleCancelMyRequest(req.id)}
                      >
                        <X size={13} />
                        {t('teams.withdraw_request_btn', '撤回申请')}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* 我加入的团队空间列表 */}
          {joined.length > 0 && (
            <section style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '0 2px',
                }}
              >
                <span style={{ fontSize: 13, fontWeight: 500, color: p.textSecondary }}>
                  {t('teams.joined_teams_title', '我加入的团队 ({{joined}}/{{max}})', {
                    joined: ctx?.joined_count ?? joined.length,
                    max: ctx?.max_joined ?? 5,
                  })}
                </span>
              </div>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {joined.map((team) => {
                  const isCurrent = Number(user?.current_team_id || ctx?.current_team_id || 0) === team.id;
                  return (
                    <div key={team.id} className="ts-workspace-row">
                      <div className="ts-team-left">
                        <div
                          className="ts-team-avatar"
                          style={{
                            background: p.iconBoxBg,
                            border: `1px solid ${p.iconBoxBorder}`,
                            display: 'flex',
                            alignItems: 'center',
                            justifyContent: 'center',
                            fontWeight: 600,
                            color: p.textPrimary,
                            flexShrink: 0,
                          }}
                        >
                          {getInitialMark(team.name)}
                        </div>
                        <div style={{ minWidth: 0, flex: 1 }}>
                          <div className="ts-team-meta-row">
                            <span
                              className="ts-team-name"
                              style={{ color: p.textPrimary }}
                            >
                              {team.name}
                            </span>
                            <span
                              className="ts-team-badge"
                              style={{
                                background: p.badgeBg,
                                border: `1px solid ${p.badgeBorder}`,
                                color: p.badgeText,
                              }}
                            >
                              {t('teams.role_member', '成员')}
                            </span>
                            {isCurrent && (
                              <span
                                className="ts-team-badge"
                                style={{
                                  display: 'inline-flex',
                                  alignItems: 'center',
                                  gap: 4,
                                  background: p.primaryBg,
                                  border: `1px solid ${p.primaryBg}`,
                                  color: p.primaryText,
                                }}
                              >
                                {t('workspace_switch.current_badge', '当前空间')}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="ts-workspace-actions" style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
                        <button
                          type="button"
                          className="ts-outline-btn"
                          disabled={enteringId !== null || leavingId === team.id}
                          onClick={() => void handleEnterTeamSpace(team.id)}
                        >
                          <LogIn size={13} />
                          {enteringId === team.id
                            ? t('teams.entering_member_space', '进入中...')
                            : t('teams.enter_space_btn', '进入空间')}
                        </button>
                        <Dropdown
                          trigger={['click']}
                          placement="bottomRight"
                          menu={{
                            items: [
                              {
                                key: 'enter',
                                icon: <LogIn size={14} />,
                                label: t('teams.enter_space_btn', '进入空间'),
                                disabled: enteringId !== null || leavingId === team.id,
                                onClick: () => void handleEnterTeamSpace(team.id),
                              },
                              { type: 'divider' },
                              {
                                key: 'leave',
                                icon: <LogOut size={14} />,
                                label: t('teams.leave_btn', '退出'),
                                disabled: leavingId === team.id || enteringId !== null,
                                onClick: () => setLeaveTarget(team),
                              },
                            ],
                          }}
                        >
                          <button
                            type="button"
                            className="ts-icon-btn"
                            aria-label={t('common.more', '更多')}
                            disabled={leavingId === team.id}
                          >
                            <MoreHorizontal size={15} />
                          </button>
                        </Dropdown>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          )}

          {/* 底部扁平横条卡：直接输入邀请码或链接加入现有团队 */}
          <div
            className="ts-banner-row"
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 16,
              borderRadius: 8,
              padding: '18px 24px',
              background: p.cardBg,
              border: `1px solid ${p.cardBorder}`,
            }}
          >
            <div style={{ minWidth: 0, flex: 1 }}>
              <div style={{ fontSize: 14.5, fontWeight: 500, color: p.textPrimary, lineHeight: 1.4 }}>
                {t('teams.invited_banner_title', '受邀加入他人团队？')}
              </div>
              <div style={{ fontSize: 13, color: p.textSecondary, marginTop: 3, lineHeight: 1.5 }}>
                {t('teams.invited_banner_desc', '输入团队邀请码或直接粘贴完整邀请链接，立即加入现有团队空间（已加入 {{joined}}/{{max}}）', {
                  joined: ctx?.joined_count ?? 0,
                  max: ctx?.max_joined ?? 5,
                })}
              </div>
            </div>

            <Tooltip
              title={
                !ctx?.team_enabled
                  ? t('teams.team_feature_disabled_tip', '当前等级未开启团队功能')
                  : !canJoin
                    ? t('teams.max_joined_tip', '最多加入 {{max}} 个团队', { max: ctx?.max_joined ?? 5 })
                    : undefined
              }
            >
              <div className="ts-join-inline-form">
                <input
                  type="text"
                  className="ts-join-inline-input"
                  value={inviteInput}
                  disabled={!canJoin || joining}
                  placeholder={t('teams.invite_code_inline_placeholder', '输入邀请码或邀请链接')}
                  onFocus={() => setJoinFocused(true)}
                  onBlur={() => setJoinFocused(false)}
                  onChange={(e) => setInviteInput(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && parsedCode && canJoin && !joining) {
                      void handleJoinTeam();
                    }
                  }}
                  style={{
                    borderRadius: 8,
                    border: `1px solid ${p.inputBorder}`,
                    background: p.inputBg,
                    color: p.textPrimary,
                    outline: 'none',
                    boxShadow: joinFocused ? p.inputFocusRing : 'none',
                    transition: 'box-shadow 0.15s ease, border-color 0.15s ease',
                    boxSizing: 'border-box',
                    opacity: !canJoin ? 0.55 : 1,
                  }}
                />
                <button
                  type="button"
                  className="ts-primary-btn"
                  disabled={!canJoin || !parsedCode || joining}
                  onClick={() => void handleJoinTeam()}
                >
                  <UserPlus size={13.5} />
                  {joining ? t('teams.joining', '加入中...') : t('teams.join_btn_short', '加入')}
                </button>
              </div>
            </Tooltip>
          </div>
        </div>
      )}

      {/* 创建团队空间弹窗（参考 Clerk Create Organization 极简卡片视觉） */}
      <Modal
        open={createOpen}
        onCancel={closeNameModal}
        footer={null}
        closable={false}
        centered
        width="min(420px, calc(100vw - 24px))"
        destroyOnHidden
        styles={{
          container: {
            padding: 0,
            borderRadius: 8,
            overflow: 'hidden',
            background: p.modalBg,
            border: `1px solid ${p.cardBorder}`,
            boxShadow: p.isLight
              ? '0 20px 48px rgba(0, 0, 0, 0.12)'
              : '0 28px 64px rgba(0, 0, 0, 0.72)',
          },
          body: { padding: 0 },
        }}
      >
        <div className="ts-modal-body">
          <h2
            style={{
              margin: 0,
              fontSize: 18,
              fontWeight: 600,
              color: p.textPrimary,
              letterSpacing: '-0.01em',
            }}
          >
            {t('teams.create_team_space_btn', '创建团队空间')}
          </h2>

          {/* 空间徽标实时预览区 */}
          <div style={{ marginTop: 16 }}>
            <div style={{ fontSize: 12.5, fontWeight: 500, color: p.textPrimary, marginBottom: 8 }}>
              {t('teams.space_badge_label', '空间徽标')}
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
              <div
                className="ts-modal-badge-box"
                style={{
                  borderRadius: 8,
                  border: teamName.trim()
                    ? `1px solid ${p.outlineBorder}`
                    : `1px dashed ${p.outlineBorder}`,
                  background: teamName.trim() ? p.iconBoxBg : p.subtleBg,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: teamName.trim() ? p.textPrimary : p.textSecondary,
                  fontWeight: 600,
                  flexShrink: 0,
                  transition: 'all 0.16s ease',
                }}
              >
                {teamName.trim() ? getInitialMark(teamName) : <Users size={20} strokeWidth={1.6} />}
              </div>
              <div>
                <div style={{ fontSize: 13, fontWeight: 500, color: p.textPrimary }}>
                  {t('teams.auto_initial_badge_title', '自动生成空间首字标识')}
                </div>
                <div style={{ fontSize: 12, color: p.textSecondary, marginTop: 3, lineHeight: 1.45 }}>
                  {t('teams.auto_initial_badge_desc', '输入团队名称后实时预览，切换身份时展示于顶栏头像处。')}
                </div>
              </div>
            </div>
          </div>

          {/* 团队名称输入区 */}
          <div style={{ marginTop: 16 }}>
            <label
              htmlFor="create-team-name-input"
              style={{ display: 'block', fontSize: 12.5, fontWeight: 500, color: p.textPrimary, marginBottom: 6 }}
            >
              {t('teams.team_name_label', '团队名称')}
            </label>
            <input
              id="create-team-name-input"
              type="text"
              value={teamName}
              maxLength={32}
              autoFocus
              placeholder={t('teams.team_name_placeholder_dash', '输入团队名称（1-32 个字符）')}
              onFocus={() => setNameFocused(true)}
              onBlur={() => setNameFocused(false)}
              onChange={(e) => setTeamName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' && teamName.trim()) {
                  void handleSubmitTeamName();
                }
              }}
              style={{
                width: '100%',
                height: 36,
                padding: '0 12px',
                borderRadius: 6,
                border: `1px solid ${p.inputBorder}`,
                background: p.inputBg,
                color: p.textPrimary,
                fontSize: 13.5,
                outline: 'none',
                boxShadow: nameFocused ? p.inputFocusRing : 'none',
                transition: 'box-shadow 0.15s ease, border-color 0.15s ease',
                boxSizing: 'border-box',
              }}
            />
          </div>

          {/* 底部按钮行 */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'flex-end',
              gap: 8,
              marginTop: 20,
            }}
          >
            <button
              type="button"
              className="ts-ghost-btn"
              disabled={creating}
              onClick={closeNameModal}
            >
              {t('common.cancel', '取消')}
            </button>
            <button
              type="button"
              className="ts-primary-btn"
              disabled={!teamName.trim() || creating}
              onClick={handleSubmitTeamName}
            >
              {creating ? t('teams.creating', '创建中...') : t('teams.create_team_btn', '创建团队')}
            </button>
          </div>
        </div>

        <div
          className="ts-modal-footer"
          style={{
            background: p.modalFooterBg,
            borderTop: `1px solid ${p.divider}`,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: 6,
            fontSize: 11.5,
            color: p.textSecondary,
          }}
        >
          <ShieldCheck size={14} strokeWidth={1.8} />
          <span>
            {t('teams.create_modal_footer', '支持成员限额管控与隔离协作 · 已创建 {{owned}}/{{max}}', {
              owned: ctx?.owned_count ?? 0,
              max: ctx?.max_owned ?? 2,
            })}
          </span>
        </div>
      </Modal>

      {/* 退出团队空间二次确认弹窗 */}
      <Modal
        open={leaveTarget !== null}
        onCancel={() => {
          if (leavingId === null) setLeaveTarget(null);
        }}
        footer={null}
        closable={false}
        centered
        width="min(380px, calc(100vw - 24px))"
        destroyOnHidden
        styles={{
          container: {
            padding: 0,
            borderRadius: 8,
            overflow: 'hidden',
            background: p.modalBg,
            border: `1px solid ${p.cardBorder}`,
            boxShadow: p.isLight
              ? '0 20px 48px rgba(0, 0, 0, 0.12)'
              : '0 28px 64px rgba(0, 0, 0, 0.72)',
          },
          body: { padding: 0 },
        }}
      >
        <div className="ts-modal-body">
          <h2
            style={{
              margin: 0,
              fontSize: 16,
              fontWeight: 600,
              color: p.textPrimary,
            }}
          >
            {t('teams.leave_space_confirm_title', '退出该团队空间？')}
          </h2>
          <p style={{ margin: '10px 0 0', fontSize: 13, color: p.textSecondary, lineHeight: 1.55 }}>
            {t('teams.leave_space_confirm_desc', '退出后你在该团队下的专属令牌将自动停用。')}
          </p>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'flex-end',
              gap: 8,
              marginTop: 20,
            }}
          >
            <button
              type="button"
              className="ts-ghost-btn"
              disabled={leavingId !== null}
              onClick={() => setLeaveTarget(null)}
            >
              {t('common.cancel', '取消')}
            </button>
            <button
              type="button"
              className="ts-danger-btn"
              disabled={!leaveTarget || leavingId !== null}
              onClick={() => {
                if (leaveTarget) void handleLeaveTeam(leaveTarget.id);
              }}
            >
              <LogOut size={13} />
              {t('teams.confirm_leave_btn', '确认退出')}
            </button>
          </div>
        </div>
      </Modal>
    </div>
  );
};

export default TeamsPage;
