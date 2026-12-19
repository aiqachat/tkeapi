/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { Button, Input, Modal, Select, Switch, Typography } from 'antd';
import { SettingOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import {
  VOICE_CATALOG_DOUBAO_TTS_2,
  VOICE_CATALOG_SPECS,
  catalogVoices,
  getVoiceCatalogSpec,
  seedVoiceLibrary,
  voiceLibrarySame,
  type VoiceCatalogs,
  type VoiceLibraryBinding,
} from './voiceLibrary';

const { Text } = Typography;

type Props = {
  mode: 'scheme' | 'model';
  schemeType: string;
  value: unknown;
  inheritValue?: unknown;
  inheritSchemeName?: string;
  catalogs?: VoiceCatalogs;
  isLight?: boolean;
  onChange: (next: VoiceLibraryBinding | null) => void;
};

const SchemeVoiceLibraryField: React.FC<Props> = ({
  mode,
  schemeType,
  value,
  inheritValue,
  catalogs,
  isLight,
  onChange,
}) => {
  const { t } = useTranslation('playground_2026');
  const muted = isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)';
  const label = isLight ? '#1f2937' : '#fff';
  const inherit = useMemo(
    () => seedVoiceLibrary(inheritValue, catalogs),
    [inheritValue, catalogs],
  );
  const own = value == null ? null : seedVoiceLibrary(value, catalogs);
  const current = own ?? inherit;
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<VoiceLibraryBinding>(current);
  const [baseline, setBaseline] = useState<VoiceLibraryBinding>(current);
  const [customDraft, setCustomDraft] = useState('');

  const catalogOptions = useMemo(
    () => VOICE_CATALOG_SPECS.map((s) => ({ value: s.id, label: t(s.labelKey, s.fallbackLabel) })),
    [t],
  );
  const draftSpec = getVoiceCatalogSpec(draft.catalog);

  if (schemeType !== 'audio') return null;

  const commit = (next: VoiceLibraryBinding) => {
    const normalized = seedVoiceLibrary(next, catalogs);
    if (mode === 'model' && voiceLibrarySame(normalized, inherit)) {
      onChange(null);
      return;
    }
    onChange(normalized);
  };

  const openConfig = () => {
    const next = seedVoiceLibrary({ ...current, enabled: true }, catalogs);
    commit(next);
    setDraft(next);
    setBaseline(next);
    setCustomDraft('');
    setOpen(true);
  };

  const voiceOptions = useMemo(() => {
    const sceneKeyMap: Record<string, string> = {
      通用: 'voice_scene_general',
      角色: 'voice_scene_character',
      客服: 'voice_scene_customer',
      配音: 'voice_scene_dubbing',
      教育: 'voice_scene_education',
      有声: 'voice_scene_audiobook',
      多语种: 'voice_scene_multilingual',
    };
    const stock = catalogVoices(catalogs, draft.catalog || VOICE_CATALOG_DOUBAO_TTS_2);
    const extras = (draft.custom || []).map((c) => ({
      id: c.id,
      name: c.name,
      scene: '通用',
    }));
    const byId = new Map(stock.map((v) => [v.id, v]));
    extras.forEach((v) => {
      if (!byId.has(v.id)) byId.set(v.id, v);
    });
    return [...byId.values()].map((v) => {
      const sceneKey = sceneKeyMap[v.scene];
      const sceneLabel = sceneKey ? t(sceneKey, v.scene) : v.scene;
      return {
        value: v.id,
        label: `${v.name} · ${sceneLabel}`,
      };
    });
  }, [catalogs, draft.catalog, draft.custom, t]);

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
        <Text strong style={{ color: label, fontSize: 13 }}>{t('admin_vl_title', '音色')}</Text>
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
              commit(seedVoiceLibrary({ ...current, enabled: v }, catalogs));
            }}
          />
        </div>
      </div>
      <Modal
        title={t('admin_vl_title', '音色')}
        open={open}
        zIndex={1100}
        width={560}
        styles={{
          header: { marginBottom: 8 },
          body: { paddingTop: 2 },
          footer: { marginTop: 10 },
        }}
        onCancel={() => {
          commit(baseline);
          setOpen(false);
        }}
        footer={
          <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6 }}>
            <Button
              size="small"
              onClick={() => {
                const next = seedVoiceLibrary({ enabled: true }, catalogs);
                setDraft(next);
              }}
            >
              {t('admin_reset', '重置')}
            </Button>
            <Button
              size="small"
              onClick={() => {
                commit(baseline);
                setOpen(false);
              }}
            >
              {t('admin_cancel', '取消')}
            </Button>
            <Button
              size="small"
              type="primary"
              onClick={() => {
                commit({ ...draft, enabled: true });
                setOpen(false);
              }}
            >
              {t('admin_done', '完成')}
            </Button>
          </div>
        }
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
          <div>
            <Text style={{ display: 'block', fontSize: 11.5, marginBottom: 3, color: muted }}>{t('admin_scheme_voice_catalog', '音色目录')}</Text>
            <Select
              size="small"
              value={draft.catalog}
              options={catalogOptions}
              style={{ width: '100%' }}
              onChange={(catalog) => setDraft(seedVoiceLibrary({ ...draft, catalog }, catalogs))}
            />
          </div>
          <div>
            <Text style={{ display: 'block', fontSize: 11.5, marginBottom: 3, color: muted }}>{t('admin_scheme_voice_default', '默认音色')}</Text>
            <Select
              size="small"
              showSearch
              optionFilterProp="label"
              value={draft.default}
              options={voiceOptions}
              style={{ width: '100%' }}
              onChange={(id) => setDraft({ ...draft, default: id })}
            />
          </div>
          <div>
            <Text style={{ display: 'block', fontSize: 11.5, marginBottom: 3, color: muted }}>
              {t('admin_scheme_voice_allowlist', '可选白名单（空=全部）')}
            </Text>
            <Select
              size="small"
              mode="multiple"
              allowClear
              showSearch
              optionFilterProp="label"
              value={draft.allowlist || []}
              options={voiceOptions}
              style={{ width: '100%' }}
              placeholder={t('admin_scheme_voice_unlimited', '不限制')}
              onChange={(allowlist) => setDraft({ ...draft, allowlist: allowlist.length ? allowlist : undefined })}
            />
          </div>
          <div>
            <Text style={{ display: 'block', fontSize: 11.5, marginBottom: 3, color: muted }}>
              {t(draftSpec.customLabelKey, draftSpec.customFallbackLabel)}
            </Text>
            <div style={{ display: 'flex', gap: 6 }}>
              <Input
                size="small"
                value={customDraft}
                placeholder={draftSpec.customPlaceholder}
                onChange={(e) => setCustomDraft(e.target.value)}
              />
              <Button
                size="small"
                onClick={() => {
                  const id = customDraft.trim();
                  if (!id) return;
                  const custom = [...(draft.custom || [])];
                  if (!custom.some((c) => c.id === id)) custom.push({ id, name: id });
                  setDraft(seedVoiceLibrary({ ...draft, custom }, catalogs));
                  setCustomDraft('');
                }}
              >
                {t('admin_scheme_voice_add', '添加')}
              </Button>
            </div>
            {(draft.custom || []).length > 0 && (
              <div style={{ marginTop: 6, display: 'flex', flexDirection: 'column', gap: 2 }}>
                {(draft.custom || []).map((c) => (
                  <div key={c.id} style={{ display: 'flex', justifyContent: 'space-between', gap: 8, alignItems: 'center' }}>
                    <Text style={{ fontSize: 12, color: label }}>{c.name}</Text>
                    <Button
                      type="link"
                      size="small"
                      style={{ height: 20, padding: '0 4px' }}
                      onClick={() => {
                        const custom = (draft.custom || []).filter((x) => x.id !== c.id);
                        setDraft(seedVoiceLibrary({ ...draft, custom }, catalogs));
                      }}
                    >
                      {t('admin_scheme_voice_remove', '移除')}
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      </Modal>
    </div>
  );
};

export default SchemeVoiceLibraryField;
