/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import useAuthStore from '../store/auth';
import { runWorkspaceZoneTransition } from '../store/workspaceTransition';
import request from './request';
import { coalesceAsync, invalidateCoalesce } from './coalesceAsync';

const keyOf = () => `user-teams-context:${useAuthStore.getState().user?.id ?? ''}`;

export const TEAM_CONTEXT_UPDATED_EVENT = 'tokensbyte:team-context-updated';

/** 团队上下文（含待处理邀请）：布局、头像菜单、创作中心共用，15s 内合并为一次请求；写操作后传 force 刷新。 */
export function fetchTeamContext(force = false): Promise<any> {
  if (force) invalidateTeamContext();
  return coalesceAsync(keyOf(), () => request.get('/user-teams/context') as Promise<any>, {
    recentMs: 15_000,
  });
}

/** 切换空间等会改变 current_team_id 的操作后调用，避免旧缓存把本地身份回写成旧团队，并同步清理创作中心模型/密钥缓存。 */
export function invalidateTeamContext(): void {
  invalidateCoalesce(keyOf());
  invalidateCoalesce('pg2026:public-config-and-user-configs');
  invalidateCoalesce('pg2026:public-config');
  invalidateCoalesce('pg2026:api-tokens');
  invalidateCoalesce('pg2026:assets');
  invalidateCoalesce('pg2026:albums');
  invalidateCoalesce('pg2026:team-filter-options');
}

/** 清空上下文缓存并广播通知顶栏铃铛等订阅方刷新 */
export function notifyTeamContextUpdated(): void {
  invalidateTeamContext();
  if (typeof window !== 'undefined') {
    window.dispatchEvent(new Event(TEAM_CONTEXT_UPDATED_EVENT));
  }
}

/** 切换至指定团队空间（若已处于该空间则直接跳转）并执行统一工作空间转场 */
export async function enterTeamSpaceContext(
  teamId: number,
  onNavigate: () => void,
  fallbackCurrentTeamId?: number,
): Promise<void> {
  const store = useAuthStore.getState();
  const currentTeamId = Number(store.user?.current_team_id || fallbackCurrentTeamId || 0);
  if (currentTeamId === teamId) {
    onNavigate();
    return;
  }
  await request.post('/user-teams/context', { team_id: teamId });
  invalidateTeamContext();
  runWorkspaceZoneTransition(() => {
    const cur = useAuthStore.getState().user;
    if (cur) {
      useAuthStore.getState().setUser(
        { ...cur, current_team_id: teamId },
        Boolean(sessionStorage.getItem('token')),
      );
    }
    onNavigate();
  });
}

/** 退出团队创建者「查看成员空间」只读视角：仅清除本页 sessionStorage 并切回创建者原团队管理/空间页 */
export function exitTeamMemberView(teamId?: number): void {
  invalidateTeamContext();
  useAuthStore.getState().logout();
  const restoredTeamId = Number(useAuthStore.getState().user?.current_team_id || 0);
  const target =
    restoredTeamId > 0
      ? '/my-team'
      : teamId && teamId > 0
        ? `/teams/${teamId}/manage`
        : '/teams';
  if (typeof window !== 'undefined') {
    window.location.replace(target);
  }
}
