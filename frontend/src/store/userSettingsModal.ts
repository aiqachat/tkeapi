/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { create } from 'zustand';

export type SettingsTabKey = 'general' | 'notifications' | 'advanced_api' | 'account' | 'about';

export type SecurityAutoAction =
  | 'password'
  | 'setup_totp'
  | 'bind_mobile'
  | 'bind_email'
  | 'wechat_verified'
  | 'google_verified';

interface UserSettingsModalState {
  open: boolean;
  requestedTab: SettingsTabKey | null;
  pendingSecurityAction: SecurityAutoAction | null;
  pendingPageSecurityAction: SecurityAutoAction | null;
  openUserSettingsModal: (options?: {
    tab?: SettingsTabKey;
    securityAction?: SecurityAutoAction;
  }) => void;
  closeUserSettingsModal: () => void;
  clearRequestedTab: () => void;
  consumeSecurityAction: () => void;
  triggerPageSecurityAction: (action: SecurityAutoAction) => void;
  consumePageSecurityAction: () => void;
}

const useUserSettingsModalStore = create<UserSettingsModalState>((set) => ({
  open: false,
  requestedTab: null,
  pendingSecurityAction: null,
  pendingPageSecurityAction: null,
  openUserSettingsModal: (options) =>
    set({
      open: true,
      requestedTab: options?.tab ?? null,
      pendingSecurityAction: options?.securityAction ?? null,
    }),
  closeUserSettingsModal: () =>
    set({
      open: false,
      requestedTab: null,
      pendingSecurityAction: null,
    }),
  clearRequestedTab: () => set({ requestedTab: null }),
  consumeSecurityAction: () => set({ pendingSecurityAction: null }),
  triggerPageSecurityAction: (action) => set({ pendingPageSecurityAction: action }),
  consumePageSecurityAction: () => set({ pendingPageSecurityAction: null }),
}));

export default useUserSettingsModalStore;
