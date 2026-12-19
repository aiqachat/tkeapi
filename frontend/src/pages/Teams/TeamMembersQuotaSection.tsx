/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { Dropdown, InputNumber, Modal, Progress, Tooltip, message, type MenuProps } from 'antd';
import { Bot, Eye, LogIn, MoreHorizontal, SlidersHorizontal, UserMinus } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import { quotaRingPercent } from '../../utils/quotaPeriod';
import { notifyTeamContextUpdated } from '../../utils/teamContext';
import TeamModelPicker from './TeamModelPicker';
import {
  describeMemberModelPermission,
  formatMoney,
  getInitialMark,
  type Palette,
  type TeamAvailableModel,
  type TeamMember,
} from './shared';

interface TeamMembersQuotaSectionProps {
  teamId: number;
  members: TeamMember[];
  maxMembers?: number;
  palette: Palette;
  currencySymbol: string;
  availableModels?: TeamAvailableModel[];
  loadingAvailableModels?: boolean;
  teamModelLimitEnabled?: number;
  teamAllowedModels?: string[];
  onEnterTeamSpace?: () => void | Promise<void>;
  enteringTeamSpace?: boolean;
  onRefreshDetail: () => Promise<void>;
  onMemberRemoved?: () => Promise<void>;
}

const TeamMembersQuotaSection: React.FC<TeamMembersQuotaSectionProps> = ({
  teamId,
  members,
  maxMembers,
  palette: p,
  currencySymbol,
  availableModels,
  loadingAvailableModels = false,
  teamModelLimitEnabled = 0,
  teamAllowedModels = [],
  onEnterTeamSpace,
  enteringTeamSpace = false,
  onRefreshDetail,
  onMemberRemoved,
}) => {
  const { t } = useTranslation();
  const [editingMember, setEditingMember] = useState<TeamMember | null>(null);
  const [quotaForm, setQuotaForm] = useState<{
    daily: number | null;
    weekly: number | null;
    monthly: number | null;
  }>({
    daily: null,
    weekly: null,
    monthly: null,
  });
  const [savingQuota, setSavingQuota] = useState(false);

  const [editingModelsTarget, setEditingModelsTarget] = useState<
    { kind: 'team' } | { kind: 'member'; member: TeamMember } | null
  >(null);
  const [followTeamDefault, setFollowTeamDefault] = useState(false);
  const [modalUnlimitedAll, setModalUnlimitedAll] = useState(false);
  const [modalAllowedModels, setModalAllowedModels] = useState<string[]>([]);
  const [savingModels, setSavingModels] = useState(false);
  const [fallbackModels, setFallbackModels] = useState<TeamAvailableModel[]>([]);
  const [loadingFallbackModels, setLoadingFallbackModels] = useState(false);
  const [viewingMemberId, setViewingMemberId] = useState<string | null>(null);
  const [removingMember, setRemovingMember] = useState<TeamMember | null>(null);
  const [removing, setRemoving] = useState(false);

  const resolvedAvailableModels = useMemo(
    () => availableModels ?? fallbackModels,
    [availableModels, fallbackModels],
  );
  const resolvedLoadingModels = availableModels ? loadingAvailableModels : loadingFallbackModels;

  const teamAllowedSet = useMemo(
    () => new Set(Array.isArray(teamAllowedModels) ? teamAllowedModels : []),
    [teamAllowedModels],
  );

  // 成员模型权限候选列表严格受「团队模型」上限约束：团队指定了模型时仅展示团队已选模型
  const pickerAvailableModels = useMemo(
    () =>
      editingModelsTarget?.kind === 'member' && teamModelLimitEnabled === 1
        ? resolvedAvailableModels.filter((m) => teamAllowedSet.has(m.model_id))
        : resolvedAvailableModels,
    [editingModelsTarget, teamModelLimitEnabled, resolvedAvailableModels, teamAllowedSet],
  );

  const isPresetAllActive =
    editingModelsTarget?.kind === 'member' ? followTeamDefault : modalUnlimitedAll;

  // 「全部模型支持 / 跟随团队」状态下不预勾选全部模型，切入「指定模型」时由用户按需勾选
  const pickerValue = isPresetAllActive ? [] : modalAllowedModels;

  const ensureAvailableModelsLoaded = () => {
    if (availableModels !== undefined) return;
    setLoadingFallbackModels(true);
    request
      .get(`/user-teams/${teamId}/available-models`)
      .then((res: unknown) => {
        const payload = res as { models?: TeamAvailableModel[] };
        setFallbackModels(Array.isArray(payload?.models) ? payload.models : []);
      })
      .catch(() => {})
      .finally(() => setLoadingFallbackModels(false));
  };

  const openTeamModelsModal = () => {
    const isUnlimited = teamModelLimitEnabled !== 1;
    setEditingModelsTarget({ kind: 'team' });
    setFollowTeamDefault(false);
    setModalUnlimitedAll(isUnlimited);
    setModalAllowedModels(isUnlimited ? [] : (Array.isArray(teamAllowedModels) ? teamAllowedModels : []));
    ensureAvailableModelsLoaded();
  };

  const openModelsModal = (member: TeamMember) => {
    const isCustom = Number(member.model_limit_mode ?? 0) === 1;
    const rawMemberModels = Array.isArray(member.allowed_models) ? member.allowed_models : [];
    const boundedMemberModels =
      teamModelLimitEnabled === 1
        ? rawMemberModels.filter((id) => teamAllowedSet.has(id))
        : rawMemberModels;
    setEditingModelsTarget({ kind: 'member', member });
    setFollowTeamDefault(!isCustom);
    setModalUnlimitedAll(false);
    setModalAllowedModels(isCustom ? boundedMemberModels : []);
    ensureAvailableModelsLoaded();
  };

  const handlePickerChange = (next: string[]) => {
    setFollowTeamDefault(false);
    setModalUnlimitedAll(false);
    setModalAllowedModels(
      editingModelsTarget?.kind === 'member' && teamModelLimitEnabled === 1
        ? next.filter((id) => teamAllowedSet.has(id))
        : next,
    );
  };

  const enterCustomModelSelection = () => {
    setFollowTeamDefault(false);
    setModalUnlimitedAll(false);
  };

  const applyPresetAllModels = () => {
    if (editingModelsTarget?.kind === 'member') {
      setFollowTeamDefault(true);
      setModalAllowedModels([]);
      return;
    }
    setModalUnlimitedAll(true);
  };

  const handleSaveModels = async () => {
    if (!editingModelsTarget || savingModels) return;
    setSavingModels(true);
    try {
      if (editingModelsTarget.kind === 'team') {
        const limitEnabled: 0 | 1 = modalUnlimitedAll ? 0 : 1;
        await request.post(`/user-teams/${teamId}/models`, {
          model_limit_enabled: limitEnabled,
          ...(limitEnabled === 1 ? { allowed_models: modalAllowedModels } : {}),
        });
        message.success(t('teams.team_models_saved', '团队模型已保存'));
        notifyTeamContextUpdated();
      } else {
        const saveMode: 0 | 1 = followTeamDefault ? 0 : 1;
        const boundedSaveModels =
          teamModelLimitEnabled === 1
            ? modalAllowedModels.filter((id) => teamAllowedSet.has(id))
            : modalAllowedModels;
        await request.post(`/user-teams/${teamId}/members/${editingModelsTarget.member.user_id}/models`, {
          model_limit_mode: saveMode,
          ...(saveMode === 1 ? { allowed_models: boundedSaveModels } : {}),
        });
        message.success(t('teams.member_models_updated', '成员模型权限已更新'));
      }
      setEditingModelsTarget(null);
      await onRefreshDetail();
    } catch {
      // handled by global interceptor
    } finally {
      setSavingModels(false);
    }
  };

  const openQuotaModal = (member: TeamMember) => {
    const norm = (v?: number) => (typeof v === 'number' && v >= 0 ? v : null);
    setEditingMember(member);
    setQuotaForm({
      daily: norm(member.daily_quota_limit),
      weekly: norm(member.weekly_quota_limit),
      monthly: norm(member.monthly_quota_limit),
    });
  };

  const handleSaveMemberQuota = async () => {
    if (!editingMember || savingQuota) return;
    setSavingQuota(true);
    try {
      await request.post(`/user-teams/${teamId}/members/${editingMember.user_id}/quota`, {
        daily_quota_limit: quotaForm.daily ?? -1,
        weekly_quota_limit: quotaForm.weekly ?? -1,
        monthly_quota_limit: quotaForm.monthly ?? -1,
      });
      message.success(t('teams.member_quota_updated', '成员额度已更新'));
      setEditingMember(null);
      await onRefreshDetail();
    } catch {
      // handled by global interceptor
    } finally {
      setSavingQuota(false);
    }
  };

  const handleRemoveMember = async (memberUserId: string) => {
    if (removing) return;
    setRemoving(true);
    try {
      await request.post(`/user-teams/${teamId}/members/${memberUserId}/remove`);
      message.success(t('teams.member_removed', '已移除该成员'));
      setRemovingMember(null);
      await Promise.all([
        onRefreshDetail(),
        onMemberRemoved ? onMemberRemoved() : Promise.resolve(),
      ]);
    } catch {
      // handled by global interceptor
    } finally {
      setRemoving(false);
    }
  };

  const handleViewMember = async (member: TeamMember) => {
    if (viewingMemberId !== null) return;
    setViewingMemberId(member.user_id);
    // 同步预开空白页避免异步请求后被浏览器弹窗拦截；拦截时自动回退当前页进入
    const win = typeof window !== 'undefined' ? window.open('about:blank', '_blank') : null;
    try {
      const resp = await (request.post(`/user-teams/${teamId}/members/${member.user_id}/view-session`) as unknown as Promise<{
        token: string;
        member?: { name?: string };
      }>);
      const token = resp?.token;
      if (!token) {
        win?.close();
        return;
      }
      const rand =
        typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
          ? crypto.randomUUID()
          : `${Date.now()}_${Math.random().toString(36).slice(2, 10)}`;
      const handoffKey = `imp_handoff_${rand}`;
      localStorage.setItem(handoffKey, token);
      const targetUrl = `${window.location.origin}/login?impersonate=1&handoff=${encodeURIComponent(handoffKey)}&redirect=${encodeURIComponent('/dashboard')}`;
      message.success(
        t('teams.entering_member_space_toast', '正在进入成员空间：{{name}}', {
          name: resp?.member?.name || member.name,
        }),
      );
      if (win && !win.closed) {
        win.location.href = targetUrl;
      } else {
        window.location.assign(targetUrl);
      }
    } catch {
      win?.close();
    } finally {
      setViewingMemberId(null);
    }
  };

  const renderMemberQuotaRings = (member: TeamMember) => {
    const items = [
      { key: 'day', label: t('tokens.quota_ring_day', '日'), tipLabel: t('tokens.daily_cap', '日限额'), used: member.daily_quota_used ?? 0, limit: member.daily_quota_limit ?? -1 },
      { key: 'week', label: t('tokens.quota_ring_week', '周'), tipLabel: t('tokens.weekly_cap', '周限额'), used: member.weekly_quota_used ?? 0, limit: member.weekly_quota_limit ?? -1 },
      { key: 'month', label: t('tokens.quota_ring_month', '月'), tipLabel: t('tokens.monthly_cap', '月限额'), used: member.monthly_quota_used ?? 0, limit: member.monthly_quota_limit ?? -1 },
    ];
    const configuredItems = items.filter((item) => item.limit >= 0);
    const displayItems = configuredItems.length > 0 ? configuredItems : [items[0]];
    const isUnlimitedMode = configuredItems.length === 0;
    const ringSize = 28;
    const ringStroke = 7;

    return (
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'nowrap' }}>
        {displayItems.map((item) => {
          const pct = isUnlimitedMode ? 0 : quotaRingPercent(item.used, item.limit);
          const tip = isUnlimitedMode
            ? t('teams.member_quota_unlimited_tip', '额度不限（今日 {{daily}} · 本周 {{weekly}} · 本月 {{monthly}}）', {
                daily: `${currencySymbol}${formatMoney(member.daily_quota_used ?? 0)}`,
                weekly: `${currencySymbol}${formatMoney(member.weekly_quota_used ?? 0)}`,
                monthly: `${currencySymbol}${formatMoney(member.monthly_quota_used ?? 0)}`,
              })
            : `${item.tipLabel}: ${currencySymbol}${formatMoney(item.used)} / ${currencySymbol}${formatMoney(item.limit)} (${pct}%)`;
          const stroke = isUnlimitedMode
            ? (p.isLight ? '#a1a1aa' : 'rgba(255,255,255,0.3)')
            : (pct >= 100
              ? (p.isLight ? '#09090b' : '#fafafa')
              : (p.isLight ? '#3f3f46' : '#d4d4d8'));
          return (
            <Tooltip key={item.key} title={tip}>
              <div
                style={{
                  width: 32,
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  gap: 2,
                  lineHeight: 1,
                }}
              >
                <Progress
                  type="circle"
                  percent={isUnlimitedMode ? 100 : pct}
                  size={ringSize}
                  strokeWidth={ringStroke}
                  strokeColor={stroke}
                  trailColor={p.isLight ? '#e4e4e7' : 'rgba(255,255,255,0.12)'}
                  format={() => (
                    <span
                      style={{
                        fontSize: isUnlimitedMode ? 11.5 : 9.5,
                        fontWeight: 600,
                        color: p.isLight ? 'rgba(0,0,0,0.75)' : 'rgba(255,255,255,0.88)',
                        lineHeight: 1,
                      }}
                    >
                      {isUnlimitedMode ? '∞' : `${pct}%`}
                    </span>
                  )}
                />
                <span
                  style={{
                    fontSize: 10.5,
                    color: p.textSecondary,
                    lineHeight: 1,
                  }}
                >
                  {isUnlimitedMode ? t('tokens.quota_ring_unlimited', '无限') : item.label}
                </span>
              </div>
            </Tooltip>
          );
        })}
      </div>
    );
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

  const buildMemberMenuItems = (m: TeamMember): MenuProps['items'] => {
    const items: MenuProps['items'] = [
      {
        key: 'models',
        icon: <Bot size={14} />,
        label: t('teams.model_perm_btn', '模型权限'),
        onClick: () => openModelsModal(m),
      },
      {
        key: 'quota',
        icon: <SlidersHorizontal size={14} />,
        label: t('teams.edit_quota_btn', '消费限额'),
        onClick: () => openQuotaModal(m),
      },
    ];
    if (m.role === 'owner') {
      if (onEnterTeamSpace) {
        items.push({
          key: 'enter',
          icon: <LogIn size={14} />,
          label: enteringTeamSpace
            ? t('teams.entering_member_space', '进入中...')
            : t('teams.enter_space_btn', '进入空间'),
          disabled: enteringTeamSpace,
          onClick: () => void onEnterTeamSpace(),
        });
      }
    } else {
      items.push(
        {
          key: 'view',
          icon: <Eye size={14} />,
          label:
            viewingMemberId === m.user_id
              ? t('teams.entering_member_space', '进入中...')
              : t('teams.view_member_btn', '查看成员'),
          disabled: viewingMemberId !== null,
          onClick: () => void handleViewMember(m),
        },
        { type: 'divider' },
        {
          key: 'remove',
          icon: <UserMinus size={14} />,
          label: t('teams.remove_btn', '移除'),
          onClick: () => setRemovingMember(m),
        },
      );
    }
    return items;
  };

  return (
    <>
      <style>
        {`
          .tmq-primary-btn {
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
          .tmq-primary-btn:hover:not(:disabled) { background: ${p.primaryHoverBg}; }
          .tmq-primary-btn:active:not(:disabled),
          .tmq-outline-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .tmq-primary-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tmq-outline-btn {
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
          .tmq-outline-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
          }
          .tmq-outline-btn.is-danger {
            color: ${p.dangerText};
            border-color: ${p.dangerBorder};
          }
          .tmq-outline-btn.is-danger:hover:not(:disabled) {
            border-color: ${p.outlineHoverBorder};
            background: ${p.outlineHoverBg};
          }
          .tmq-outline-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tmq-icon-btn {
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
          .tmq-icon-btn:hover:not(:disabled) {
            background: ${p.outlineHoverBg};
            border-color: ${p.outlineHoverBorder};
            color: ${p.textPrimary};
          }
          .tmq-icon-btn:active:not(:disabled) {
            transform: scale(0.97);
          }
          .tmq-icon-btn:disabled { opacity: 0.55; cursor: not-allowed; }
          .tmq-modal-cancel-btn {
            height: 30px;
            padding: 0 14px;
            font-size: 12.5px;
          }
          .tmq-member-row {
            display: grid;
            grid-template-columns: minmax(0, 1fr) auto auto auto;
            grid-template-areas: "info perm rings actions";
            align-items: center;
            gap: 14px;
            padding: 12px 14px;
          }
          .tmq-area-info { grid-area: info; min-width: 0; }
          .tmq-area-perm { grid-area: perm; justify-self: end; }
          .tmq-area-rings { grid-area: rings; justify-self: end; display: flex; align-items: center; }
          .tmq-area-actions {
            grid-area: actions;
            justify-self: end;
            display: flex;
            align-items: center;
            gap: 6px;
            flex-wrap: nowrap;
          }
          .tmq-modal-body {
            padding: 20px 22px 16px;
          }
          .tmq-modal-footer {
            padding: 12px 22px;
            background: ${p.modalFooterBg};
            border-top: 1px solid ${p.divider};
            display: flex;
            align-items: center;
            justify-content: flex-end;
            gap: 8px;
          }
          @media (max-width: 640px) {
            .tmq-member-row {
              grid-template-columns: minmax(0, 1fr) auto;
              grid-template-areas:
                "info rings"
                "perm actions";
              row-gap: 8px;
              column-gap: 8px;
              padding: 10px 11px;
            }
            .tmq-area-perm { justify-self: start; }
            .tmq-area-actions { gap: 5px; flex-wrap: wrap; justify-content: flex-end; }
            .tmq-outline-btn {
              height: 29px;
              min-width: auto;
              padding: 0 9px;
              font-size: 12px;
              border-radius: 8px;
              gap: 4px;
            }
            .tmq-primary-btn {
              height: 30px;
              min-width: 60px;
              padding: 0 14px;
              font-size: 12.5px;
              border-radius: 8px;
            }
            .tmq-modal-cancel-btn {
              height: 30px;
              min-width: 60px;
              padding: 0 14px;
              font-size: 12.5px;
              border-radius: 8px;
            }
            .tmq-modal-body {
              padding: 16px 16px 14px;
            }
            .tmq-modal-footer {
              padding: 10px 16px;
            }
            .tmq-icon-btn {
              width: 32px;
              height: 32px;
            }
          }
        `}
      </style>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'nowrap' }}>
          <span
            style={{
              fontSize: 14,
              fontWeight: 600,
              color: p.textPrimary,
              fontVariantNumeric: 'tabular-nums',
              whiteSpace: 'nowrap',
            }}
          >
            {typeof maxMembers === 'number'
              ? maxMembers < 0
                ? t('teams.members_count_unlimited_cap', '成员 ({{count}} / 不限)', { count: members.length })
                : t('teams.members_count_with_cap', '成员 ({{count}} / {{max}})', {
                    count: members.length,
                    max: Math.max(maxMembers, 1),
                  })
              : t('teams.members_quota_title', '成员 ({{count}})', { count: members.length })}
          </span>

          <Dropdown
            trigger={['click']}
            placement="bottomRight"
            menu={{
              items: [
                {
                  key: 'team-models',
                  icon: <Bot size={14} />,
                  label: t('teams.team_models_btn', '团队模型'),
                  onClick: openTeamModelsModal,
                },
              ],
            }}
          >
            <button
              type="button"
              className="tmq-icon-btn"
              aria-label={t('common.more', '更多')}
            >
              <MoreHorizontal size={15} />
            </button>
          </Dropdown>
        </div>
        <div
          style={{
            borderRadius: 6,
            border: `1px solid ${p.cardBorder}`,
            background: p.subtleBg,
            overflow: 'hidden',
          }}
        >
          {members.length === 0 ? (
            <div style={{ padding: '18px 14px', textAlign: 'center', fontSize: 13, color: p.textSecondary }}>
              {t('teams.members_empty', '暂无成员')}
            </div>
          ) : (
            members.map((m, idx, arr) => {
              const perm = describeMemberModelPermission(m, teamModelLimitEnabled, teamAllowedModels);
              return (
                <div
                  key={m.user_id}
                  className="tmq-member-row"
                  style={{
                    borderBottom: idx < arr.length - 1 ? `1px solid ${p.divider}` : 'none',
                  }}
                >
                  <div className="tmq-area-info" style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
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
                      {getInitialMark(m.name)}
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'nowrap', minWidth: 0 }}>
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
                          {m.name}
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
                            flexShrink: 0,
                            whiteSpace: 'nowrap',
                          }}
                        >
                          {m.role === 'owner' ? t('teams.role_owner', '创建者') : t('teams.role_member', '成员')}
                        </span>
                      </div>
                      {m.uid && (
                        <div
                          style={{
                            fontSize: 12,
                            color: p.textSecondary,
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                          }}
                        >
                          UID: {m.uid}
                        </div>
                      )}
                    </div>
                  </div>

                  <span
                    className="tmq-area-perm"
                    style={{
                      display: 'inline-flex',
                      alignItems: 'center',
                      height: 24,
                      fontSize: 12,
                      padding: '0 8px',
                      borderRadius: 5,
                      background: perm.restricted
                        ? p.iconBoxBg
                        : p.badgeBg,
                      border: `1px solid ${
                        perm.restricted
                          ? p.outlineHoverBorder
                          : p.badgeBorder
                      }`,
                      color: perm.restricted
                        ? p.textPrimary
                        : p.badgeText,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {perm.label}
                  </span>

                  <div className="tmq-area-rings">
                    {renderMemberQuotaRings(m)}
                  </div>

                  <div className="tmq-area-actions">
                    <Dropdown
                      trigger={['click']}
                      placement="bottomRight"
                      menu={{ items: buildMemberMenuItems(m) }}
                    >
                      <button
                        type="button"
                        className="tmq-icon-btn"
                        aria-label={t('common.more', '更多')}
                      >
                        <MoreHorizontal size={15} />
                      </button>
                    </Dropdown>
                  </div>
                </div>
              );
            })
          )}
        </div>
      </div>

      <Modal
        open={editingMember !== null}
        onCancel={() => {
          if (!savingQuota) setEditingMember(null);
        }}
        footer={null}
        closable={false}
        centered
        width="min(400px, calc(100vw - 24px))"
        destroyOnHidden
        styles={modalStyles}
      >
        {editingMember && (
          <>
            <div className="tmq-modal-body">
              <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', gap: 8, flexWrap: 'nowrap' }}>
                <h3
                  style={{
                    margin: 0,
                    fontSize: 16,
                    fontWeight: 600,
                    color: p.textPrimary,
                    letterSpacing: '-0.01em',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {t('teams.edit_member_quota_title', '消费限额')}
                </h3>
                <div
                  style={{
                    fontSize: 12,
                    color: p.textSecondary,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    minWidth: 0,
                  }}
                >
                  {editingMember.name}
                  {editingMember.uid ? ` · UID: ${editingMember.uid}` : ''}
                </div>
              </div>

              <div
                style={{
                  marginTop: 12,
                  padding: '8px 10px',
                  borderRadius: 8,
                  background: p.subtleBg,
                  border: `1px solid ${p.subtleBorder}`,
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 6,
                  flexWrap: 'nowrap',
                  fontSize: 11.5,
                  color: p.textSecondary,
                  whiteSpace: 'nowrap',
                  overflowX: 'auto',
                }}
              >
                <span>
                  {t('teams.used_today_prefix', '今日')} <strong style={{ fontWeight: 500, color: p.textPrimary }}>{currencySymbol}{formatMoney(editingMember.daily_quota_used ?? 0)}</strong>
                </span>
                <span>
                  {t('teams.used_week_prefix', '本周')} <strong style={{ fontWeight: 500, color: p.textPrimary }}>{currencySymbol}{formatMoney(editingMember.weekly_quota_used ?? 0)}</strong>
                </span>
                <span>
                  {t('teams.used_month_prefix', '本月')} <strong style={{ fontWeight: 500, color: p.textPrimary }}>{currencySymbol}{formatMoney(editingMember.monthly_quota_used ?? 0)}</strong>
                </span>
              </div>

              <div style={{ display: 'flex', flexDirection: 'column', gap: 10, marginTop: 12 }}>
                <div>
                  <div style={{ fontSize: 12, fontWeight: 500, color: p.textPrimary, marginBottom: 4 }}>
                    {t('tokens.daily_cap', '日限额')} ({currencySymbol})
                  </div>
                  <InputNumber
                    min={0}
                    placeholder={t('teams.quota_unlimited_placeholder', '不限')}
                    value={quotaForm.daily ?? undefined}
                    onChange={(v) => setQuotaForm((prev) => ({ ...prev, daily: typeof v === 'number' ? v : null }))}
                    style={{ width: '100%', height: 34 }}
                  />
                </div>
                <div>
                  <div style={{ fontSize: 12, fontWeight: 500, color: p.textPrimary, marginBottom: 4 }}>
                    {t('tokens.weekly_cap', '周限额')} ({currencySymbol})
                  </div>
                  <InputNumber
                    min={0}
                    placeholder={t('teams.quota_unlimited_placeholder', '不限')}
                    value={quotaForm.weekly ?? undefined}
                    onChange={(v) => setQuotaForm((prev) => ({ ...prev, weekly: typeof v === 'number' ? v : null }))}
                    style={{ width: '100%', height: 34 }}
                  />
                </div>
                <div>
                  <div style={{ fontSize: 12, fontWeight: 500, color: p.textPrimary, marginBottom: 4 }}>
                    {t('tokens.monthly_cap', '月限额')} ({currencySymbol})
                  </div>
                  <InputNumber
                    min={0}
                    placeholder={t('teams.quota_unlimited_placeholder', '不限')}
                    value={quotaForm.monthly ?? undefined}
                    onChange={(v) => setQuotaForm((prev) => ({ ...prev, monthly: typeof v === 'number' ? v : null }))}
                    style={{ width: '100%', height: 34 }}
                  />
                </div>
              </div>
            </div>

            <div className="tmq-modal-footer">
              <button
                type="button"
                className="tmq-outline-btn tmq-modal-cancel-btn"
                disabled={savingQuota}
                onClick={() => setEditingMember(null)}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="tmq-primary-btn"
                disabled={savingQuota}
                onClick={handleSaveMemberQuota}
              >
                {savingQuota ? t('notifications.saving', '保存中...') : t('common.save', '保存')}
              </button>
            </div>
          </>
        )}
      </Modal>

      <Modal
        open={editingModelsTarget !== null}
        onCancel={() => {
          if (!savingModels) setEditingModelsTarget(null);
        }}
        footer={null}
        closable={false}
        centered
        width="min(740px, calc(100vw - 20px))"
        destroyOnHidden
        styles={modalStyles}
      >
        {editingModelsTarget && (
          <>
            <div className="tmq-modal-body">
              <div style={{ display: 'flex', alignItems: 'baseline', gap: 10, minWidth: 0, flexWrap: 'nowrap' }}>
                <h3
                  style={{
                    margin: 0,
                    fontSize: 16,
                    fontWeight: 600,
                    color: p.textPrimary,
                    letterSpacing: '-0.01em',
                    whiteSpace: 'nowrap',
                  }}
                >
                  {editingModelsTarget.kind === 'team'
                    ? t('teams.team_models_btn', '团队模型')
                    : t('teams.config_member_models_title', '模型权限')}
                </h3>
                <div
                  style={{
                    fontSize: 12,
                    color: p.textSecondary,
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    minWidth: 0,
                  }}
                >
                  {editingModelsTarget.kind === 'team'
                    ? t('teams.team_models_sub', '优先级最高，成员仅可在此范围内使用')
                    : `${editingModelsTarget.member.name}${
                        editingModelsTarget.member.uid ? ` · UID: ${editingModelsTarget.member.uid}` : ''
                      }`}
                </div>
              </div>

              <div style={{ marginTop: 12 }}>
                <TeamModelPicker
                  availableModels={pickerAvailableModels}
                  loading={resolvedLoadingModels}
                  value={pickerValue}
                  onChange={handlePickerChange}
                  unlimited={isPresetAllActive}
                  unlimitedLabel={
                    editingModelsTarget.kind === 'member'
                      ? teamModelLimitEnabled === 1
                        ? t('teams.model_mode_follow_count', '跟随团队 ({{count}})', {
                            count: pickerAvailableModels.length,
                          })
                        : t('teams.picker_all_models_supported', '全部模型支持')
                      : t('teams.picker_all_models_supported', '全部模型支持')
                  }
                  unlimitedTitle={
                    editingModelsTarget.kind === 'member' && teamModelLimitEnabled === 1
                      ? t('teams.picker_follow_team_title_limited', '跟随团队模型（共 {{count}} 个）', {
                          count: pickerAvailableModels.length,
                        })
                      : t('teams.picker_all_models_supported', '全部模型支持')
                  }
                  unlimitedDescription={
                    editingModelsTarget.kind === 'member'
                      ? teamModelLimitEnabled === 1
                        ? t('teams.picker_follow_team_desc_limited', '当前与「团队模型」保持同步（已开放 {{count}} 个模型），团队模型调整时将自动跟随生效。', {
                            count: pickerAvailableModels.length,
                          })
                        : t('teams.picker_follow_team_desc_all', '当前跟随团队开放主号全部可用模型，站点后续上架或更新新模型将自动可用，无需单独配置。')
                      : resolvedLoadingModels
                        ? t('teams.picker_all_models_desc_plain', '当前默认支持主号可见的全部模型，站点后续上架或更新新模型将自动生效，无需重新配置。')
                        : t('teams.picker_all_models_desc', '当前默认支持主号可见的全部模型（当前共 {{count}} 个），站点后续上架或更新新模型将自动生效，无需重新配置。', {
                            count: pickerAvailableModels.length,
                          })
                  }
                  unlimitedBadge={
                    editingModelsTarget.kind === 'member' && teamModelLimitEnabled === 1
                      ? t('teams.picker_auto_sync_team_models', '与团队模型实时同步 · 无需单独维护')
                      : t('teams.picker_auto_sync_new_models', '站点上架新模型自动生效 · 无需配置')
                  }
                  onSelectUnlimited={applyPresetAllModels}
                  onSelectCustom={enterCustomModelSelection}
                  emptyText={
                    editingModelsTarget.kind === 'member' && teamModelLimitEnabled === 1
                      ? t('teams.picker_empty_team_models', '当前团队模型未开放可用模型，请先在「团队模型」中勾选')
                      : undefined
                  }
                  statusHint={
                    editingModelsTarget.kind === 'member' ? (
                      <>
                        {t('teams.picker_selected_prefix', '已选')}{' '}
                        <strong style={{ color: p.textPrimary, fontWeight: 600 }}>{pickerValue.length}</strong> /{' '}
                        {pickerAvailableModels.length}
                      </>
                    ) : undefined
                  }
                  palette={p}
                  maxHeight={320}
                />
              </div>
            </div>

            <div className="tmq-modal-footer">
              <button
                type="button"
                className="tmq-outline-btn tmq-modal-cancel-btn"
                disabled={savingModels}
                onClick={() => setEditingModelsTarget(null)}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="tmq-primary-btn"
                disabled={savingModels}
                onClick={handleSaveModels}
              >
                {savingModels ? t('notifications.saving', '保存中...') : t('common.save', '保存')}
              </button>
            </div>
          </>
        )}
      </Modal>

      <Modal
        open={removingMember !== null}
        onCancel={() => {
          if (!removing) setRemovingMember(null);
        }}
        footer={null}
        closable={false}
        centered
        width="min(380px, calc(100vw - 24px))"
        destroyOnHidden
        styles={modalStyles}
      >
        {removingMember && (
          <>
            <div className="tmq-modal-body">
              <h3
                style={{
                  margin: 0,
                  fontSize: 16,
                  fontWeight: 600,
                  color: p.textPrimary,
                  letterSpacing: '-0.01em',
                }}
              >
                {t('teams.remove_member_confirm', '移除成员 {{name}}？', { name: removingMember.name })}
              </h3>
              <p style={{ margin: '10px 0 0', fontSize: 13, color: p.textSecondary, lineHeight: 1.55 }}>
                {t('teams.remove_member_desc', '移除后该成员在此团队下的密钥将立即停用。')}
              </p>
            </div>
            <div className="tmq-modal-footer">
              <button
                type="button"
                className="tmq-outline-btn tmq-modal-cancel-btn"
                disabled={removing}
                onClick={() => setRemovingMember(null)}
              >
                {t('common.cancel', '取消')}
              </button>
              <button
                type="button"
                className="tmq-outline-btn is-danger tmq-modal-cancel-btn"
                disabled={removing}
                onClick={() => void handleRemoveMember(removingMember.user_id)}
              >
                <UserMinus size={13} />
                {t('teams.confirm_remove_btn', '确认移除')}
              </button>
            </div>
          </>
        )}
      </Modal>
    </>
  );
};

export default TeamMembersQuotaSection;
