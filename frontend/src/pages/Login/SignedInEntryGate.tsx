/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useLayoutEffect } from 'react';
import { Navigate, useNavigate, useSearchParams } from 'react-router-dom';
import useAuthStore from '../../store/auth';
import useSettingsStore from '../../store/settings';
import { clearPendingAuthRedirect, resolvePostAuthRedirect } from '../../utils/safeRedirect';
import { playground2026LoginLanding } from '../../utils/siteDefaultLanding';

type EntryUser = {
  role?: string;
  user_group?: string;
  level_id?: string | number | null;
};

/** 管理员与显式 redirect 可同步离开；普通用户要等站点默认落地。 */
function syncAuthedEntryPath(
  user: EntryUser,
  explicitRedirect: string | null,
  verifiedAdminPath: string,
): string | null {
  if (user.role === 'admin') {
    return verifiedAdminPath ? `/${verifiedAdminPath}/dashboard` : null;
  }
  if (explicitRedirect) return explicitRedirect;
  return null;
}

/**
 * 浏览器里已经有登录态时，不要先挂登录/注册壳（含加载圈）。
 * hold：先做完副作用（如团队邀请加入）再由调用方自己跳转，期间同样不展示登录壳。
 */
const SignedInEntryGate: React.FC<{
  enabled?: boolean;
  hold?: boolean;
  children: React.ReactNode;
}> = ({ enabled = true, hold = false, children }) => {
  const { token, user } = useAuthStore();
  const settings = useSettingsStore((s) => s.settings);
  const settingsLoading = useSettingsStore((s) => s.settingsLoading);
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const verifiedAdminPath =
    settings && !settings.merchant_domain ? (settings.site?.admin_path || '').trim() : '';
  const signedIn = enabled && !!(token && user);
  const resolvedRedirect = signedIn ? resolvePostAuthRedirect(searchParams) : null;
  const syncTarget = signedIn && user ? syncAuthedEntryPath(user, resolvedRedirect, verifiedAdminPath) : null;

  useLayoutEffect(() => {
    if (signedIn && resolvedRedirect) {
      clearPendingAuthRedirect();
    }
  }, [signedIn, resolvedRedirect]);

  useLayoutEffect(() => {
    if (!signedIn || syncTarget || !user || user.role === 'admin') return;
    let cancelled = false;
    void playground2026LoginLanding(user).then((landing) => {
      if (!cancelled) navigate(landing || '/dashboard', { replace: true });
    });
    return () => {
      cancelled = true;
    };
  }, [signedIn, syncTarget, user, navigate]);

  if (hold) return null;
  if (!signedIn) return <>{children}</>;
  if (syncTarget) return <Navigate to={syncTarget} replace />;
  if (user?.role === 'admin' && !settingsLoading) return <>{children}</>;
  return null;
};

export default SignedInEntryGate;
