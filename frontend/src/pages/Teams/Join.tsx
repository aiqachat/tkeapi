/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Spin, message } from 'antd';
import { useLocation, useNavigate, useSearchParams } from 'react-router-dom';
import { ArrowRight, Check, Clock, LogOut, ShieldAlert, Users, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../store/auth';
import { useThemeStore } from '../../store/theme';
import request from '../../utils/request';
import { buildLoginRedirectPath } from '../../utils/safeRedirect';
import { invalidateTeamContext, notifyTeamContextUpdated } from '../../utils/teamContext';
import { buildPalette, getInitialMark } from './shared';

interface JoinPreview {
  valid: boolean;
  message?: string;
  account_mismatch?: boolean;
  blocked_reason?: string | null;
  kind?: 'direct_invite' | 'team_code' | 'team_link';
  invite_id?: number;
  team_id?: number;
  team_name?: string;
  owner_name?: string;
  join_approval?: number;
  already_member?: boolean;
  is_owner?: boolean;
  has_pending_request?: boolean;
}

const JoinTeam: React.FC = () => {
  const { t } = useTranslation();
  const [params] = useSearchParams();
  const location = useLocation();
  const navigate = useNavigate();
  const { user, setUser, logout } = useAuthStore();
  const { themeMode } = useThemeStore();
  const p = useMemo(() => buildPalette(themeMode === 'light'), [themeMode]);

  const code = (params.get('code') || '').trim();
  const fallbackTeamName = params.get('team') || '';
  const fallbackInviter = params.get('inviter') || '';

  const [preview, setPreview] = useState<JoinPreview | null>(null);
  const [fetching, setFetching] = useState(Boolean(code));
  const [submitting, setSubmitting] = useState(false);
  const [declining, setDeclining] = useState(false);
  const [switchingSpace, setSwitchingSpace] = useState(false);

  useEffect(() => {
    if (!code) {
      setPreview({ valid: false, message: t('teams.join_missing_code', '缺少团队邀请码参数') });
      setFetching(false);
      return;
    }
    let cancelled = false;
    setFetching(true);
    request
      .get(`/user-teams/join-preview?code=${encodeURIComponent(code)}`)
      .then((res) => {
        if (!cancelled) {
          setPreview(res as unknown as JoinPreview);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setPreview({ valid: false, message: t('teams.join_preview_failed', '无法读取邀请信息，请稍后重试') });
        }
      })
      .finally(() => {
        if (!cancelled) setFetching(false);
      });
    return () => {
      cancelled = true;
    };
  }, [code, t]);

  const teamName = preview?.team_name || fallbackTeamName;
  const ownerName = preview?.owner_name || fallbackInviter;
  const needApproval = Boolean(
    (preview?.kind === 'team_code' || preview?.kind === 'team_link') &&
      Number(preview?.join_approval || 0) === 1,
  );
  const blockedReason = (preview?.blocked_reason || '').trim();
  const currentAccountLabel = useMemo(() => {
    if (!user) return '';
    const display = user.nickname || user.username || '';
    const realEmail =
      user.email && !user.email.endsWith('@tokensbyte.local') ? user.email : '';
    if (display && realEmail && display !== realEmail) {
      return `${display} (${realEmail})`;
    }
    return display || realEmail;
  }, [user]);

  /** 若当前处于其他团队空间（current_team_id > 0），先切回个人空间再进 /teams，避免被布局守卫拦截回旧团队概览 */
  const goToTeamsPage = async () => {
    if (switchingSpace) return;
    if (Number(user?.current_team_id || 0) > 0) {
      setSwitchingSpace(true);
      try {
        await request.post('/user-teams/context', { team_id: 0 });
        invalidateTeamContext();
        if (user) {
          setUser({ ...user, current_team_id: 0 }, Boolean(sessionStorage.getItem('token')));
        }
      } catch {
        // 切回失败仍交由路由跳转处理
      } finally {
        setSwitchingSpace(false);
      }
    }
    navigate('/teams', { replace: true });
  };

  const enterTeamSpace = async (teamId: number) => {
    if (!teamId || switchingSpace) return;
    setSwitchingSpace(true);
    try {
      await request.post('/user-teams/context', { team_id: teamId });
      invalidateTeamContext();
      if (user) {
        setUser({ ...user, current_team_id: teamId }, Boolean(sessionStorage.getItem('token')));
      }
      navigate('/my-team', { replace: true });
    } catch {
      // handled by global interceptor
    } finally {
      setSwitchingSpace(false);
    }
  };

  const handleSwitchAccount = () => {
    const targetLogin = buildLoginRedirectPath(location.pathname, location.search, location.hash);
    invalidateTeamContext();
    logout();
    navigate(targetLogin, { replace: true });
  };

  const handleJoin = async () => {
    if (!code || submitting || declining || switchingSpace || blockedReason) return;
    setSubmitting(true);
    try {
      const res = (await request.post('/user-teams/join', { code })) as unknown as {
        id?: number;
        name?: string;
        joined?: boolean;
        status?: string;
      };
      notifyTeamContextUpdated();
      if (res?.joined === false || res?.status === 'pending_approval') {
        message.success(
          t('teams.join_request_submitted', '已提交加入「{{name}}」的申请，请等待创建者同意', {
            name: res?.name || teamName || t('teams.team_fallback', '团队'),
          }),
        );
      } else {
        message.success(
          t('teams.joined_team_name', '已加入「{{name}}」', {
            name: res?.name || teamName || t('teams.team_fallback', '团队'),
          }),
        );
      }
      await goToTeamsPage();
    } catch {
      // handled by global interceptor
    } finally {
      setSubmitting(false);
    }
  };

  const handleDecline = async () => {
    if (!preview?.invite_id || submitting || declining || switchingSpace) return;
    setDeclining(true);
    try {
      await request.post(`/user-teams/invites/${preview.invite_id}/decline`);
      notifyTeamContextUpdated();
      message.success(t('header.team_invite_declined', '已拒绝该团队邀请'));
      await goToTeamsPage();
    } catch {
      // handled by global interceptor
    } finally {
      setDeclining(false);
    }
  };

  return (
    <div style={{ maxWidth: 460, margin: '48px auto', padding: 0 }}>
      <div
        style={{
          borderRadius: 8,
          padding: '24px 24px 22px',
          border: `1px solid ${p.cardBorder}`,
          background: p.cardBg,
        }}
      >
        <Spin spinning={fetching}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
              <div
                style={{
                  width: 46,
                  height: 46,
                  borderRadius: 8,
                  background: p.iconBoxBg,
                  border: `1px solid ${p.iconBoxBorder}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  fontSize: 18,
                  fontWeight: 600,
                  color: p.textPrimary,
                  flexShrink: 0,
                }}
              >
                {teamName ? getInitialMark(teamName) : <Users size={20} />}
              </div>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                  <span
                    style={{
                      fontSize: 11.5,
                      fontWeight: 600,
                      padding: '1px 8px',
                      borderRadius: 6,
                      background: p.badgeBg,
                      border: `1px solid ${p.badgeBorder}`,
                      color: p.badgeText,
                    }}
                  >
                    {preview?.kind === 'direct_invite'
                      ? t('teams.join_badge_direct', '专属团队邀请')
                      : preview?.kind === 'team_link'
                        ? t('teams.join_badge_link', '团队邀请链接')
                        : t('teams.join_badge_code', '团队空间邀请')}
                  </span>
                </div>
                <div
                  style={{
                    marginTop: 5,
                    fontSize: 19,
                    fontWeight: 600,
                    color: p.textPrimary,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {teamName ? `「${teamName}」` : t('teams.join_title', '加入团队空间')}
                </div>
              </div>
            </div>

            {preview && !preview.valid ? (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'flex-start',
                  gap: 8,
                  padding: '12px 14px',
                  borderRadius: 6,
                  background: p.dangerBg,
                  border: `1px solid ${p.dangerBorder}`,
                  color: p.dangerText,
                  fontSize: 13,
                  lineHeight: 1.55,
                }}
              >
                <ShieldAlert size={16} style={{ marginTop: 2, flexShrink: 0 }} />
                <span>{preview.message || t('teams.join_invalid_code', '邀请码或邀请链接已失效')}</span>
              </div>
            ) : preview?.is_owner || preview?.already_member ? (
              <div style={{ fontSize: 13.5, color: p.textSecondary, lineHeight: 1.6 }}>
                {preview.is_owner
                  ? t('teams.join_already_owner', '你是该团队的创建者，无需重复加入。')
                  : t('teams.join_already_member', '你已经在该团队中，可直接前往团队空间查看。')}
              </div>
            ) : preview?.has_pending_request ? (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 8,
                  padding: '12px 14px',
                  borderRadius: 6,
                  background: p.subtleBg,
                  border: `1px solid ${p.subtleBorder}`,
                  color: p.textPrimary,
                  fontSize: 13,
                  lineHeight: 1.55,
                }}
              >
                <Clock size={15} style={{ flexShrink: 0, color: p.textSecondary }} />
                <span>
                  {ownerName
                    ? t('teams.join_pending_with_owner', '你已提交加入申请，正在等待创建者「{{owner}}」同意。', { owner: ownerName })
                    : t('teams.join_pending_no_owner', '你已提交加入申请，正在等待创建者同意。')}
                </span>
              </div>
            ) : (
              <>
                <div style={{ fontSize: 13.5, color: p.textSecondary, lineHeight: 1.6 }}>
                  {preview?.kind === 'direct_invite'
                    ? t('teams.join_desc_direct', '{{owner}} 邀请你加入该团队协作空间，点击下方可选择同意加入或拒绝邀请。', {
                        owner: ownerName || t('teams.role_creator', '团队创建者'),
                      })
                    : needApproval
                      ? t('teams.join_desc_approval', '该团队已开启入团审核（创建者：{{owner}}），提交申请后需等待创建者同意方可加入。', {
                          owner: ownerName || '—',
                        })
                      : ownerName
                        ? t('teams.join_desc_with_owner', '创建者「{{owner}}」的团队空间，确认后将使用当前登录账号直接加入。', {
                            owner: ownerName,
                          })
                        : t('teams.join_desc_confirm', '确认后将使用当前登录账号加入目标团队')}
                </div>
                {blockedReason && (
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'flex-start',
                      gap: 8,
                      padding: '10px 12px',
                      borderRadius: 6,
                      background: p.dangerBg,
                      border: `1px solid ${p.dangerBorder}`,
                      color: p.dangerText,
                      fontSize: 12.5,
                      lineHeight: 1.55,
                    }}
                  >
                    <ShieldAlert size={15} style={{ marginTop: 2, flexShrink: 0 }} />
                    <span>{blockedReason}</span>
                  </div>
                )}
              </>
            )}

            {currentAccountLabel && !user?.team_view_readonly && (
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  padding: '8px 12px',
                  borderRadius: 6,
                  background: p.subtleBg,
                  border: `1px solid ${p.subtleBorder}`,
                  fontSize: 12,
                  color: p.textSecondary,
                }}
              >
                <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {t('teams.join_current_account', '当前账号：{{account}}', { account: currentAccountLabel })}
                </span>
                <button
                  type="button"
                  onClick={handleSwitchAccount}
                  style={{
                    border: 'none',
                    background: 'transparent',
                    padding: 0,
                    color: p.textPrimary,
                    fontSize: 12,
                    fontWeight: 500,
                    cursor: 'pointer',
                    flexShrink: 0,
                    textDecoration: 'underline',
                  }}
                >
                  {t('teams.join_switch_account', '切换账号')}
                </button>
              </div>
            )}

            <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginTop: 4, flexWrap: 'wrap' }}>
              {preview?.valid && !preview.is_owner && !preview.already_member && !preview.has_pending_request && !blockedReason ? (
                <>
                  <button
                    type="button"
                    disabled={submitting || declining || switchingSpace}
                    onClick={() => void handleJoin()}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: '1px solid transparent',
                      background: p.primaryBg,
                      color: p.primaryText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: submitting || declining || switchingSpace ? 'not-allowed' : 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                      opacity: submitting || declining || switchingSpace ? 0.55 : 1,
                    }}
                  >
                    <Check size={14} />
                    {submitting
                      ? t('teams.processing', '处理中...')
                      : preview.kind === 'direct_invite'
                        ? t('header.accept_join', '同意加入')
                        : needApproval
                          ? t('teams.apply_join', '申请加入')
                          : t('teams.confirm_join', '确认加入')}
                  </button>

                  {preview.kind === 'direct_invite' && Boolean(preview.invite_id) && (
                    <button
                      type="button"
                      disabled={submitting || declining || switchingSpace}
                      onClick={() => void handleDecline()}
                      style={{
                        height: 30,
                        minWidth: 60,
                        padding: '0 14px',
                        borderRadius: 8,
                        border: `1px solid ${p.dangerBorder}`,
                        background: p.dangerBg,
                        color: p.dangerText,
                        fontSize: 12.5,
                        fontWeight: 500,
                        cursor: submitting || declining || switchingSpace ? 'not-allowed' : 'pointer',
                        display: 'inline-flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        gap: 6,
                        opacity: submitting || declining || switchingSpace ? 0.55 : 1,
                      }}
                    >
                      <X size={14} />
                      {declining ? t('teams.processing', '处理中...') : t('teams.decline_invite', '拒绝邀请')}
                    </button>
                  )}

                  <button
                    type="button"
                    disabled={switchingSpace}
                    onClick={() => void goToTeamsPage()}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: `1px solid ${p.outlineBorder}`,
                      background: p.outlineBg,
                      color: p.outlineText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: switchingSpace ? 'not-allowed' : 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                      opacity: switchingSpace ? 0.55 : 1,
                    }}
                  >
                    {t('common.back', '返回')}
                  </button>
                </>
              ) : preview?.account_mismatch ? (
                <>
                  <button
                    type="button"
                    onClick={handleSwitchAccount}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: '1px solid transparent',
                      background: p.primaryBg,
                      color: p.primaryText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                    }}
                  >
                    <LogOut size={13} />
                    {t('teams.join_switch_account_login', '切换账号重新登录')}
                  </button>
                  <button
                    type="button"
                    disabled={switchingSpace}
                    onClick={() => void goToTeamsPage()}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: `1px solid ${p.outlineBorder}`,
                      background: p.outlineBg,
                      color: p.outlineText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: switchingSpace ? 'not-allowed' : 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                    }}
                  >
                    {t('teams.go_to_teams', '前往团队空间')}
                  </button>
                </>
              ) : (preview?.already_member || preview?.is_owner) && preview?.team_id ? (
                <>
                  <button
                    type="button"
                    disabled={switchingSpace}
                    onClick={() => void enterTeamSpace(preview.team_id!)}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: '1px solid transparent',
                      background: p.primaryBg,
                      color: p.primaryText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: switchingSpace ? 'not-allowed' : 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                      opacity: switchingSpace ? 0.55 : 1,
                    }}
                  >
                    {t('teams.join_enter_team_space', '进入该团队空间')}
                    <ArrowRight size={13} />
                  </button>
                  <button
                    type="button"
                    disabled={switchingSpace}
                    onClick={() => void goToTeamsPage()}
                    style={{
                      height: 30,
                      minWidth: 60,
                      padding: '0 14px',
                      borderRadius: 8,
                      border: `1px solid ${p.outlineBorder}`,
                      background: p.outlineBg,
                      color: p.outlineText,
                      fontSize: 12.5,
                      fontWeight: 500,
                      cursor: switchingSpace ? 'not-allowed' : 'pointer',
                      display: 'inline-flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      gap: 6,
                    }}
                  >
                    {t('teams.go_to_teams', '前往团队空间')}
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  disabled={switchingSpace}
                  onClick={() => void goToTeamsPage()}
                  style={{
                    height: 30,
                    minWidth: 60,
                    padding: '0 14px',
                    borderRadius: 8,
                    border: '1px solid transparent',
                    background: p.primaryBg,
                    color: p.primaryText,
                    fontSize: 12.5,
                    fontWeight: 500,
                    cursor: switchingSpace ? 'not-allowed' : 'pointer',
                    display: 'inline-flex',
                    alignItems: 'center',
                    justifyContent: 'center',
                    gap: 6,
                    opacity: switchingSpace ? 0.55 : 1,
                  }}
                >
                  {t('teams.go_to_teams', '前往团队空间')}
                </button>
              )}
            </div>
          </div>
        </Spin>
      </div>
    </div>
  );
};

export default JoinTeam;
