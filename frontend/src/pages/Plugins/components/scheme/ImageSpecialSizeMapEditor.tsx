/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useState } from 'react';
import { Button, Input, Modal, Typography } from 'antd';
import { useTranslation } from 'react-i18next';
import type { ImageSpecialSizeMap } from './types';
import { lookupPixelSize, normalizeSizeMap } from './imageSpecialParams';

const { Text } = Typography;

type Props = {
  open: boolean;
  ratios: string[];
  resolutions: string[];
  value?: ImageSpecialSizeMap;
  isLight: boolean;
  onCancel: () => void;
  onOk: (next: ImageSpecialSizeMap | undefined) => void;
};

function usableRatios(ratios: string[]): string[] {
  return ratios.map((r) => String(r).trim()).filter((r) => r && r !== 'auto' && r !== '智能');
}

function buildDraft(
  ratios: string[],
  resolutions: string[],
  sizeMap?: ImageSpecialSizeMap,
): ImageSpecialSizeMap {
  const draft: ImageSpecialSizeMap = {};
  for (const reso of resolutions) {
    const key = String(reso).trim();
    if (!key) continue;
    draft[key] = {};
    for (const ratio of ratios) {
      draft[key][ratio] = lookupPixelSize(key, ratio, sizeMap) || '';
    }
  }
  return draft;
}

const ImageSpecialSizeMapEditor: React.FC<Props> = ({
  open,
  ratios,
  resolutions,
  value,
  isLight,
  onCancel,
  onOk,
}) => {
  const { t } = useTranslation('playground_2026');
  const rows = useMemo(() => usableRatios(ratios), [ratios]);
  const cols = useMemo(
    () => resolutions.map((r) => String(r).trim()).filter(Boolean),
    [resolutions],
  );
  const [draft, setDraft] = useState<ImageSpecialSizeMap>({});

  useEffect(() => {
    if (!open) return;
    setDraft(buildDraft(rows, cols, value));
  }, [open]); // 仅打开时灌入，避免输入被父级重渲染冲掉

  const muted = isLight ? 'rgba(0,0,0,0.45)' : 'rgba(255,255,255,0.45)';
  const border = isLight ? '1px solid #e5e7eb' : '1px solid rgba(255,255,255,0.12)';
  const headBg = isLight ? '#f4f4f5' : '#27272a';
  const cellBg = isLight ? '#fff' : '#18181b';
  const empty = !rows.length || !cols.length;

  const setCell = (reso: string, ratio: string, raw: string) => {
    setDraft((prev) => ({
      ...prev,
      [reso]: { ...(prev[reso] || {}), [ratio]: raw },
    }));
  };

  const width = Math.min(920, Math.max(520, 148 + cols.length * 132));

  return (
    <Modal
      title={t('admin_isp_size_map_title', '关联配置')}
      open={open}
      onCancel={onCancel}
      width={width}
      zIndex={1200}
      styles={{
        header: { marginBottom: 8 },
        body: { paddingTop: 2 },
        footer: { marginTop: 10 },
      }}
      destroyOnHidden
      footer={
        <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 6 }}>
          <Button size="small" onClick={onCancel}>{t('admin_cancel', '取消')}</Button>
          <Button
            size="small"
            type="primary"
            disabled={empty}
            onClick={() => onOk(normalizeSizeMap(draft))}
          >
            {t('admin_confirm', '确定')}
          </Button>
        </div>
      }
    >
      {empty ? (
        <Text style={{ color: muted, fontSize: 12 }}>{t('admin_isp_map_empty', '请先配置图片比例和分辨率')}</Text>
      ) : (
        <div style={{ overflowX: 'auto' }}>
          <table
            style={{
              width: '100%',
              borderCollapse: 'collapse',
              fontSize: 12,
              border,
              borderRadius: 8,
              overflow: 'hidden',
            }}
          >
            <thead>
              <tr>
                <th
                  style={{
                    background: headBg,
                    border,
                    padding: '5px 8px',
                    textAlign: 'left',
                    whiteSpace: 'nowrap',
                    minWidth: 76,
                    fontWeight: 600,
                  }}
                >
                  {t('admin_isp_title_ratio', '图片比例')}
                </th>
                {cols.map((reso) => (
                  <th
                    key={reso}
                    style={{
                      background: headBg,
                      border,
                      padding: '5px 8px',
                      textAlign: 'center',
                      whiteSpace: 'nowrap',
                      minWidth: 110,
                      fontWeight: 600,
                    }}
                  >
                    {reso}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((ratio) => (
                <tr key={ratio}>
                  <th
                    style={{
                      background: headBg,
                      border,
                      padding: '4px 8px',
                      textAlign: 'left',
                      fontWeight: 500,
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {ratio}
                  </th>
                  {cols.map((reso) => (
                    <td key={`${ratio}-${reso}`} style={{ border, padding: 4, background: cellBg }}>
                      <Input
                        size="small"
                        value={draft[reso]?.[ratio] || ''}
                        placeholder={t('admin_isp_wh_ph', '宽x高')}
                        onChange={(e) => setCell(reso, ratio, e.target.value)}
                      />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Modal>
  );
};

export default ImageSpecialSizeMapEditor;
