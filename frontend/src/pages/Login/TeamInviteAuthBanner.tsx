/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useState } from 'react';
import { ShieldAlert, Users } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import request from '../../utils/request';
import { extractTeamJoinCodeFromRedirect } from '../../utils/safeRedirect';

interface PublicJoinPreview {
  valid: boolean;
  message?: string;
  kind?: 'direct_invite' | 'team_code' | 'team_link';
  team_name?: string;
  owner_name?: string;
  join_approval?: number;
}

interface TeamInviteAuthBannerProps {
  redirect: string | null | undefined;
  mode: 'login' | 'register';
}

const TeamInviteAuthBanner: React.FC<TeamInviteAuthBannerProps> = ({ redirect, mode }) => {
  const { t } = useTranslation();
  const code = extractTeamJoinCodeFromRedirect(redirect);
  const [preview, setPreview] = useState<PublicJoinPreview | null>(null);

  useEffect(() => {
    if (!code) {
      setPreview(null);
      return;
    }
    let cancelled = false;
    request
      .get('/user-teams/join-preview-public', {
        params: { code },
        skipErrorHandler: true,
      } as any)
      .then((res: unknown) => {
        if (!cancelled) {
          setPreview(res as PublicJoinPreview);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setPreview(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [code]);

  if (!code) return null;

  if (preview && !preview.valid) {
    return (
      <div className="mb-4 flex items-start gap-2.5 rounded-lg border border-red-200 bg-red-50/80 px-3 py-2.5 text-left dark:border-red-500/30 dark:bg-red-500/10">
        <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-red-500 dark:text-red-400" />
        <div className="min-w-0 flex-1 text-xs leading-relaxed">
          <div className="font-semibold text-red-700 dark:text-red-300">
            {t('teams.auth_banner_invalid_title', '团队邀请链接已失效')}
          </div>
          <div className="mt-0.5 text-red-600/90 dark:text-red-300/80">
            {preview.message || t('teams.auth_banner_invalid_desc', '该邀请链接已失效或已被更换，请联系团队创建者重新获取。')}
          </div>
        </div>
      </div>
    );
  }

  const teamName = preview?.team_name?.trim() || '';
  const ownerName = preview?.owner_name?.trim() || '';
  const needApproval = preview?.kind !== 'direct_invite' && Number(preview?.join_approval || 0) === 1;

  const headline = teamName
    ? ownerName
      ? t('teams.auth_banner_title_with_owner', '{{owner}} 邀请你加入「{{team}}」', {
          owner: ownerName,
          team: teamName,
        })
      : t('teams.auth_banner_title_team', '受邀加入团队「{{team}}」', { team: teamName })
    : t('teams.auth_banner_title_generic', '受邀加入团队空间');

  const subtitle =
    mode === 'register'
      ? needApproval
        ? t('teams.auth_banner_register_approval', '完成注册后将自动前往团队邀请页提交加入申请')
        : t('teams.auth_banner_register_desc', '完成注册后将自动跳转至团队邀请页确认加入')
      : needApproval
        ? t('teams.auth_banner_login_approval', '登录后将自动前往团队邀请页提交加入申请')
        : t('teams.auth_banner_login_desc', '登录后将自动跳转至团队邀请页确认加入');

  return (
    <div className="mb-4 flex items-start gap-2.5 rounded-lg border border-zinc-200 bg-zinc-50/80 px-3 py-2.5 text-left dark:border-zinc-800 dark:bg-zinc-900/60">
      <div className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-zinc-200 bg-white text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200">
        <Users className="h-3.5 w-3.5" />
      </div>
      <div className="min-w-0 flex-1 text-xs leading-relaxed">
        <div className="font-semibold text-zinc-900 dark:text-zinc-100 truncate" title={headline}>
          {headline}
        </div>
        <div className="mt-0.5 text-[11.5px] text-zinc-500 dark:text-zinc-400">
          {subtitle}
        </div>
      </div>
    </div>
  );
};

export default TeamInviteAuthBanner;
