/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useMemo, useState } from 'react';
import { Check, Layers, Search, SlidersHorizontal, Sparkles } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import SmartSvgIcon from '../../components/SmartSvgIcon';
import {
  DEFAULT_TEAM_MODEL_ICON,
  resolveTeamModelIconSrc,
  type Palette,
  type TeamAvailableModel,
} from './shared';

interface TeamModelPickerProps {
  availableModels: TeamAvailableModel[];
  loading?: boolean;
  value: string[];
  onChange: (next: string[]) => void;
  unlimited?: boolean;
  unlimitedLabel?: string;
  unlimitedTitle?: string;
  unlimitedDescription?: string;
  unlimitedBadge?: string;
  onSelectUnlimited?: () => void;
  onSelectCustom?: () => void;
  statusHint?: React.ReactNode;
  emptyText?: string;
  palette: Palette;
  maxHeight?: number;
}

const PLAYGROUND_FILTER_KEY = '__playground__';

const TeamModelPicker: React.FC<TeamModelPickerProps> = ({
  availableModels,
  loading = false,
  value,
  onChange,
  unlimited = false,
  unlimitedLabel,
  unlimitedTitle,
  unlimitedDescription,
  unlimitedBadge,
  onSelectUnlimited,
  onSelectCustom,
  statusHint,
  emptyText,
  palette: p,
  maxHeight = 360,
}) => {
  const { t } = useTranslation();
  const [keyword, setKeyword] = useState('');
  const [activeType, setActiveType] = useState<string>('all');

  const selectedSet = useMemo(() => new Set(value), [value]);

  const playgroundCount = useMemo(
    () => availableModels.filter((m) => Boolean(m.in_playground_2026)).length,
    [availableModels],
  );

  const typeNames = useMemo(() => {
    const set = new Set<string>();
    for (const m of availableModels) {
      const t = (m.type_name || '').trim();
      if (t) set.add(t);
    }
    return Array.from(set);
  }, [availableModels]);

  const availableIdSet = useMemo(
    () => new Set(availableModels.map((m) => m.model_id)),
    [availableModels],
  );

  const staleIds = useMemo(
    () => (loading ? [] : value.filter((id) => !availableIdSet.has(id))),
    [loading, value, availableIdSet],
  );

  const filteredModels = useMemo(() => {
    const q = keyword.trim().toLowerCase();
    return availableModels.filter((m) => {
      if (activeType === PLAYGROUND_FILTER_KEY) {
        if (!m.in_playground_2026) return false;
      } else if (activeType !== 'all' && (m.type_name || '').trim() !== activeType) {
        return false;
      }
      if (!q) return true;
      return (
        m.model_id.toLowerCase().includes(q) ||
        m.name.toLowerCase().includes(q) ||
        (m.provider_name || '').toLowerCase().includes(q) ||
        (m.type_name || '').toLowerCase().includes(q)
      );
    });
  }, [availableModels, activeType, keyword]);

  const toggleModel = (modelId: string) => {
    if (selectedSet.has(modelId)) {
      onChange(value.filter((id) => id !== modelId));
    } else {
      onChange([...value, modelId]);
    }
  };

  const selectFiltered = () => {
    const next = [...value];
    for (const m of filteredModels) {
      if (!selectedSet.has(m.model_id)) {
        next.push(m.model_id);
      }
    }
    onChange(next);
  };

  const clearFiltered = () => {
    const filteredIds = new Set(filteredModels.map((m) => m.model_id));
    onChange(value.filter((id) => !filteredIds.has(id)));
  };

  const removeStaleIds = () => {
    const staleSet = new Set(staleIds);
    onChange(value.filter((id) => !staleSet.has(id)));
  };

  const allFilteredChecked = useMemo(
    () => filteredModels.length > 0 && filteredModels.every((m) => selectedSet.has(m.model_id)),
    [filteredModels, selectedSet],
  );

  const pillBtnStyle = (active: boolean): React.CSSProperties => ({
    height: 28,
    padding: '0 10px',
    borderRadius: 8,
    border: `1px solid ${active ? p.primaryBg : p.outlineBorder}`,
    background: active ? p.primaryBg : p.outlineBg,
    color: active ? p.primaryText : p.outlineText,
    fontSize: 12,
    fontWeight: active ? 600 : 500,
    cursor: 'pointer',
    display: 'inline-flex',
    alignItems: 'center',
    gap: 4,
    whiteSpace: 'nowrap',
    flexShrink: 0,
    transition: 'all 0.15s ease',
  });

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 9 }}>
      <style>
        {`
          .tmp-hide-scroll {
            scrollbar-width: none;
            -ms-overflow-style: none;
          }
          .tmp-hide-scroll::-webkit-scrollbar {
            display: none;
          }
          .tmp-grid {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
            gap: 8px;
          }
          .tmp-panel-body {
            height: ${maxHeight + 96}px;
            display: flex;
            flex-direction: column;
            gap: 9px;
            min-height: 0;
          }
          .tmp-scroll-box {
            flex: 1;
            min-height: 0;
            overflow-y: auto;
          }
          .tmp-card {
            padding: 9px 11px;
          }
          @media (max-width: 640px) {
            .tmp-grid {
              grid-template-columns: 1fr;
              gap: 6px;
            }
            .tmp-panel-body {
              height: min(${maxHeight + 96}px, 56vh);
            }
            .tmp-card {
              padding: 7px 9px;
            }
            .tmp-hide-xs {
              display: none;
            }
          }
        `}
      </style>

      {/* 模式切换：全部模型支持 vs 指定模型 */}
      {onSelectUnlimited && (
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 8,
            flexWrap: 'nowrap',
            minHeight: 36,
            minWidth: 0,
          }}
        >
          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 3,
              padding: 3,
              borderRadius: 9,
              border: `1px solid ${p.cardBorder}`,
              background: p.subtleBg,
            }}
          >
            <button
              type="button"
              onClick={onSelectUnlimited}
              style={{
                height: 28,
                padding: '0 11px',
                borderRadius: 7,
                border: 'none',
                background: unlimited ? p.primaryBg : 'transparent',
                color: unlimited ? p.primaryText : p.textSecondary,
                fontSize: 12,
                fontWeight: unlimited ? 600 : 500,
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                whiteSpace: 'nowrap',
                transition: 'all 0.15s ease',
              }}
            >
              <Sparkles size={12.5} />
              {unlimitedLabel ?? t('teams.picker_all_models_supported', '全部模型支持')}
            </button>
            <button
              type="button"
              onClick={() => {
                if (onSelectCustom) {
                  onSelectCustom();
                } else {
                  onChange(value);
                }
              }}
              style={{
                height: 28,
                padding: '0 11px',
                borderRadius: 7,
                border: 'none',
                background: !unlimited ? p.primaryBg : 'transparent',
                color: !unlimited ? p.primaryText : p.textSecondary,
                fontSize: 12,
                fontWeight: !unlimited ? 600 : 500,
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
                whiteSpace: 'nowrap',
                transition: 'all 0.15s ease',
              }}
            >
              <SlidersHorizontal size={12.5} />
              {t('teams.picker_custom_models', '指定模型')}
              {!unlimited && value.length > 0 ? ` (${value.length})` : ''}
            </button>
          </div>
          {!unlimited && (
            <span
              style={{
                fontSize: 11.5,
                color: p.textSecondary,
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                minWidth: 0,
              }}
            >
              {statusHint ? (
                statusHint
              ) : (
                <>
                  {t('teams.picker_selected_prefix', '已选')}{' '}
                  <strong style={{ color: p.textPrimary, fontWeight: 600 }}>{value.length}</strong> / {availableModels.length}
                  <span className="tmp-hide-xs">
                    {t('teams.picker_status_whitelist_sub', ' · 新增需手动勾选')}
                  </span>
                </>
              )}
            </span>
          )}
        </div>
      )}

      {/* 固定高度内容区：切换模式与分类时弹窗尺寸保持恒定不变 */}
      <div className="tmp-panel-body">
        {unlimited ? (
          <div
            style={{
              flex: 1,
              minHeight: 0,
              borderRadius: 10,
              border: `1px solid ${p.cardBorder}`,
              background: p.subtleBg,
              padding: '28px 20px',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              textAlign: 'center',
              gap: 10,
            }}
          >
          <div style={{ position: 'relative', display: 'inline-flex' }}>
            <div
              style={{
                width: 56,
                height: 56,
                borderRadius: 16,
                background: p.iconBoxBg,
                border: `1px solid ${p.iconBoxBorder}`,
                color: p.textPrimary,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Layers size={26} strokeWidth={1.9} />
            </div>
            <span
              style={{
                position: 'absolute',
                right: -4,
                bottom: -4,
                width: 20,
                height: 20,
                borderRadius: '50%',
                background: p.primaryBg,
                color: p.primaryText,
                border: `2px solid ${p.subtleBg}`,
                display: 'inline-flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <Check size={11} strokeWidth={3} />
            </span>
          </div>

          <div style={{ fontSize: 15.5, fontWeight: 600, color: p.textPrimary, marginTop: 2 }}>
            {unlimitedTitle ?? t('teams.picker_all_models_supported', '全部模型支持')}
          </div>

          <div
            style={{
              fontSize: 12.5,
              color: p.textSecondary,
              maxWidth: 420,
              lineHeight: 1.65,
            }}
          >
            {unlimitedDescription ??
              (loading
                ? t(
                    'teams.picker_all_models_desc_plain',
                    '当前默认支持主号可见的全部模型，站点后续上架或更新新模型将自动生效，无需重新配置。',
                  )
                : t(
                    'teams.picker_all_models_desc',
                    '当前默认支持主号可见的全部模型（当前共 {{count}} 个），站点后续上架或更新新模型将自动生效，无需重新配置。',
                    { count: availableModels.length },
                  ))}
          </div>

          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 5,
              padding: '4px 10px',
              borderRadius: 999,
              fontSize: 11.5,
              fontWeight: 500,
              background: p.badgeBg,
              border: `1px solid ${p.badgeBorder}`,
              color: p.textSecondary,
            }}
          >
            <Check size={12} strokeWidth={2.5} style={{ color: p.textPrimary }} />
            <span>
              {unlimitedBadge ?? t('teams.picker_auto_sync_new_models', '站点上架新模型自动生效 · 无需配置')}
            </span>
          </div>

          {onSelectCustom && (
            <button
              type="button"
              onClick={onSelectCustom}
              style={{
                marginTop: 4,
                height: 30,
                padding: '0 13px',
                borderRadius: 8,
                border: `1px solid ${p.outlineBorder}`,
                background: p.outlineBg,
                color: p.outlineText,
                fontSize: 12,
                fontWeight: 500,
                cursor: 'pointer',
                display: 'inline-flex',
                alignItems: 'center',
                gap: 5,
              }}
            >
              <SlidersHorizontal size={12} />
              {t('teams.picker_switch_to_custom', '改为指定模型')}
            </button>
          )}
        </div>
      ) : (
        <>
          {/* 搜索 + 快捷操作 */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'nowrap', minWidth: 0, flexShrink: 0 }}>
            <div
              style={{
                flex: '1 1 110px',
                minWidth: 0,
                position: 'relative',
                display: 'flex',
                alignItems: 'center',
              }}
            >
              <Search
                size={13}
                style={{
                  position: 'absolute',
                  left: 10,
                  color: p.textMuted,
                  pointerEvents: 'none',
                }}
              />
              <input
                type="text"
                value={keyword}
                onChange={(e) => setKeyword(e.target.value)}
                placeholder={t('teams.picker_search_placeholder', '搜索模型')}
                style={{
                  width: '100%',
                  height: 30,
                  padding: '0 10px 0 28px',
                  borderRadius: 7,
                  border: `1px solid ${p.inputBorder}`,
                  background: p.inputBg,
                  color: p.textPrimary,
                  fontSize: 12,
                  outline: 'none',
                  minWidth: 0,
                }}
              />
            </div>

            <div
              className="tmp-hide-scroll"
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 5,
                flexWrap: 'nowrap',
                overflowX: 'auto',
                flexShrink: 0,
                maxWidth: '72%',
              }}
            >
              {filteredModels.length > 0 && (
                <button
                  type="button"
                  style={pillBtnStyle(false)}
                  onClick={allFilteredChecked ? clearFiltered : selectFiltered}
                >
                  {allFilteredChecked
                    ? t('teams.picker_uncheck_filtered', '取消当前 ({{count}})', { count: filteredModels.length })
                    : t('teams.picker_check_filtered', '勾选当前 ({{count}})', { count: filteredModels.length })}
                </button>
              )}
              {value.length > 0 && (
                <button
                  type="button"
                  style={pillBtnStyle(false)}
                  onClick={() => onChange([])}
                >
                  {t('teams.picker_clear_all', '清空')}
                </button>
              )}
            </div>
          </div>

          {/* 分类筛选：全量换行平铺展示，确保所有分类均可直接点选 */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              flexWrap: 'wrap',
              gap: 5,
              flexShrink: 0,
              minWidth: 0,
            }}
          >
            <button
              type="button"
              style={pillBtnStyle(activeType === 'all')}
              onClick={() => setActiveType('all')}
            >
              {t('teams.picker_all_count', '全部 ({{count}})', { count: availableModels.length })}
            </button>
            <button
              type="button"
              style={pillBtnStyle(activeType === PLAYGROUND_FILTER_KEY)}
              onClick={() => setActiveType(PLAYGROUND_FILTER_KEY)}
            >
              {t('teams.picker_playground_count', '创作中心 ({{count}})', { count: playgroundCount })}
            </button>
            {typeNames.map((typeName) => (
              <button
                key={typeName}
                type="button"
                style={pillBtnStyle(activeType === typeName)}
                onClick={() => setActiveType(typeName)}
              >
                {typeName}
              </button>
            ))}
          </div>

          {/* 过期/已不可见模型提醒 */}
          {staleIds.length > 0 && (
            <div
              style={{
                padding: '7px 10px',
                borderRadius: 8,
                background: p.cardBg,
                border: `1px solid ${p.cardBorder}`,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 8,
                flexWrap: 'nowrap',
                flexShrink: 0,
                fontSize: 12,
                color: p.textSecondary,
              }}
            >
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', minWidth: 0 }}>
                {t('teams.picker_stale_warning', '{{count}} 个失效模型：{{ids}}', {
                  count: staleIds.length,
                  ids: staleIds.join(', '),
                })}
              </span>
              <button
                type="button"
                onClick={removeStaleIds}
                style={{
                  height: 24,
                  padding: '0 9px',
                  borderRadius: 6,
                  border: `1px solid ${p.outlineBorder}`,
                  background: p.outlineBg,
                  color: p.outlineText,
                  fontSize: 11.5,
                  fontWeight: 500,
                  cursor: 'pointer',
                  flexShrink: 0,
                  whiteSpace: 'nowrap',
                }}
              >
                {t('teams.picker_clean_stale', '清理')}
              </button>
            </div>
          )}

          {/* 模型列表 */}
          <div
            className="tmp-scroll-box"
            style={{
              overflowY: 'auto',
              borderRadius: 6,
              border: `1px solid ${p.cardBorder}`,
              background: p.subtleBg,
              padding: 7,
            }}
          >
            {loading ? (
              <div style={{ height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 12.5, color: p.textSecondary }}>
                {t('teams.picker_loading_models', '加载中...')}
              </div>
            ) : filteredModels.length === 0 ? (
              <div style={{ height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 12.5, color: p.textSecondary }}>
                {availableModels.length === 0
                  ? (emptyText ?? t('teams.picker_empty_owner', '暂无可用模型'))
                  : t('teams.picker_empty_filter', '无匹配模型')}
              </div>
            ) : (
              <div className="tmp-grid">
                {filteredModels.map((m) => {
                  const checked = selectedSet.has(m.model_id);
                  return (
                    <button
                      key={m.model_id}
                      type="button"
                      className="tmp-card"
                      onClick={() => toggleModel(m.model_id)}
                      style={{
                        textAlign: 'left',
                        borderRadius: 6,
                        border: `1px solid ${checked ? p.primaryBg : p.cardBorder}`,
                        background: checked
                          ? (p.isLight ? 'rgba(24, 24, 27, 0.04)' : 'rgba(255, 255, 255, 0.065)')
                          : p.cardBg,
                        cursor: 'pointer',
                        display: 'flex',
                        alignItems: 'center',
                        gap: 8,
                        minWidth: 0,
                        transition: 'border-color 0.15s ease, background 0.15s ease',
                      }}
                    >
                      <span
                        style={{
                          width: 16,
                          height: 16,
                          borderRadius: 4,
                          border: `1px solid ${checked ? p.primaryBg : p.inputBorder}`,
                          background: checked ? p.primaryBg : 'transparent',
                          color: p.primaryText,
                          display: 'inline-flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          flexShrink: 0,
                        }}
                      >
                        {checked && <Check size={11} strokeWidth={2.5} />}
                      </span>
                      <SmartSvgIcon
                        src={resolveTeamModelIconSrc(m)}
                        alt=""
                        style={{
                          width: 20,
                          height: 20,
                          objectFit: 'contain',
                          flexShrink: 0,
                          borderRadius: 4,
                        }}
                        onError={(e) => {
                          const img = e.currentTarget;
                          img.onerror = null;
                          if (!img.src.endsWith(DEFAULT_TEAM_MODEL_ICON)) {
                            img.src = DEFAULT_TEAM_MODEL_ICON;
                          }
                        }}
                      />
                      <div style={{ minWidth: 0, flex: 1 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
                          <span
                            style={{
                              fontSize: 12.5,
                              fontWeight: 600,
                              color: p.textPrimary,
                              overflow: 'hidden',
                              textOverflow: 'ellipsis',
                              whiteSpace: 'nowrap',
                            }}
                          >
                            {m.name || m.model_id}
                          </span>
                          {m.type_name && (
                            <span
                              style={{
                                fontSize: 10,
                                lineHeight: '15px',
                                padding: '0 5px',
                                borderRadius: 4,
                                background: p.badgeBg,
                                border: `1px solid ${p.badgeBorder}`,
                                color: p.badgeText,
                                flexShrink: 0,
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {m.type_name}
                            </span>
                          )}
                          {m.in_playground_2026 && (
                            <span
                              style={{
                                fontSize: 10,
                                lineHeight: '15px',
                                padding: '0 5px',
                                borderRadius: 4,
                                background: p.iconBoxBg,
                                border: `1px solid ${p.iconBoxBorder}`,
                                color: p.textSecondary,
                                flexShrink: 0,
                                whiteSpace: 'nowrap',
                              }}
                            >
                              {t('menu.playground', '创作中心')}
                            </span>
                          )}
                        </div>
                        <div
                          style={{
                            fontSize: 11,
                            color: p.textSecondary,
                            fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace',
                            overflow: 'hidden',
                            textOverflow: 'ellipsis',
                            whiteSpace: 'nowrap',
                            marginTop: 1,
                          }}
                        >
                          {m.model_id}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </>
      )}
      </div>
    </div>
  );
};

export default TeamModelPicker;
