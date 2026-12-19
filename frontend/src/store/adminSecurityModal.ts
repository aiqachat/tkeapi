/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { create } from 'zustand';

type AdminSecurityAction = 'password' | 'setup_totp';

interface AdminSecurityModalState {
  open: boolean;
  pendingAction: AdminSecurityAction | null;
  openAdminSecurityModal: (options?: { action?: AdminSecurityAction }) => void;
  closeAdminSecurityModal: () => void;
  consumeAction: () => void;
}

/** 管理端独立「账号与 2FA 安全」弹窗状态（与用户端 UserSettingsModal 彻底物理隔离） */
const useAdminSecurityModalStore = create<AdminSecurityModalState>((set) => ({
  open: false,
  pendingAction: null,
  openAdminSecurityModal: (options) =>
    set({
      open: true,
      pendingAction: options?.action ?? null,
    }),
  closeAdminSecurityModal: () =>
    set({
      open: false,
      pendingAction: null,
    }),
  consumeAction: () => set({ pendingAction: null }),
}));

export default useAdminSecurityModalStore;
