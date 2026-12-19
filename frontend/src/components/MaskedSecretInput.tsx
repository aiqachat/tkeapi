/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useRef, useState } from 'react';
import { App, Button, Input, Space, Tooltip, Typography } from 'antd';
import {
  CheckOutlined, CopyOutlined, DeleteOutlined,
  EyeInvisibleOutlined, EyeOutlined, LockOutlined, RollbackOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { copyToClipboard } from '../utils/clipboard';

const { Text } = Typography;

export interface MaskedSecretInputProps {
  value?: string;
  onChange?: (val: string) => void;
  placeholder?: string;
  allowClear?: boolean;
  allowClearSaved?: boolean;
  disabled?: boolean;
  multiline?: boolean;
  rows?: number;
  plainWhenEditing?: boolean;
  maxLength?: number;
  autoComplete?: string;
  /** 外置掩码展示（表单值为空代表“留空不变”时传入，如 `******` 或 `sk-a****wxyz`） */
  savedMask?: string;
  /** 按需拉取明文回调：由调用方通过安全守卫验证后将明文传入 onPlain */
  onRequestPlain?: (onPlain: (plain: string) => void | Promise<void>) => void;
}

const isMaskedValue = (val?: string): boolean =>
  typeof val === 'string' && val.includes('****');

/**
 * 极简脱敏密钥安全输入框（兼容 Ant Design Form 受控字段）：
 * - 已保存为掩码（`******`）时默认直接可输入或粘贴覆盖，不填则保留原密钥不变；
 * - 误输入后全删空时自动恢复原掩码值；内置按需「查看（60 秒自动销毁）/ 复制 / 清空」按钮。
 */
const MaskedSecretInput: React.FC<MaskedSecretInputProps> = ({
  value, onChange, placeholder, allowClear, allowClearSaved,
  disabled, multiline, rows = 4, plainWhenEditing, maxLength,
  autoComplete = 'new-password', savedMask, onRequestPlain,
}) => {
  const { t } = useTranslation();
  const { message } = App.useApp();

  const [revealedPlain, setRevealedPlain] = useState<string | null>(null);
  const [showDraft, setShowDraft] = useState(false);
  const [clearedSaved, setClearedSaved] = useState(false);
  const [copied, setCopied] = useState(false);
  const savedMaskRef = useRef('');
  const internalChangeRef = useRef(false);

  const hasSavedMaskProp = isMaskedValue(savedMask) && !value;
  const activeMask = isMaskedValue(value) ? (value ?? '') : (hasSavedMaskProp ? (savedMask ?? '') : '');
  const isSavedMasked = Boolean(activeMask);
  const isViewingSavedPlain = isSavedMasked && revealedPlain !== null;
  const displayValue = isViewingSavedPlain ? revealedPlain : isMaskedValue(value) ? '' : (value ?? '');

  useEffect(() => {
    if (internalChangeRef.current) {
      internalChangeRef.current = false;
      return;
    }
    savedMaskRef.current = typeof value === 'string' && isMaskedValue(value) ? value : '';
    setRevealedPlain(null);
    setShowDraft(false);
    setClearedSaved(false);
    setCopied(false);
  }, [value, savedMask]);

  useEffect(() => {
    if (revealedPlain === null) return;
    const timer = window.setTimeout(() => setRevealedPlain(null), 60_000);
    return () => window.clearTimeout(timer);
  }, [revealedPlain]);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const emitChange = (next: string) => {
    internalChangeRef.current = true;
    onChange?.(next);
  };

  const handleInputChange = (next: string) => {
    if (isViewingSavedPlain) setRevealedPlain(null);
    if (next === '' && !isMaskedValue(savedMask) && savedMaskRef.current && !clearedSaved) {
      emitChange(savedMaskRef.current);
      return;
    }
    setClearedSaved(false);
    emitChange(next);
  };

  const requestPlainOrWarn = (onPlain: (plain: string) => void | Promise<void>) => {
    onRequestPlain?.(async (plain) => {
      if (!plain) {
        message.warning(t('common.secret_empty', '当前未保存明文密钥'));
        return;
      }
      await onPlain(plain);
    });
  };

  const handleToggleReveal = () => {
    if (isViewingSavedPlain) setRevealedPlain(null);
    else if (isSavedMasked) requestPlainOrWarn((plain) => setRevealedPlain(plain));
    else setShowDraft((v) => !v);
  };

  const handleCopy = () => {
    const doCopy = async (text: string) => {
      if (await copyToClipboard(text)) setCopied(true);
      else message.error(t('common.copy_failed', '复制失败'));
    };
    if (displayValue) void doCopy(displayValue);
    else if (isSavedMasked) requestPlainOrWarn(doCopy);
  };

  const handleClearSaved = () => {
    setRevealedPlain(null);
    setClearedSaved(true);
    emitChange('');
  };

  const handleRestoreCleared = () => {
    if (!savedMaskRef.current) return;
    setClearedSaved(false);
    emitChange(savedMaskRef.current);
  };

  const effectivePlaceholder = isSavedMasked
    ? /^\*+$/.test(activeMask)
      ? t('common.secret_masked_placeholder', '已加密保存（直接输入覆盖，不填不变）')
      : t('common.secret_partial_masked_placeholder', '{{mask}}（直接输入覆盖，不填不变）', { mask: activeMask })
    : clearedSaved
      ? t('common.secret_cleared_placeholder', '已标记清空，保存后移除原密钥（可直接输入新值）')
      : placeholder;

  const canReveal = (isSavedMasked && Boolean(onRequestPlain)) || (!isSavedMasked && !plainWhenEditing && Boolean(displayValue));
  const canCopy = (isSavedMasked && Boolean(onRequestPlain)) || Boolean(displayValue);
  const canClearSaved = !disabled && Boolean(allowClearSaved) && isMaskedValue(value);
  const canUndoClear = !disabled && clearedSaved && Boolean(savedMaskRef.current);
  const copyIcon = copied ? <CheckOutlined style={{ color: '#10b981' }} /> : <CopyOutlined />;
  const revealIcon = isViewingSavedPlain || showDraft ? <EyeInvisibleOutlined /> : <EyeOutlined />;

  if (multiline) {
    return (
      <div>
        {(isSavedMasked || clearedSaved) && (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, marginBottom: 4, flexWrap: 'wrap' }}>
            <Text type={isViewingSavedPlain ? undefined : 'secondary'} style={{ fontSize: 12, color: isViewingSavedPlain ? '#10b981' : undefined }}>
              {isViewingSavedPlain
                ? t('common.secret_revealed_hint', '明文展示中（60 秒自动隐藏）')
                : clearedSaved
                  ? t('common.secret_cleared_hint', '已标记清空，保存后移除原密钥')
                  : <><LockOutlined style={{ color: '#10b981', marginRight: 4 }} />{t('common.secret_multiline_keep_hint', '已加密保存，直接粘贴覆盖，不填不变')}</>}
            </Text>
            <Space size={2}>
              {isSavedMasked && onRequestPlain && (
                <>
                  <Button size="small" type="text" icon={revealIcon} onClick={handleToggleReveal}>
                    {isViewingSavedPlain ? t('common.hide', '隐藏') : t('common.view', '查看')}
                  </Button>
                  <Button size="small" type="text" icon={copyIcon} onClick={handleCopy}>
                    {copied ? t('common.copied', '已复制') : t('common.copy', '复制')}
                  </Button>
                </>
              )}
              {canClearSaved && <Button size="small" type="text" danger icon={<DeleteOutlined />} onClick={handleClearSaved}>{t('common.clear', '清空')}</Button>}
              {canUndoClear && <Button size="small" type="text" icon={<RollbackOutlined />} onClick={handleRestoreCleared}>{t('common.undo', '撤销')}</Button>}
            </Space>
          </div>
        )}
        <Input.TextArea
          rows={rows}
          value={displayValue}
          onChange={(e) => handleInputChange(e.target.value)}
          placeholder={effectivePlaceholder}
          disabled={disabled}
          maxLength={maxLength}
          style={{ fontFamily: 'monospace', fontSize: 12 }}
        />
      </div>
    );
  }

  const iconBtnStyle: React.CSSProperties = { padding: '0 4px', height: 22 };
  return (
    <Input
      type={isViewingSavedPlain || plainWhenEditing || showDraft || displayValue === '' ? 'text' : 'password'}
      value={displayValue}
      onChange={(e) => handleInputChange(e.target.value)}
      placeholder={effectivePlaceholder}
      allowClear={Boolean(allowClear) && !isSavedMasked && Boolean(displayValue)}
      disabled={disabled}
      maxLength={maxLength}
      autoComplete={plainWhenEditing ? 'off' : autoComplete}
      prefix={isSavedMasked && !isViewingSavedPlain
        ? <Tooltip title={t('common.secret_keep_unchanged_tooltip', '已加密保存，直接输入新值覆盖，不填保持不变')}><LockOutlined style={{ color: '#10b981' }} /></Tooltip>
        : undefined}
      suffix={canReveal || canCopy || canClearSaved || canUndoClear ? (
        <Space size={0}>
          {canReveal && <Tooltip title={isViewingSavedPlain || showDraft ? t('common.hide', '隐藏') : t('common.view_plain_secret', '查看明文')}><Button size="small" type="text" tabIndex={-1} style={iconBtnStyle} icon={revealIcon} onClick={handleToggleReveal} /></Tooltip>}
          {canCopy && <Tooltip title={copied ? t('common.copied', '已复制') : t('common.copy_plain_secret', '复制明文')}><Button size="small" type="text" tabIndex={-1} style={iconBtnStyle} icon={copyIcon} onClick={handleCopy} /></Tooltip>}
          {canClearSaved && <Tooltip title={t('common.clear_secret_tip', '清空已保存密钥')}><Button size="small" type="text" danger tabIndex={-1} style={iconBtnStyle} icon={<DeleteOutlined />} onClick={handleClearSaved} /></Tooltip>}
          {canUndoClear && <Tooltip title={t('common.undo_clear_secret', '撤销清空，保留原密钥')}><Button size="small" type="text" tabIndex={-1} style={iconBtnStyle} icon={<RollbackOutlined />} onClick={handleRestoreCleared} /></Tooltip>}
        </Space>
      ) : undefined}
    />
  );
};

export default MaskedSecretInput;
