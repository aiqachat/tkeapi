/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import { useCallback, useEffect, useRef, useState } from 'react';
import type { ThemeConfig } from 'antd';

export const USM_CONTROL_RADIUS = 8;

export interface InlineSectionPalette {
  textPrimary: string;
  textSecondary: string;
  textMuted: string;
  cardBg: string;
  cardBorder: string;
  rowDivider: string;
}

export function getDefaultInlinePalette(isLight: boolean): InlineSectionPalette {
  return isLight
    ? {
        textPrimary: '#09090b',
        textSecondary: '#71717a',
        textMuted: '#a1a1aa',
        cardBg: '#ffffff',
        cardBorder: '#e8e8e8',
        rowDivider: '#f0f0f0',
      }
    : {
        textPrimary: '#fafafa',
        textSecondary: '#a1a1aa',
        textMuted: 'rgba(255, 255, 255, 0.42)',
        cardBg: '#141414',
        cardBorder: '#303030',
        rowDivider: '#303030',
      };
}

export function getSharedSelectTheme(
  palette: Pick<InlineSectionPalette, 'textPrimary'>,
  isLight: boolean,
  height: number,
) {
  return {
    borderRadius: USM_CONTROL_RADIUS,
    borderRadiusSM: USM_CONTROL_RADIUS,
    borderRadiusLG: 12,
    controlHeight: height,
    controlHeightSM: height,
    controlHeightLG: height,
    fontSize: height >= 32 ? 13 : 12.5,
    selectorBg: isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.05)',
    colorBorder: isLight ? '#e4e4e7' : 'rgba(255, 255, 255, 0.12)',
    hoverBorderColor: isLight ? '#d4d4d8' : 'rgba(255, 255, 255, 0.22)',
    activeBorderColor: isLight ? '#a1a1aa' : 'rgba(255, 255, 255, 0.28)',
    activeOutlineColor: 'transparent',
    colorBgElevated: isLight ? '#ffffff' : '#1c1c1e',
    optionHeight: 34,
    optionFontSize: 13,
    optionPadding: '6px 10px',
    optionSelectedBg: 'transparent',
    optionSelectedColor: palette.textPrimary,
    optionSelectedFontWeight: 500,
    optionActiveBg: isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.08)',
    controlItemBgActiveHover: isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.08)',
  };
}

export function buildSelectDropdownCss(
  palette: Pick<InlineSectionPalette, 'textPrimary' | 'textMuted'>,
  isLight: boolean,
): string {
  const popupBg = isLight ? '#ffffff' : '#1c1c1e';
  const popupBorder = isLight ? 'rgba(0, 0, 0, 0.09)' : 'rgba(255, 255, 255, 0.12)';
  const popupShadow = isLight
    ? '0 10px 28px rgba(0, 0, 0, 0.12), 0 2px 6px rgba(0, 0, 0, 0.04)'
    : '0 14px 36px rgba(0, 0, 0, 0.65), 0 2px 8px rgba(0, 0, 0, 0.35)';
  const itemHoverBg = isLight ? 'rgba(0, 0, 0, 0.05)' : 'rgba(255, 255, 255, 0.08)';

  return `
    .usm-select-dropdown.ant-select-dropdown {
      background: ${popupBg} !important;
      border: 1px solid ${popupBorder} !important;
      border-radius: 12px !important;
      padding: 5px !important;
      max-width: calc(100vw - 24px);
      box-shadow: ${popupShadow} !important;
    }
    .usm-select-dropdown .ant-select-item {
      border-radius: ${USM_CONTROL_RADIUS}px !important;
      min-height: 34px !important;
      padding: 6px 10px !important;
      display: flex !important;
      align-items: center !important;
      gap: 12px !important;
      font-size: 13px !important;
      line-height: 20px !important;
      color: ${palette.textPrimary} !important;
      transition: background-color 0.14s ease !important;
    }
    .usm-select-dropdown .ant-select-item + .ant-select-item {
      margin-top: 2px;
    }
    .usm-select-dropdown .ant-select-item-option-selected:not(.ant-select-item-option-disabled) {
      background-color: transparent !important;
      color: ${palette.textPrimary} !important;
      font-weight: 500 !important;
    }
    .usm-select-dropdown .ant-select-item-option-active:not(.ant-select-item-option-disabled),
    .usm-select-dropdown .ant-select-item-option-selected.ant-select-item-option-active:not(.ant-select-item-option-disabled) {
      background-color: ${itemHoverBg} !important;
    }
    .usm-select-dropdown .ant-select-item-option-state {
      color: ${palette.textPrimary} !important;
      display: inline-flex !important;
      align-items: center !important;
      justify-content: center !important;
      margin-inline-start: auto !important;
    }
    .usm-select-dropdown .ant-select-item-group {
      min-height: 26px !important;
      padding: 6px 10px 3px !important;
      font-size: 11.5px !important;
      font-weight: 500 !important;
      color: ${palette.textMuted} !important;
      margin-top: 2px;
    }
    .usm-select-dropdown .ant-select-item-option-grouped {
      padding-inline-start: 14px !important;
    }
  `;
}

