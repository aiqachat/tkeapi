/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { create } from 'zustand';

interface WorkspaceTransitionState {
  zoneEntering: boolean;
}

const useWorkspaceTransitionStore = create<WorkspaceTransitionState>(() => ({
  zoneEntering: false,
}));

let clearTimer: number | null = null;

export function runWorkspaceZoneTransition(onCommit: () => void): void {
  if (typeof window === 'undefined') {
    onCommit();
    return;
  }

  if (clearTimer !== null) {
    window.clearTimeout(clearTimer);
    clearTimer = null;
  }

  onCommit();
  useWorkspaceTransitionStore.setState({ zoneEntering: true });

  clearTimer = window.setTimeout(() => {
    clearTimer = null;
    useWorkspaceTransitionStore.setState({ zoneEntering: false });
  }, 580);
}

export function useWorkspaceZoneEntering(): boolean {
  return useWorkspaceTransitionStore((s) => s.zoneEntering);
}
