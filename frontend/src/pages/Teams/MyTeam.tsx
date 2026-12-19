/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useCallback, useEffect, useMemo, useState } from 'react';
import { Navigate, useNavigate } from 'react-router-dom';
import { Popconfirm, Spin, Tooltip, message } from 'antd';
import {
  AlertCircle,
  ArrowLeftRight,
  Boxes,
  Check,
  LogOut,
  Shield,
  ShieldCheck,
  Users,
  Wallet,
  X,
} from 'lucide-react';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import {
  exitTeamMemberView,
  fetchTeamContext,
  invalidateTeamContext,
  notifyTeamContextUpdated,
} from '../../utils/teamContext';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { useThemeStore } from '../../store/theme';
import { runWorkspaceZoneTransition } from '../../store/workspaceTransition';
import TeamMembersQuotaSection from './TeamMembersQuotaSection';
import {
  buildPalette,
  describeMemberModelPermission,
  formatMoney,
  getInitialMark,
  type TeamAvailableModel,
  type TeamDetail,
} from './shared';

interface ContextTeamSummary {
  id: number;
  name: string;
  role: string;
  member_count: number;
}

interface ContextSnapshot {
  current_team_id?: number;
  see_all?: boolean;
  teams?: ContextTeamSummary[];
}

const MyTeamPage: React.FC = () => {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const { user, setUser } = useAuthStore();
  const { settings } = useSettingsStore();
  const { themeMode } = useThemeStore();
  const p = useMemo(() => buildPalette(themeMode === 'light'), [themeMode]);
  const currencySymbol = settings?.currency?.currency_symbol || '$';

  const currentTeamId = Number(user?.current_team_id || 0);
  const isTeamMemberView = Boolean(user?.team_view_readonly);
  const [ctx, setCtx] = useState<ContextSnapshot | null>(null);
  const [detail, setDetail] = useState<TeamDetail | null>(null);
  const [availableModels, setAvailableModels] = useState<TeamAvailableModel[]>([]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [loading, setLoading] = useState(true);
  const [switching, setSwitching] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [actingReqId, setActingReqId] = useState<number | null>(null);

  const loadCurrentTeam = useCallback(async () => {
    setLoading(true);
    try {
      const contextRes = (await fetchTeamContext(true)) as ContextSnapshot;
      setCtx(contextRes);
      const useSession = Boolean(sessionStorage.getItem('token'));
      const effectiveId = Number(contextRes?.current_team_id || currentTeamId || 0);
      if (effectiveId <= 0) {
        if (user && Number(user.current_team_id || 0) !== 0) {
          setUser({ ...user, current_team_id: 0 }, useSession);
        }
        navigate('/teams', { replace: true });
        return;
      }
      if (user && Number(user.current_team_id || 0) !== effectiveId) {
        setUser({ ...user, current_team_id: effectiveId }, useSession);
      }
      const teamRes = (await request.get(`/user-teams/${effectiveId}`)) as unknown as TeamDetail;
      setDetail(teamRes);
      if (teamRes?.role === 'owner') {
        setLoadingModels(true);
        request
          .get(`/user-teams/${effectiveId}/available-models`)
          .then((mRes: unknown) => {
            const payload = mRes as { models?: TeamAvailableModel[] };
            setAvailableModels(Array.isArray(payload?.models) ? payload.models : []);
          })
          .catch(() => setAvailableModels([]))
          .finally(() => setLoadingModels(false));
      } else {
        setAvailableModels([]);
      }
    } catch {
      // handled by global interceptor
    } finally {
      setLoading(false);
    }
  }, [currentTeamId, navigate, setUser, user]);

  const refreshTeamDetail = useCallback(async () => {
    if (currentTeamId <= 0) return;
    try {
      const teamRes = (await request.get(`/user-teams/${currentTeamId}`)) as unknown as TeamDetail;
      setDetail(teamRes);
    } catch {
      // handled by global interceptor
    }
  }, [currentTeamId]);

  useEffect(() => {
    if (currentTeamId <= 0) return;
    void loadCurrentTeam();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [currentTeamId]);

  if (currentTeamId <= 0) {
    return <Navigate to="/teams" replace />;
  }

  const summary = ctx?.teams?.find((item) => Number(item.id) === currentTeamId);
  const teamName = detail?.name || summary?.name || t('teams.team_id_fallback', '团队 #{{id}}', { id: currentTeamId });
  const isOwner = (detail?.role || summary?.role) === 'owner';
  const members = detail?.members || [];
  const ownerMember = members.find((m) => m.role === 'owner');
  const myMember = members.find((m) => String(m.user_id) === String(user?.id ?? ''));
  const hasMemberQuotaLimit =
    myMember != null &&
    ((myMember.daily_quota_limit ?? -1) >= 0 ||
      (myMember.weekly_quota_limit ?? -1) >= 0 ||
      (myMember.monthly_quota_limit ?? -1) >= 0);
  const formatQuotaVal = (limit?: number, used?: number) => {
    const u = `${currencySymbol}${formatMoney(used ?? 0)}`;
    if (typeof limit === 'number' && limit >= 0) {
      return `${u} / ${currencySymbol}${formatMoney(limit)}`;
    }
    return `${u} / ${t('teams.unlimited_short', '不限')}`;
  };
  const teamModelLimitEnabled = Number(detail?.model_limit_enabled ?? 0) === 1 ? 1 : 0;
  const teamAllowedModels = Array.isArray(detail?.allowed_models) ? detail.allowed_models : [];
  const myModelPerm = myMember
    ? describeMemberModelPermission(myMember, teamModelLimitEnabled, teamAllowedModels)
    : {
        label: t('teams.perm_inherit_owner_models', '全部模型'),
        restricted: false,
      };
  const myEffectiveModelList: string[] = (() => {
    const mode = Number(myMember?.model_limit_mode ?? 0);
    if (teamModelLimitEnabled === 1) {
      if (mode === 1) {
        const teamSet = new Set(teamAllowedModels);
        return (Array.isArray(myMember?.allowed_models) ? myMember.allowed_models : []).filter((id) =>
          teamSet.has(id),
        );
      }
      return teamAllowedModels;
    }
    if (mode === 1) return Array.isArray(myMember?.allowed_models) ? myMember.allowed_models : [];
    return [];
  })();
  const seeAll = typeof ctx?.see_all === 'boolean' ? ctx.see_all : isOwner;

  const switchToPersonal = async (targetPath: string) => {
    if (switching || leaving) return;
    setSwitching(true);
    try {
      await request.post('/user-teams/context', { team_id: 0 });
      invalidateTeamContext();
      runWorkspaceZoneTransition(() => {
        if (user) {
          setUser({ ...user, current_team_id: 0 });
        }
        navigate(targetPath);
      });
    } catch {
      // handled by global interceptor
    } finally {
      setSwitching(false);
    }
  };

  const joinRequests = detail?.join_requests || [];

  const handleLeaveTeam = async () => {
    if (leaving || switching || isOwner) return;
    setLeaving(true);
    try {
      await request.post(`/user-teams/${currentTeamId}/leave`);
      notifyTeamContextUpdated();
      message.success(t('teams.left_team_success', '已退出当前团队'));
      runWorkspaceZoneTransition(() => {
        if (user) {
          setUser({ ...user, current_team_id: 0 });
        }
        navigate('/dashboard');
      });
    } catch {
      // handled by global interceptor
    } finally {
      setLeaving(false);
    }
  };

  const handleApproveRequest = async (reqId: number, userName: string) => {
    if (actingReqId !== null) return;
    setActingReqId(reqId);
    try {
      await request.post(`/user-teams/${currentTeamId}/requests/${reqId}/approve`);
      message.success(t('teams.approve_request_success', '已同意 {{name}} 加入团队', { name: userName }));
      notifyTeamContextUpdated();
      await refreshTeamDetail();
    } catch {
      // handled by global interceptor
    } finally {
      setActingReqId(null);
    }
  };

  const handleRejectRequest = async (reqId: number) => {
    if (actingReqId !== null) return;
    setActingReqId(reqId);
    try {
      await request.post(`/user-teams/${currentTeamId}/requests/${reqId}/reject`);
      message.success(t('teams.reject_request_success', '已拒绝入团申请'));
      notifyTeamContextUpdated();
      await refreshTeamDetail();
    } catch {
      // handled by global interceptor
    } finally {
      setActingReqId(null);
    }
  };

  return (
    <div className="mt-page-wrap">
      <style>
        {`
          .mt-page-wrap {
            max-width: 1200px;
            margin: 0 auto;
            padding: 10px 0 32px 0;
          }
          .mt-primary-btn {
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
          }
          .mt-primary-btn:hover:not(:disabled) { background: ${p.primaryHoverBg}; }
          .mt-primary-btn:active:not(:disabled),
          .mt-outline-btn:active:not(:disabled),
          .mt-danger-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .mt-primary-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .mt-outline-btn {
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
          }
          .mt-outline-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
          }
          .mt-outline-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .mt-danger-btn {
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
            transition: border-color 0.18s ease, background 0.18s ease, color 0.18s ease, transform 0.12s ease;
          }
          .mt-danger-btn:hover:not(:disabled) {
            border-color: ${p.outlineHoverBorder};
            background: ${p.outlineHoverBg};
          }
          .mt-danger-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          @media (max-width: 767px) {
            .mt-page-wrap {
              padding: 8px 0 20px 0;
            }
          }
          @media (max-width: 640px) {
            .mt-primary-btn,
            .mt-outline-btn,
            .mt-danger-btn {
              height: 32px;
              min-width: 64px;
              padding: 0 15px;
              font-size: 13px;
              border-radius: 8px;
              white-space: nowrap;
            }
          }
        `}
      </style>

      <Spin spinning={loading}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          {/* 1. 当前团队头部概览卡片 */}
          <div
            style={{
              borderRadius: 8,
              padding: '22px 24px',
              background: p.cardBg,
              border: `1px solid ${p.cardBorder}`,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 18,
              flexWrap: 'wrap',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 16, minWidth: 0, flex: 1 }}>
              <div
                style={{
                  width: 52,
                  height: 52,
                  borderRadius: 8,
                  background: p.iconBoxBg,
                  border: `1px solid ${p.iconBoxBorder}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  fontSize: 20,
                  fontWeight: 600,
                  color: p.textPrimary,
                  flexShrink: 0,
                }}
              >
                {getInitialMark(teamName)}
              </div>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                  <h1
                    style={{
                      margin: 0,
                      fontSize: 22,
                      fontWeight: 600,
                      letterSpacing: '-0.02em',
                      color: p.textPrimary,
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                      maxWidth: 420,
                    }}
                  >
                    {teamName}
                  </h1>
                  <span
                    style={{
                      fontSize: 11.5,
                      lineHeight: '18px',
                      padding: '0 8px',
                      borderRadius: 5,
                      background: p.primaryBg,
                      color: p.primaryText,
                      fontWeight: 500,
                    }}
                  >
                    {t('workspace_switch.current_badge', '当前空间')}
                  </span>
                  <span
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      gap: 4,
                      fontSize: 11.5,
                      lineHeight: '18px',
                      padding: '0 8px',
                      borderRadius: 5,
                      background: p.badgeBg,
                      border: `1px solid ${p.badgeBorder}`,
                      color: p.badgeText,
                    }}
                  >
                    {isOwner ? <ShieldCheck size={11.5} /> : <Users size={11.5} />}
                    {isOwner ? t('teams.role_owner', '创建者') : t('teams.role_member', '成员')}
                  </span>
                </div>
                <div
                  style={{
                    marginTop: 6,
                    fontSize: 13,
                    color: p.textSecondary,
                    display: 'flex',
                    alignItems: 'center',
                    gap: 12,
                    flexWrap: 'wrap',
                  }}
                >
                  <span>{t('teams.team_id_label', '团队 ID：#{{id}}', { id: currentTeamId })}</span>
                  <span>·</span>
                  <span>
                    {t('teams.owner_label', '创建者：{{name}}', {
                      name: ownerMember?.name || (isOwner ? (user?.nickname || user?.username || t('teams.me', '我')) : '—'),
                    })}
                  </span>
                  <span>·</span>
                  <span>{seeAll ? t('teams.view_all_team', '全团队数据视角') : t('teams.view_self_only', '本人数据视角')}</span>
                </div>
              </div>
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}>
              {isTeamMemberView ? (
                <button
                  type="button"
                  className="mt-primary-btn"
                  onClick={() => exitTeamMemberView(currentTeamId)}
                >
                  <LogOut size={14} />
                  {t('teams.exit_member_view', '退出查看')}
                </button>
              ) : (
                <>
                  {isOwner ? (
                    <Tooltip title={t('teams.goto_manage_tip', '将切换回个人空间并打开该团队的完整管理页面')}>
                      <button
                        type="button"
                        className="mt-primary-btn"
                        disabled={switching}
                        onClick={() => void switchToPersonal(`/teams/${currentTeamId}/manage`)}
                      >
                        <Shield size={14} />
                        {t('teams.goto_manage_btn', '前往团队管理')}
                      </button>
                    </Tooltip>
                  ) : (
                    <Popconfirm
                      icon={<AlertCircle size={15} style={{ color: p.textPrimary, marginTop: 2 }} />}
                      title={t('teams.leave_confirm_title', '确认退出团队「{{name}}」？', { name: teamName })}
                      description={t('teams.leave_confirm_desc', '退出后你在该团队下的专属 API 令牌将自动停用，并切回个人空间。')}
                      okText={t('teams.confirm_leave_btn', '确认退出')}
                      cancelText={t('common.cancel', '取消')}
                      okButtonProps={{
                        style: {
                          background: p.primaryBg,
                          borderColor: p.primaryBg,
                          color: p.primaryText,
                        },
                      }}
                      onConfirm={handleLeaveTeam}
                    >
                      <button type="button" className="mt-danger-btn" disabled={leaving || switching}>
                        <LogOut size={14} />
                        {leaving ? t('teams.leaving', '退出中...') : t('teams.leave_current_team', '退出当前团队')}
                      </button>
                    </Popconfirm>
                  )}
                  <button
                    type="button"
                    className="mt-outline-btn"
                    disabled={switching || leaving}
                    onClick={() => void switchToPersonal('/dashboard')}
                  >
                    <ArrowLeftRight size={14} />
                    {t('teams.switch_to_personal', '切回个人空间')}
                  </button>
                </>
              )}
            </div>
          </div>

          {/* 2. 我的团队额度 & 模型权限卡片 */}
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(280px, 1fr))', gap: 10 }}>
            <div
              style={{
                borderRadius: 8,
                padding: '18px 24px',
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12.5, color: p.textSecondary }}>
                <Wallet size={14} />
                <span>{t('teams.my_team_quota', '我的团队额度')}</span>
              </div>
              <div
                style={{
                  marginTop: 8,
                  fontSize: 20,
                  fontWeight: 600,
                  color: p.textPrimary,
                  fontVariantNumeric: 'tabular-nums',
                }}
              >
                {hasMemberQuotaLimit
                  ? t('teams.quota_periodic_configured', '已配置周期限额')
                  : t('teams.quota_member_unlimited', '不限额度')}
              </div>
              <div style={{ marginTop: 6, fontSize: 12, color: p.textSecondary, lineHeight: 1.5 }}>
                {hasMemberQuotaLimit && myMember ? (
                  <>
                    {t('tokens.quota_ring_day', '日')} {formatQuotaVal(myMember.daily_quota_limit, myMember.daily_quota_used)}
                    {' · '}{t('tokens.quota_ring_week', '周')} {formatQuotaVal(myMember.weekly_quota_limit, myMember.weekly_quota_used)}
                    {' · '}{t('tokens.quota_ring_month', '月')} {formatQuotaVal(myMember.monthly_quota_limit, myMember.monthly_quota_used)}
                  </>
                ) : (
                  t('teams.billing_member_unlimited_desc', '直扣团队创建者账户余额与可用卡券，当前未设个人上限')
                )}
              </div>
            </div>

            <div
              style={{
                borderRadius: 8,
                padding: '18px 24px',
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12.5, color: p.textSecondary }}>
                <Boxes size={14} />
                <span>{t('teams.my_model_perm', '我的模型权限')}</span>
              </div>
              <div
                style={{
                  marginTop: 8,
                  fontSize: 20,
                  fontWeight: 600,
                  color: p.textPrimary,
                }}
              >
                {myModelPerm.label}
              </div>
              <div style={{ marginTop: 6, fontSize: 12, color: p.textSecondary, lineHeight: 1.5 }}>
                {myModelPerm.restricted
                  ? myEffectiveModelList.length > 0
                    ? t('teams.member_model_perm_restricted', '仅限使用以下已开放模型：')
                    : t('teams.member_model_perm_empty', '当前未开放可用模型')
                  : t('teams.member_model_perm_inherit', '可使用创建者名下全部可用模型')}
              </div>
              {myModelPerm.restricted && myEffectiveModelList.length > 0 && (
                <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginTop: 10 }}>
                  {myEffectiveModelList.slice(0, 12).map((mid) => (
                    <span
                      key={mid}
                      style={{
                        fontSize: 11,
                        lineHeight: '18px',
                        padding: '0 7px',
                        borderRadius: 5,
                        background: p.badgeBg,
                        border: `1px solid ${p.badgeBorder}`,
                        color: p.textPrimary,
                        fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                      }}
                    >
                      {mid}
                    </span>
                  ))}
                  {myEffectiveModelList.length > 12 && (
                    <span style={{ fontSize: 11.5, color: p.textSecondary, lineHeight: '18px' }}>
                      {t('teams.more_models_count', '等 {{count}} 个模型', { count: myEffectiveModelList.length })}
                    </span>
                  )}
                </div>
              )}
            </div>
          </div>

          {/* 3. 创建者视角：待同意入团申请 + 团队成员列表与额度分配 */}
          {isOwner && joinRequests.length > 0 && (
            <div
              style={{
                borderRadius: 8,
                padding: '18px 24px',
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
                display: 'flex',
                flexDirection: 'column',
                gap: 10,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
                <span style={{ fontSize: 13.5, fontWeight: 500, color: p.textPrimary }}>
                  {t('teams.pending_requests_count', '待同意的入团申请 ({{count}})', { count: joinRequests.length })}
                </span>
                <span style={{ fontSize: 12, color: p.textSecondary }}>
                  {t('teams.pending_requests_hint', '用户通过邀请码或邀请链接申请加入')}
                </span>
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
                      gap: 12,
                      padding: '12px 14px',
                      borderTop: idx === 0 ? 'none' : `1px solid ${p.divider}`,
                      flexWrap: 'wrap',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0, flex: 1 }}>
                      <div
                        style={{
                          width: 30,
                          height: 30,
                          borderRadius: '50%',
                          background: p.iconBoxBg,
                          border: `1px solid ${p.iconBoxBorder}`,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontSize: 12,
                          fontWeight: 600,
                          color: p.textPrimary,
                          flexShrink: 0,
                        }}
                      >
                        {getInitialMark(req.name)}
                      </div>
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 7, flexWrap: 'wrap' }}>
                          <span style={{ fontSize: 13.5, fontWeight: 500, color: p.textPrimary }}>
                            {req.name}
                          </span>
                          <span
                            style={{
                              fontSize: 11,
                              lineHeight: '17px',
                              padding: '0 6px',
                              borderRadius: 4,
                              background: p.badgeBg,
                              border: `1px solid ${p.badgeBorder}`,
                              color: p.badgeText,
                            }}
                          >
                            {req.channel === 'link' ? t('teams.request_channel_link', '邀请链接申请') : t('teams.request_channel_code', '邀请码申请')}
                          </span>
                        </div>
                        {req.uid && (
                          <div style={{ fontSize: 12, color: p.textSecondary, marginTop: 1 }}>
                            UID: {req.uid}
                          </div>
                        )}
                      </div>
                    </div>
                    <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                      <button
                        type="button"
                        className="mt-primary-btn"
                        style={{ height: 30, padding: '0 12px', fontSize: 12.5 }}
                        disabled={actingReqId !== null}
                        onClick={() => void handleApproveRequest(req.id, req.name)}
                      >
                        <Check size={13} />
                        {t('header.approve', '同意')}
                      </button>
                      <button
                        type="button"
                        className="mt-danger-btn"
                        style={{ height: 30, padding: '0 12px', fontSize: 12.5 }}
                        disabled={actingReqId !== null}
                        onClick={() => void handleRejectRequest(req.id)}
                      >
                        <X size={13} />
                        {t('header.reject', '拒绝')}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {isOwner && (
            <div
              style={{
                borderRadius: 8,
                padding: '18px 24px',
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
              }}
            >
              <TeamMembersQuotaSection
                teamId={currentTeamId}
                members={members}
                maxMembers={detail?.max_members}
                palette={p}
                currencySymbol={currencySymbol}
                availableModels={availableModels}
                loadingAvailableModels={loadingModels}
                teamModelLimitEnabled={teamModelLimitEnabled}
                teamAllowedModels={teamAllowedModels}
                onRefreshDetail={refreshTeamDetail}
                onMemberRemoved={refreshTeamDetail}
              />
            </div>
          )}
        </div>
      </Spin>
    </div>
  );
};

export default MyTeamPage;
