/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';

interface LakalaIconProps {
  className?: string;
  style?: React.CSSProperties;
}

const LakalaIcon: React.FC<LakalaIconProps> = ({ className, style }) => {
  const size = style?.fontSize ?? 22;
  const color = style?.color ?? 'currentColor';
  return (
    <span
      role="img"
      aria-label="lakala"
      className={`anticon anticon-lakala ${className || ''}`}
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontSize: size,
        color,
        lineHeight: 1,
        ...style,
      }}
    >
      <svg
        viewBox="0 0 24 24"
        width="1em"
        height="1em"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.85"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
        focusable="false"
      >
        <path d="M12.5 19H5.5A2.5 2.5 0 0 1 3 16.5v-9A2.5 2.5 0 0 1 5.5 5h13A2.5 2.5 0 0 1 21 7.5v4.5" />
        <path d="M3 9.5h18" />
        <path d="M6.5 14.5h3.5" />
        <path d="M15 16.5l2 2 4-4" />
      </svg>
    </span>
  );
};

export default LakalaIcon;
