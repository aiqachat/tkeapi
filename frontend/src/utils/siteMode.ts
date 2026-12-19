/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import type { AllSettings, User } from '../types';

/** 站点是否处于「卡池模式」（用户端完全关闭展示与登录，仅允许后台代入用户创建/查看令牌） */
export function isCardPoolMode(settings?: AllSettings | null): boolean {
  return settings?.site?.site_mode === 'card_pool';
}

/** 站点是否处于常规运营模式下的「关站维护」状态（切至卡池模式时自动忽略） */
export function isSiteMaintenanceMode(settings?: AllSettings | null): boolean {
  return !isCardPoolMode(settings) && settings?.site?.site_maintenance === true;
}

/** 当前标签页是否为经服务端验活的管理员代入普通用户会话 */
export function isAdminImpersonatedSession(user?: User | null): boolean {
  return Boolean(
    user?.admin_impersonated === true &&
      typeof sessionStorage !== 'undefined' &&
      sessionStorage.getItem('token'),
  );
}
