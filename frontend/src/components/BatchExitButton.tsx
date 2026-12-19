/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';
import { Button, Tooltip } from 'antd';

interface BatchExitButtonProps {
  title: string;
  onClick: () => void;
  disabled?: boolean;
}

/**
 * 批量选择工具栏快捷退出按钮。
 * 直接将对称 SVG 作为 Button 子节点渲染，规避 Antd `.ant-btn-icon` 行内基线与
 * `.anticon { vertical-align: -0.125em }` 导致的图标在 24x24 按钮内视觉下偏问题。
 */
const BatchExitButton: React.FC<BatchExitButtonProps> = ({ title, onClick, disabled }) => (
  <Tooltip title={title}>
    <Button
      size="small"
      aria-label={title}
      disabled={disabled}
      style={{
        width: 24,
        height: 24,
        minWidth: 24,
        padding: 0,
        lineHeight: 0,
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}
      onClick={onClick}
    >
      <svg
        width="10"
        height="10"
        viewBox="0 0 10 10"
        fill="none"
        aria-hidden="true"
        style={{ display: 'block', flexShrink: 0 }}
      >
        <path
          d="M2 2L8 8M8 2L2 8"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
        />
      </svg>
    </Button>
  </Tooltip>
);

export default BatchExitButton;