export interface SharedThemeTokensInput {
  textPrimary: string;
  pillBg?: string;
  pillBorder?: string;
  pillHoverBorder?: string;
  navHoverBg?: string;
  navActiveBg?: string;
}

export function getSharedSettingsTheme(
  palette: SharedThemeTokensInput,
  isLight: boolean,
  isMobile: boolean,
  extraToken?: ThemeConfig['token'],
): ThemeConfig {
  const btnHeight = isMobile ? 32 : 30;
  const btnFontSize = isMobile ? 13 : 12.5;
  const btnPaddingInline = isMobile ? 15 : 14;
  const pillBg = palette.pillBg ?? (isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.04)');
  const pillBorder = palette.pillBorder ?? (isLight ? '#e4e4e7' : 'rgba(255, 255, 255, 0.1)');
  const pillHoverBorder = palette.pillHoverBorder ?? (isLight ? '#d4d4d8' : 'rgba(255, 255, 255, 0.2)');
  const navHoverBg = palette.navHoverBg ?? (isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.04)');
  const navActiveBg = palette.navActiveBg ?? (isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.06)');

  return {
    ...(extraToken ? { token: extraToken } : {}),
    components: {
      Button: {
        borderRadius: USM_CONTROL_RADIUS,
        borderRadiusSM: USM_CONTROL_RADIUS,
        borderRadiusLG: USM_CONTROL_RADIUS,
        controlHeight: btnHeight,
        controlHeightSM: btnHeight,
        controlHeightLG: btnHeight,
        contentFontSize: btnFontSize,
        contentFontSizeSM: btnFontSize,
        contentFontSizeLG: btnFontSize,
        paddingInline: btnPaddingInline,
        paddingInlineSM: btnPaddingInline,
        paddingInlineLG: btnPaddingInline,
        fontWeight: 500,
        primaryColor: isLight ? '#fafafa' : '#18181b',
        dangerColor: '#ffffff',
        defaultBg: pillBg,
        defaultBorderColor: pillBorder,
        defaultColor: palette.textPrimary,
        defaultHoverBg: navHoverBg,
        defaultHoverBorderColor: pillHoverBorder,
        defaultHoverColor: palette.textPrimary,
        defaultActiveBg: navActiveBg,
        defaultActiveBorderColor: pillHoverBorder,
        defaultActiveColor: palette.textPrimary,
        defaultShadow: 'none',
        primaryShadow: 'none',
        dangerShadow: 'none',
      },
      Select: getSharedSelectTheme(palette, isLight, btnHeight),
      Input: {
        borderRadius: USM_CONTROL_RADIUS,
        borderRadiusSM: USM_CONTROL_RADIUS,
        borderRadiusLG: USM_CONTROL_RADIUS,
      },
      InputNumber: {
        borderRadius: USM_CONTROL_RADIUS,
        borderRadiusSM: USM_CONTROL_RADIUS,
        borderRadiusLG: USM_CONTROL_RADIUS,
        controlHeight: btnHeight,
      },
      DatePicker: {
        borderRadius: USM_CONTROL_RADIUS,
        borderRadiusSM: USM_CONTROL_RADIUS,
        borderRadiusLG: USM_CONTROL_RADIUS,
        controlHeight: btnHeight,
        colorBgElevated: isLight ? '#ffffff' : '#1c1c1e',
      },
    },
  };
}

