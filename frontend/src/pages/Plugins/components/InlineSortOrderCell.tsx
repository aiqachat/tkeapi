/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState } from 'react';
import { Button, InputNumber } from 'antd';
import { CheckOutlined, CloseOutlined, EditOutlined } from '@ant-design/icons';

interface InlineSortOrderCellProps {
  value: number;
  isLight: boolean;
  isEditing: boolean;
  onStartEdit: () => void;
  onCancelEdit: () => void;
  onSave: (value: number) => void;
  saveTitle?: string;
  cancelTitle?: string;
  editTitle?: string;
}

/** 表格行内「页面排序」展示与点击编辑单元格 */
const InlineSortOrderCell: React.FC<InlineSortOrderCellProps> = ({
  value,
  isLight,
  isEditing,
  onStartEdit,
  onCancelEdit,
  onSave,
  saveTitle = '保存',
  cancelTitle = '取消',
  editTitle = '修改页面排序',
}) => {
  const [draft, setDraft] = useState<number>(value);

  if (isEditing) {
    return (
      <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4 }}>
        <InputNumber
          size="small"
          min={0}
          max={9999}
          autoFocus
          value={draft}
          onChange={(val) => setDraft(val ?? 0)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') onSave(draft);
            else if (e.key === 'Escape') onCancelEdit();
          }}
          style={{ width: 66 }}
        />
        <Button
          type="text"
          size="small"
          icon={<CheckOutlined style={{ color: '#52c41a', fontSize: 12 }} />}
          onClick={() => onSave(draft)}
          style={{ padding: '0 4px', height: 22, minWidth: 22 }}
          title={saveTitle}
        />
        <Button
          type="text"
          size="small"
          icon={
            <CloseOutlined
              style={{
                color: isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
                fontSize: 12,
              }}
            />
          }
          onClick={onCancelEdit}
          style={{ padding: '0 4px', height: 22, minWidth: 22 }}
          title={cancelTitle}
        />
      </div>
    );
  }

  return (
    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
      <span style={{ fontSize: 13, fontFamily: 'monospace', minWidth: 16 }}>
        {value}
      </span>
      <Button
        type="text"
        size="small"
        icon={
          <EditOutlined
            style={{
              fontSize: 13,
              color: isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)',
            }}
          />
        }
        onClick={() => {
          setDraft(value);
          onStartEdit();
        }}
        style={{ padding: '0 4px', height: 22, minWidth: 22 }}
        title={editTitle}
      />
    </div>
  );
};

export default InlineSortOrderCell;
