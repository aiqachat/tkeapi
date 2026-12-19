/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { Button, Input, Modal, Switch, Typography } from 'antd';
import { SettingOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import {
  isPromptOptimizeKind,
  parsePromptOptimizeBinding,
  seedPromptOptimize,
  type PromptOptimizeBinding,
} from './promptOptimize';

const { Text } = Typography;
const { TextArea } = Input;

type Props = {
  mode: 'scheme' | 'model';
  schemeType: string;
  value: unknown;
  inheritValue?: unknown;
  inheritSchemeName?: string;
  isLight?: boolean;
  onChange: (next: PromptOptimizeBinding | null) => void;
};

const SchemePromptOptimizeField: React.FC<Props> = ({
  mode,
  schemeType,
  value,
  inheritValue,
  isLight,
  onChange,
}) => {
  const { t } = useTranslation('playground_2026');
  const kind = isPromptOptimizeKind(schemeType) ? schemeType : '';
  const label = isLight ? '#1f2937' : '#fff';
  const own = parsePromptOptimizeBinding(value);
  const inherit = useMemo(
    () => (kind ? seedPromptOptimize(inheritValue, kind) : { enabled: false, body: '' }),
    [inheritValue, kind],
  );
  const current = own ?? inherit;
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(current.body);
  const [baseline, setBaseline] = useState(current.body);

  if (!kind) return null;

  const commit = (next: PromptOptimizeBinding) => {
    if (mode === 'model'
      && next.enabled === inherit.enabled
      && next.body === inherit.body) {
      onChange(null);
      return;
    }
    onChange(next);
  };

  const openConfig = () => {
    const next = seedPromptOptimize(own ?? inherit, kind);
    commit({ ...next, enabled: true });
    setDraft(next.body);
    setBaseline(next.body);
    setOpen(true);
  };

  return (
    <div
      style={{
        padding: '6px 10px',
        borderRadius: 8,
        background: isLight ? '#f9fafb' : '#1f1f1f',
        border: isLight ? '1px solid #e5e7eb' : '1px solid #303030',
      }}
    >
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
        <Text strong style={{ color: label, fontSize: 13 }}>{t('admin_po_title', '优化指令')}</Text>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          {current.enabled && (
            <Button size="small" icon={<SettingOutlined />} onClick={openConfig}>
              {t('admin_isp_btn_config', '配置')}
            </Button>
          )}
          <Switch
            size="small"
            checked={current.enabled}
            onChange={(v) => {
              if (!v) setOpen(false);
              const body = (own ?? inherit).body;
              commit(seedPromptOptimize({ enabled: v, body }, kind));
            }}
          />
        </div>
      </div>
      <Modal
        title={t('admin_po_title', '优化指令')}
        open={open}
        zIndex={1100}
        width={580}
        styles={{
          header: { marginBottom: 8 },
          body: { paddingTop: 2 },
          footer: { marginTop: 10 },
        }}
        onCancel={() => {
          commit({ enabled: true, body: baseline });
          setOpen(false);
        }}
        footer={
          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6 }}>
            <Button
              size="small"
              onClick={() => {
                const next = seedPromptOptimize({ enabled: true, body: '' }, kind);
                setDraft(next.body);
              }}
            >
              {t('admin_reset', '重置')}
            </Button>
            <Button
              size="small"
              onClick={() => {
                commit({ enabled: true, body: baseline });
                setOpen(false);
              }}
            >
              {t('admin_cancel', '取消')}
            </Button>
            <Button
              size="small"
              type="primary"
              onClick={() => {
                commit({ enabled: true, body: draft });
                setOpen(false);
              }}
            >
              {t('admin_done', '完成')}
            </Button>
          </div>
        }
      >
        <TextArea
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          autoSize={{ minRows: 8, maxRows: 18 }}
          placeholder={t('admin_po_modal_ph', '输入提示词优化系统指令')}
        />
      </Modal>
    </div>
  );
};

export default SchemePromptOptimizeField;