export function getPageInlineButtonTheme(
  palette: InlineSectionPalette,
  isLight: boolean,
  isMobile: boolean,
): ThemeConfig {
  return getSharedSettingsTheme(palette, isLight, isMobile);
}

export function buildSharedInlineInteractionCss(
  scopeSelector: string,
  palette: InlineSectionPalette & Partial<SharedThemeTokensInput>,
  isLight: boolean,
  mobileScopeSelector?: string,
): string {
  const pillBg = palette.pillBg ?? (isLight ? '#f4f4f5' : 'rgba(255, 255, 255, 0.04)');
  const pillBorder = palette.pillBorder ?? (isLight ? '#e4e4e7' : 'rgba(255, 255, 255, 0.1)');
  const pillHoverBorder = palette.pillHoverBorder ?? (isLight ? '#d4d4d8' : 'rgba(255, 255, 255, 0.2)');
  const navHoverBg = palette.navHoverBg ?? (isLight ? 'rgba(0, 0, 0, 0.04)' : 'rgba(255, 255, 255, 0.04)');
  const navActiveBg = palette.navActiveBg ?? (isLight ? 'rgba(0, 0, 0, 0.045)' : 'rgba(255, 255, 255, 0.06)');
  const mobileSel = mobileScopeSelector ?? `${scopeSelector}.is-mobile`;

  return `
    ${scopeSelector} .usm-action-pill-btn {
      height: 30px;
      min-width: 60px;
      padding: 0 14px;
      box-sizing: border-box;
      border-radius: ${USM_CONTROL_RADIUS}px;
      background: ${pillBg};
      border: 1px solid ${pillBorder};
      color: ${palette.textPrimary};
      font-size: 12.5px;
      font-weight: 500;
      line-height: 1;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      white-space: nowrap;
      text-decoration: none;
      cursor: pointer;
      transition:
        border-color 0.18s ease,
        background 0.18s ease,
        color 0.18s ease,
        transform 0.12s ease;
      -webkit-tap-highlight-color: transparent;
    }
    ${mobileSel} .usm-action-pill-btn {
      height: 32px;
      min-width: 64px;
      padding: 0 15px;
      font-size: 13px;
    }
    ${scopeSelector} .usm-action-pill-btn:hover:not(:disabled) {
      border-color: ${pillHoverBorder};
      background: ${navHoverBg};
    }
    ${scopeSelector} .usm-action-pill-btn:active:not(:disabled),
    ${scopeSelector} .ant-btn:active:not(:disabled) {
      transform: scale(0.97);
    }
    ${scopeSelector} .usm-action-pill-btn:disabled {
      opacity: 0.55;
      cursor: not-allowed;
    }
    ${scopeSelector} .usm-action-pill-btn.is-active {
      border-color: ${pillHoverBorder};
      background: ${navActiveBg};
      color: ${palette.textPrimary};
    }
    ${scopeSelector} .usm-action-pill-btn.is-danger {
      color: #ef4444;
      border-color: rgba(239, 68, 68, 0.28);
    }
    ${scopeSelector} .usm-action-pill-btn.is-danger:hover:not(:disabled),
    ${scopeSelector} .usm-action-pill-btn.is-danger.is-active {
      border-color: rgba(239, 68, 68, 0.5);
      background: rgba(239, 68, 68, 0.08);
    }
    ${scopeSelector} .ant-btn:not(.ant-btn-icon-only):not(.ant-btn-link):not(.ant-btn-block) {
      min-width: 60px;
    }
    ${mobileSel} .ant-btn:not(.ant-btn-icon-only):not(.ant-btn-link):not(.ant-btn-block) {
      min-width: 64px;
    }
    ${scopeSelector} .usm-input-code-btn {
      border: none;
      background: transparent;
      padding: 0 4px;
      height: 22px;
      border-radius: ${USM_CONTROL_RADIUS}px;
      font-size: 12.5px;
      font-weight: 500;
      color: ${palette.textPrimary};
      cursor: pointer;
      white-space: nowrap;
      transition: opacity 0.16s ease, color 0.16s ease;
      -webkit-tap-highlight-color: transparent;
    }
    ${scopeSelector} .usm-input-code-btn:hover:not(:disabled) {
      opacity: 0.78;
    }
    ${scopeSelector} .usm-input-code-btn:disabled {
      color: ${palette.textMuted};
      cursor: not-allowed;
    }
    ${scopeSelector} .usm-inline-form .ant-form-item {
      margin-bottom: 12px;
    }
    ${scopeSelector} .usm-inline-form .ant-form-item-label {
      padding-bottom: 4px !important;
    }
    ${scopeSelector} .usm-inline-form .ant-form-item-label > label {
      font-size: 12.5px;
      color: ${palette.textSecondary};
    }
    ${scopeSelector} .usm-collapse-grid {
      display: grid;
      grid-template-rows: 0fr;
      opacity: 0;
      pointer-events: none;
      transition:
        grid-template-rows 0.25s cubic-bezier(0.22, 1, 0.36, 1),
        opacity 0.18s ease;
    }
    ${scopeSelector} .usm-collapse-grid.is-open {
      grid-template-rows: 1fr;
      opacity: 1;
      pointer-events: auto;
      transition:
        grid-template-rows 0.28s cubic-bezier(0.22, 1, 0.36, 1),
        opacity 0.22s ease 0.02s;
    }
    ${scopeSelector} .usm-collapse-inner {
      overflow: hidden;
      min-height: 0;
      min-width: 0;
    }
    @keyframes usmSharedSubPanelEnter {
      from {
        opacity: 0;
        transform: translateY(-6px);
      }
      to {
        opacity: 1;
        transform: translateY(0);
      }
    }
    ${scopeSelector} .usm-collapse-content {
      opacity: 0;
      transform: translateY(-6px);
      transition:
        opacity 0.18s ease,
        transform 0.24s cubic-bezier(0.22, 1, 0.36, 1);
    }
    ${scopeSelector} .usm-collapse-grid.is-open .usm-collapse-content {
      opacity: 1;
      transform: translateY(0);
      animation: usmSharedSubPanelEnter 0.24s cubic-bezier(0.22, 1, 0.36, 1);
    }
    @media (prefers-reduced-motion: reduce) {
      ${scopeSelector} .usm-collapse-grid,
      ${scopeSelector} .usm-collapse-grid.is-open,
      ${scopeSelector} .usm-collapse-content {
        transition: none !important;
        animation: none !important;
      }
    }
    ${buildSelectDropdownCss(palette, isLight)}
  `;
}

export function buildPageInlineCss(palette: InlineSectionPalette, isLight: boolean): string {
  return buildSharedInlineInteractionCss('.usm-page-security', palette, isLight);
}

export function useInlineAccordion<K extends string>() {
  const [activeKey, setActiveKey] = useState<K | null>(null);
  const [mounted, setMounted] = useState<Partial<Record<K, boolean>>>({});
  const [seq, setSeq] = useState<Partial<Record<K, number>>>({});
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, []);

  const activate = useCallback((next: K | null) => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (next !== null) {
      setMounted((prev) => (prev[next] ? prev : { ...prev, [next]: true }));
      setSeq((prev) => ({ ...prev, [next]: (prev[next] ?? 0) + 1 }));
    }
    setActiveKey(next);

    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      setMounted(next !== null ? ({ [next]: true } as Partial<Record<K, boolean>>) : {});
    }, 280);
  }, []);

  return { activeKey, mounted, seq, activate };
}
