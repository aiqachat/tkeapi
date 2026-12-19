/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React from 'react';

interface PlaygroundModelNameCellProps {
  name: string;
  mid?: string | number;
  remark?: string;
  modelId?: string;
  isLight: boolean;
  /** 'inline-mid': MID 后紧跟备注、modelId 独立成行；'bottom': MID | modelId 在第二行、备注放在最后一排 */
  remarkPlacement?: 'inline-mid' | 'bottom';
  /** 名称行尾部附加标签或说明（如模型广场的禁用标签、已挂载流） */
  nameExtra?: React.ReactNode;
  /** 禁用态淡化模型名称颜色 */
  dimmed?: boolean;
}

/** 创作中心 / 模型广场表格「模型名称」列单元格 */
const PlaygroundModelNameCell: React.FC<PlaygroundModelNameCellProps> = ({
  name,
  mid,
  remark,
  modelId,
  isLight,
  remarkPlacement = 'inline-mid',
  nameExtra,
  dimmed = false,
}) => {
  const nameColor = dimmed
    ? isLight
      ? 'rgba(0,0,0,0.25)'
      : 'rgba(255,255,255,0.25)'
    : isLight
      ? '#1f2937'
      : '#fff';

  const midLineColor = isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)';
  const monoMutedColor = isLight ? 'rgba(0,0,0,0.35)' : 'rgba(255,255,255,0.35)';
  const hasMid = mid !== undefined && mid !== null && String(mid).trim() !== '';

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap', lineHeight: 1.2 }}>
        <span
          style={{
            fontWeight: 600,
            color: nameColor,
            fontSize: 13,
            lineHeight: 1.2,
            wordBreak: 'break-all',
            display: 'inline-block',
          }}
          title={name}
        >
          {name}
        </span>
        {nameExtra}
      </div>

      {remarkPlacement === 'bottom' ? (
        <>
          {(hasMid || modelId) && (
            <div
              style={{
                fontSize: 11,
                lineHeight: 1.3,
                color: monoMutedColor,
                fontFamily: 'monospace',
                wordBreak: 'break-all',
              }}
              title={hasMid && modelId ? `MID: ${mid} | ${modelId}` : hasMid ? `MID: ${mid}` : modelId}
            >
              {hasMid ? `MID: ${mid}` : ''}
              {hasMid && modelId ? ` | ${modelId}` : !hasMid && modelId ? modelId : ''}
            </div>
          )}
          {remark && (
            <div
              style={{
                fontSize: 12,
                lineHeight: 1.3,
                color: midLineColor,
                wordBreak: 'break-word',
              }}
              title={remark}
            >
              {remark}
            </div>
          )}
        </>
      ) : (
        <>
          {(hasMid || remark) && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 6,
                flexWrap: 'wrap',
                lineHeight: 1.3,
                fontSize: 12,
                color: midLineColor,
              }}
              title={hasMid && remark ? `MID: ${mid} | ${remark}` : hasMid ? `MID: ${mid}` : remark}
            >
              {hasMid && (
                <span style={{ fontSize: 11, fontFamily: 'monospace', flexShrink: 0 }}>
                  MID: {mid}
                </span>
              )}
              {remark && <span style={{ wordBreak: 'break-word' }}>{hasMid ? `| ${remark}` : remark}</span>}
            </div>
          )}
          {modelId && (
            <div
              style={{
                fontSize: 11,
                lineHeight: 1.3,
                color: monoMutedColor,
                fontFamily: 'monospace',
                wordBreak: 'break-all',
              }}
              title={modelId}
            >
              {modelId}
            </div>
          )}
        </>
      )}
    </div>
  );
};

export default PlaygroundModelNameCell;
