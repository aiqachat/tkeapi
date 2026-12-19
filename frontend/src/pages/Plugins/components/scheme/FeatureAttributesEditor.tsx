/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState } from 'react';
import { Input, Tag, Typography } from 'antd';
import { useTranslation } from 'react-i18next';
import { localizeSchemePhrase } from './schemeParamUtils';

const { Text } = Typography;

type Props = {
  value: string[];
  options: string[];
  onChange: (next: string[]) => void;
  isLight: boolean;
};

/** 与站点模型管理「二级功能属性选择」同一套勾选 + 自定义标签 */
const FeatureAttributesEditor: React.FC<Props> = ({ value, options, onChange, isLight }) => {
  const { t } = useTranslation('playground_2026');
  const [inputValue, setInputValue] = useState('');
  const selected = Array.isArray(value) ? value : [];

  const toggleOption = (opt: string) => {
    onChange(selected.includes(opt) ? selected.filter((v) => v !== opt) : [...selected, opt]);
  };

  const handleAddCustom = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== 'Enter' || !inputValue.trim()) return;
    e.preventDefault();
    const newTag = inputValue.trim();
    if (!selected.includes(newTag)) onChange([...selected, newTag]);
    setInputValue('');
  };

  const customTags = selected.filter((v) => !options.includes(v));

  return (
    <div>
      <div style={{ marginBottom: 6 }}>
        <Text strong style={{ fontSize: 12.5 }}>{t('admin_feature_editor_title', '功能属性')}</Text>
      </div>
      <div
        style={{
          padding: '8px 10px',
          borderRadius: 8,
          background: isLight ? '#fff' : 'rgba(255,255,255,0.02)',
          border: isLight ? '1px solid #e5e4e7' : '1px solid #303030',
        }}
      >
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5, alignItems: 'center' }}>
          {options.map((opt) => (
            <Tag.CheckableTag
              key={opt}
              checked={selected.includes(opt)}
              onChange={() => toggleOption(opt)}
              style={{
                margin: 0,
                borderRadius: 8,
                border: '1px solid',
                borderColor: selected.includes(opt) ? 'transparent' : 'var(--border-color, rgba(128,128,128,0.22))',
                padding: '2px 9px',
                fontSize: 12,
                lineHeight: '20px',
              }}
            >
              {localizeSchemePhrase(opt)}
            </Tag.CheckableTag>
          ))}
          {customTags.map((opt) => (
            <Tag
              key={opt}
              closable
              onClose={(e) => {
                e.preventDefault();
                onChange(selected.filter((v) => v !== opt));
              }}
              color="blue"
              style={{ margin: 0, borderRadius: 8, padding: '2px 9px', fontSize: 12, border: 'none', lineHeight: '20px' }}
            >
              {localizeSchemePhrase(opt)}
            </Tag>
          ))}
          <Input
            size="small"
            style={{ width: 128, height: 26, borderRadius: 8, fontSize: 12 }}
            placeholder={t('admin_feature_editor_ph', '+ 自定义并回车')}
            value={inputValue}
            onChange={(e) => setInputValue(e.target.value)}
            onKeyDown={handleAddCustom}
          />
        </div>
      </div>
    </div>
  );
};

export default FeatureAttributesEditor;
