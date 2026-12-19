/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useRef } from 'react';

interface ActionPillButtonProps {
  icon: React.ReactNode;
  label: React.ReactNode;
  active?: boolean;
  danger?: boolean;
  disabled?: boolean;
  onClick?: () => void;
}

export const ActionPillButton: React.FC<ActionPillButtonProps> = ({
  icon,
  label,
  active = false,
  danger = false,
  disabled = false,
  onClick,
}) => (
  <button
    type="button"
    className={`usm-action-pill-btn${danger ? ' is-danger' : ''}${active ? ' is-active' : ''}`}
    disabled={disabled}
    onClick={onClick}
  >
    {icon}
    <span>{label}</span>
  </button>
);

interface InlineCollapsePanelProps {
  open: boolean;
  mounted: boolean;
  isLight: boolean;
  isMobile: boolean;
  isPageMode?: boolean;
  dividerColor: string;
  contentKey: string | number;
  maxWidth?: number;
  borderTop?: boolean;
  borderBottom?: boolean;
  children: React.ReactNode;
}

export const InlineCollapsePanel: React.FC<InlineCollapsePanelProps> = ({
  open,
  mounted,
  isLight,
  isMobile,
  isPageMode = true,
  dividerColor,
  contentKey,
  maxWidth = 620,
  borderTop = true,
  borderBottom = false,
  children,
}) => {
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const timer = window.setTimeout(() => {
      panelRef.current?.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
    }, 220);
    return () => window.clearTimeout(timer);
  }, [open]);

  return (
    <div className={`usm-collapse-grid${open ? ' is-open' : ''}`}>
      <div className="usm-collapse-inner">
        {mounted && (
          <div
            ref={open ? panelRef : undefined}
            style={{
              borderTop: borderTop ? `1px solid ${dividerColor}` : undefined,
              borderBottom: borderBottom ? `1px solid ${dividerColor}` : undefined,
              background: isLight ? '#fafafa' : 'rgba(255, 255, 255, 0.025)',
              padding: isPageMode
                ? isMobile
                  ? '14px 16px 16px'
                  : '16px 24px 18px'
                : isMobile
                  ? '14px 14px 16px'
                  : '16px 18px 18px',
            }}
          >
            <div
              key={contentKey}
              className="usm-collapse-content"
              style={maxWidth ? { maxWidth } : undefined}
            >
              {children}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
