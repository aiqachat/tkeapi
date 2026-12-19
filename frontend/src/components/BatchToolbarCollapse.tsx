/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';

interface BatchToolbarCollapseProps {
  open: boolean;
  /** 展开后的底部外边距（px），默认 12 */
  marginBottom?: number;
  children: React.ReactNode;
}

/**
 * 批量选择工具栏展开/收起过渡容器。
 * 使用 CSS Grid `0fr -> 1fr` 配合位移、微缩放与透明度过渡，
 * 展开时从上下内容之间自然撑开并推开下方表格，收起时平滑收回并移除焦点可达性。
 */
const BatchToolbarCollapse: React.FC<BatchToolbarCollapseProps> = ({
  open,
  marginBottom = 12,
  children,
}) => (
  <div
    aria-hidden={!open}
    style={{
      display: 'grid',
      gridTemplateRows: open ? '1fr' : '0fr',
      marginBottom: open ? marginBottom : 0,
      opacity: open ? 1 : 0,
      pointerEvents: open ? 'auto' : 'none',
      visibility: open ? 'visible' : 'hidden',
      transition: open
        ? 'grid-template-rows 280ms cubic-bezier(0.22, 1, 0.36, 1), margin-bottom 280ms cubic-bezier(0.22, 1, 0.36, 1), opacity 220ms ease-out, visibility 0ms linear 0ms'
        : 'grid-template-rows 220ms cubic-bezier(0.4, 0, 0.2, 1), margin-bottom 220ms cubic-bezier(0.4, 0, 0.2, 1), opacity 160ms ease-in, visibility 0ms linear 220ms',
    }}
  >
    <div style={{ overflow: 'hidden', minHeight: 0 }}>
      <div
        style={{
          transform: open ? 'translateY(0) scaleY(1)' : 'translateY(-8px) scaleY(0.94)',
          transformOrigin: 'top center',
          transition: open
            ? 'transform 280ms cubic-bezier(0.22, 1, 0.36, 1)'
            : 'transform 220ms cubic-bezier(0.4, 0, 0.2, 1)',
        }}
      >
        {children}
      </div>
    </div>
  </div>
);

export default BatchToolbarCollapse;
