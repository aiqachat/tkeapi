/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState } from 'react';
import { Typography, Button, Tooltip, Grid } from 'antd';
import { SettingOutlined, DownOutlined, UpOutlined, ApiOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { type ClassificationCount } from '../../types';
import { useThemeStore } from '../../store/theme';
import { Image as ImageIcon, Box, Video, AudioLines, MessageSquare, Cuboid, LayoutGrid, ListOrdered, Wrench } from 'lucide-react';
import SmartSvgIcon from '../SmartSvgIcon';

const { Text } = Typography;
const { useBreakpoint } = Grid;

export type ModelSourceFilterValue = 'all' | 'site' | 'tkeapi_model_source';

interface ModelSourceFilterOption {
  value: ModelSourceFilterValue;
  totalCount: number;
  tkeapiCount: number;
  onChange: (value: ModelSourceFilterValue) => void;
}

interface ClassificationFilterProps {
  providers: ClassificationCount[];
  apiProviders?: ClassificationCount[];
  types: ClassificationCount[];
  selectedProvider: number | null;
  selectedApiProvider?: number | null;
  selectedType: number | null;
  onProviderChange: (id: number | null) => void;
  onApiProviderChange?: (id: number | null) => void;
  onTypeChange: (id: number | null) => void;
  onManageProviders?: () => void;
  onManageApiProviders?: () => void;
  onManageTypes?: () => void;
  modelSource?: ModelSourceFilterOption;
  extraBottomRow?: React.ReactNode;
  compact?: boolean;
}

const ClassificationFilter: React.FC<ClassificationFilterProps> = ({
  providers,
  apiProviders,
  types,
  selectedProvider,
  selectedApiProvider,
  selectedType,
  onProviderChange,
  onApiProviderChange,
  onTypeChange,
  onManageProviders,
  onManageApiProviders,
  onManageTypes,
  modelSource,
  extraBottomRow,
  compact = false,
}) => {
  const { t, i18n } = useTranslation();
  const { themeMode } = useThemeStore();
  const screens = useBreakpoint();
  const isMobile = Boolean(screens.xs);
  const [mobileExpanded, setMobileExpanded] = useState(false);
  const isLight = themeMode === 'light';
  const isEn = i18n.language === 'en';
  const iconSize = compact ? 11 : (isMobile ? 13 : 12);
  const iconBoxSize = compact ? 12 : 13;

  const renderSystemIcon = (name: string, isLight: boolean, isSelected: boolean) => {
    const lowerName = name.toLowerCase();
    const style = {
      color: isSelected
        ? (isLight ? '#ffffff' : '#09090b')
        : (isLight ? 'rgba(0,0,0,0.6)' : 'rgba(255,255,255,0.65)'),
    };
    if (lowerName === '3d' || lowerName.includes('3d模型')) return <Box size={iconSize} style={style} />;
    if (lowerName.includes('媒体工具') || lowerName.includes('media tool')) return <Wrench size={iconSize} style={style} />;
    if (lowerName.includes('图片') || lowerName.includes('image')) return <ImageIcon size={iconSize} style={style} />;
    if (lowerName.includes('视频') || lowerName.includes('video')) return <Video size={iconSize} style={style} />;
    if (lowerName.includes('音频') || lowerName.includes('audio')) return <AudioLines size={iconSize} style={style} />;
    if (lowerName.includes('聊天') || lowerName.includes('chat') || lowerName.includes('text')) return <MessageSquare size={iconSize} style={style} />;
    if (lowerName.includes('embedding') || lowerName.includes('向量')) return <Cuboid size={iconSize} style={style} />;
    if (lowerName.includes('rerank') || lowerName.includes('排序')) return <ListOrdered size={iconSize} style={style} />;
    return null;
  };

  const renderManageBtn = (onManage?: () => void) => {
    if (!onManage) return null;
    const btnSize = compact ? 19 : (isMobile ? 26 : 22);
    return (
      <Tooltip title={t('common.manage')}>
        <Button
          type="text"
          size="small"
          icon={<SettingOutlined style={{ color: isLight ? '#71717a' : '#a1a1aa', fontSize: compact ? 11.5 : (isMobile ? 14 : 12.5) }} />}
          onClick={onManage}
          style={{ padding: 0, height: btnSize, width: btnSize, minWidth: btnSize, borderRadius: 8, flexShrink: 0, display: 'inline-flex', alignItems: 'center', justifyContent: 'center' }}
        />
      </Tooltip>
    );
  };

  const renderFilterRow = (
    label: string,
    items: ClassificationCount[],
    selectedValue: number | null,
    onSelect: (id: number | null) => void,
    onManage?: () => void,
    isLast: boolean = false
  ) => {
    const mobileRail = isMobile && !mobileExpanded;
    const pillPad = compact ? '0px 6px' : (isMobile ? '2px 8px' : '1px 7px');
    const pillRadius = 8;
    const pillFontSize = compact ? '11.5px' : (isMobile ? '13px' : '12px');
    const pillLineHeight = compact ? '17px' : '18px';
    const getChipStyle = (selected: boolean): React.CSSProperties => ({
      padding: pillPad,
      borderRadius: pillRadius,
      fontSize: pillFontSize,
      lineHeight: pillLineHeight,
      fontWeight: selected ? 500 : 400,
      backgroundColor: selected ? (isLight ? '#18181b' : '#f4f4f5') : (isLight ? '#ffffff' : '#141414'),
      color: selected ? (isLight ? '#ffffff' : '#09090b') : (isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)'),
      border: selected
        ? (isLight ? '1px solid #18181b' : '1px solid #f4f4f5')
        : (isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)'),
      cursor: 'pointer',
      display: 'inline-flex',
      alignItems: 'center',
      gap: 3,
      flexShrink: 0,
      whiteSpace: 'nowrap',
      transition: 'all 0.15s ease',
      userSelect: 'none',
    });
    // 移动端单行折叠态：已选中项与非零计数项前置，避免被大量 0 计数服务商挤出首屏
    const displayItems = mobileRail
      ? [
          ...items.filter(item => item.id === selectedValue || item.count > 0),
          ...items.filter(item => item.id !== selectedValue && item.count <= 0),
        ]
      : items;

    const pills = (
      <>
        <div
          onClick={() => onSelect(null)}
          style={getChipStyle(selectedValue === null)}
        >
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', width: iconBoxSize, height: iconBoxSize }}>
            <LayoutGrid
              size={iconSize}
              style={{
                color: selectedValue === null
                  ? (isLight ? '#ffffff' : '#09090b')
                  : (isLight ? 'rgba(0,0,0,0.6)' : 'rgba(255,255,255,0.65)'),
              }}
            />
          </div>
          <div style={{ display: 'flex', alignItems: 'center' }}>
            {t('common.all')} <span style={{ opacity: selectedValue === null ? 0.75 : 0.6, marginLeft: 2, fontSize: '11px', fontVariantNumeric: 'tabular-nums' }}>{items.reduce((acc, item) => acc + (item.id != null && item.id < 0 ? 0 : item.count), 0)}</span>
          </div>
        </div>
        {displayItems.map(item => (
          <div
            key={item.id}
            onClick={() => onSelect(item.id)}
            style={getChipStyle(selectedValue === item.id)}
          >
            {(() => {
              const sysIcon = renderSystemIcon(item.name_en || item.name, isLight, selectedValue === item.id);
              if (sysIcon) {
                return <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', width: iconBoxSize, height: iconBoxSize }}>{sysIcon}</div>;
              }
              if (item.logo) {
                return <SmartSvgIcon src={`/assets/icons/lobe/${item.logo}.svg`} alt="" style={{ width: iconBoxSize, height: iconBoxSize, objectFit: 'contain', display: 'block' }} onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }} />;
              }
              return <div style={{ width: iconBoxSize, height: iconBoxSize, borderRadius: 3, background: 'rgba(128,128,128,0.18)', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: (compact || isMobile) ? 8.5 : 9 }}>{(item.name_en || item.name).charAt(0)}</div>;
            })()}
            <div style={{ display: 'flex', alignItems: 'center' }}>
              {(isEn && item.name_en) ? item.name_en : item.name} <span style={{ opacity: selectedValue === item.id ? 0.75 : 0.6, marginLeft: 2, fontSize: '11px', fontVariantNumeric: 'tabular-nums' }}>{item.count}</span>
            </div>
          </div>
        ))}
      </>
    );

    if (mobileRail) {
      return (
        <div style={{ display: 'flex', flexDirection: 'row', alignItems: 'center', gap: 5, marginBottom: isLast ? 0 : (compact ? 3 : 4), padding: 0 }}>
          <Text type="secondary" style={{ width: isEn ? 76 : 64, flexShrink: 0, fontSize: '12px', fontWeight: 500, lineHeight: '20px', whiteSpace: 'nowrap', overflow: 'hidden', textOverflow: 'ellipsis' }}>
            {label}
          </Text>
          <div
            className="cf-mobile-scroll"
            style={{
              display: 'flex',
              flexWrap: 'nowrap',
              gap: compact ? 3 : 4,
              flex: 1,
              minWidth: 0,
              alignItems: 'center',
              overflowX: 'auto',
              WebkitOverflowScrolling: 'touch',
              scrollbarWidth: 'none',
              paddingRight: 4,
            }}
          >
            {pills}
          </div>
          {renderManageBtn(onManage)}
        </div>
      );
    }

    if (isMobile) {
      return (
        <div style={{ display: 'flex', flexDirection: 'column', alignItems: 'flex-start', gap: compact ? 3 : 4, marginBottom: isLast ? 0 : (compact ? 4 : 6), padding: 0 }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', width: '100%' }}>
            <Text type="secondary" style={{ fontSize: '12px', fontWeight: 500, lineHeight: '18px' }}>{label}</Text>
            {renderManageBtn(onManage)}
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: compact ? '3px 3px' : '4px 4px', width: '100%', alignItems: 'center' }}>
            {pills}
          </div>
        </div>
      );
    }

    return (
      <div style={{ display: 'flex', flexDirection: 'row', alignItems: 'flex-start', gap: 0, marginBottom: isLast ? 0 : (compact ? 3 : 4), padding: 0 }}>
        <Text type="secondary" style={{ width: compact ? 60 : 64, flexShrink: 0, fontSize: '12px', fontWeight: 500, lineHeight: compact ? '19px' : '22px', whiteSpace: 'nowrap' }}>{label}</Text>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: compact ? '3px 3px' : '4px 4px', flexGrow: 1, alignItems: 'center' }}>
          {pills}
          {renderManageBtn(onManage)}
        </div>
      </div>
    );
  };

  const hasApiProviders = Boolean(apiProviders && onApiProviderChange);
  const hasOverflowableRow = providers.length > 4 || (hasApiProviders && (apiProviders?.length ?? 0) > 4) || types.length > 4;
  const showModelSourceRow = Boolean(modelSource && modelSource.tkeapiCount > 0);
  const hasBottomRow = Boolean(showModelSourceRow || extraBottomRow);

  const renderModelSourceRow = () => {
    if (!modelSource || modelSource.tkeapiCount <= 0) return null;
    const pillPad = compact ? '0px 6px' : (isMobile ? '2px 8px' : '1px 7px');
    const pillFontSize = compact ? '11.5px' : (isMobile ? '13px' : '12px');
    const pillLineHeight = compact ? '17px' : '18px';
    const items: { key: ModelSourceFilterValue; label: string; count: number; isPlugin?: boolean }[] = [
      { key: 'all', label: t('common.all', '全部'), count: modelSource.totalCount },
      { key: 'site', label: t('models.source_site_self', '站点自建'), count: Math.max(0, modelSource.totalCount - modelSource.tkeapiCount) },
      { key: 'tkeapi_model_source', label: t('models.tkeapi_source_tag', 'TKEAPI模型源'), count: modelSource.tkeapiCount, isPlugin: true },
    ];
    return (
      <div style={{ display: 'flex', flexDirection: 'row', alignItems: isMobile ? 'center' : 'flex-start', gap: isMobile ? 5 : 0, marginBottom: extraBottomRow ? (compact ? 3 : 4) : 0, padding: 0 }}>
        <Text
          type="secondary"
          style={{
            width: isMobile ? (isEn ? 76 : 64) : (compact ? 60 : 64),
            flexShrink: 0,
            fontSize: '12px',
            fontWeight: 500,
            lineHeight: isMobile ? '20px' : (compact ? '19px' : '22px'),
            whiteSpace: 'nowrap',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
          }}
        >
          {t('models.model_source_label', '模型来源')}
        </Text>
        <div
          className={isMobile ? 'cf-mobile-scroll' : undefined}
          style={{
            display: 'flex',
            flexWrap: isMobile ? 'nowrap' : 'wrap',
            gap: compact ? (isMobile ? 3 : '3px 3px') : (isMobile ? 4 : '4px 4px'),
            flex: 1,
            minWidth: 0,
            alignItems: 'center',
            ...(isMobile ? { overflowX: 'auto', WebkitOverflowScrolling: 'touch', scrollbarWidth: 'none', paddingRight: 4 } : {}),
          }}
        >
          {items.map(item => {
            const selected = modelSource.value === item.key;
            const isPluginPill = Boolean(item.isPlugin);
            return (
              <div
                key={item.key}
                onClick={() => modelSource.onChange(item.key)}
                style={{
                  padding: pillPad,
                  borderRadius: 8,
                  fontSize: pillFontSize,
                  lineHeight: pillLineHeight,
                  fontWeight: selected ? 500 : 400,
                  backgroundColor: selected
                    ? (isPluginPill ? '#0891b2' : (isLight ? '#18181b' : '#f4f4f5'))
                    : (isPluginPill ? (isLight ? '#ecfeff' : 'rgba(6, 182, 212, 0.14)') : (isLight ? '#ffffff' : '#141414')),
                  color: selected
                    ? (isPluginPill ? '#ffffff' : (isLight ? '#ffffff' : '#09090b'))
                    : (isPluginPill ? (isLight ? '#0e7490' : '#67e8f9') : (isLight ? '#52525b' : 'rgba(255, 255, 255, 0.72)')),
                  border: selected
                    ? (isPluginPill ? '1px solid #0891b2' : (isLight ? '1px solid #18181b' : '1px solid #f4f4f5'))
                    : (isPluginPill ? (isLight ? '1px solid #a5f3fc' : '1px solid rgba(103, 232, 249, 0.35)') : (isLight ? '1px solid rgba(0, 0, 0, 0.09)' : '1px solid rgba(255, 255, 255, 0.11)')),
                  cursor: 'pointer',
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 3,
                  flexShrink: 0,
                  whiteSpace: 'nowrap',
                  transition: 'all 0.15s ease',
                  userSelect: 'none',
                }}
              >
                {isPluginPill && <ApiOutlined style={{ fontSize: compact ? 10.5 : 11 }} />}
                <span style={{ display: 'inline-flex', alignItems: 'center' }}>
                  {item.label}
                  <span style={{ opacity: selected ? 0.75 : 0.6, marginLeft: 2, fontSize: '11px', fontVariantNumeric: 'tabular-nums' }}>{item.count}</span>
                </span>
              </div>
            );
          })}
        </div>
      </div>
    );
  };

  return (
    <div style={{
      backgroundColor: isLight ? 'rgba(0, 0, 0, 0.025)' : 'rgba(255, 255, 255, 0.03)',
      padding: compact ? (isMobile ? '5px 8px' : '5px 8px') : (isMobile ? '6px 8px' : '6px 10px'),
      borderRadius: 8,
      marginBottom: compact ? 6 : 8,
      border: isLight ? '1px solid rgba(0, 0, 0, 0.07)' : '1px solid rgba(255, 255, 255, 0.08)',
    }}>
      {isMobile && <style>{'.cf-mobile-scroll::-webkit-scrollbar{display:none}'}</style>}
      {renderFilterRow(t('models.provider', '官方服务商'), providers, selectedProvider, onProviderChange, onManageProviders, false)}
      {hasApiProviders && renderFilterRow(t('models.api_provider', 'API服务商'), apiProviders!, selectedApiProvider ?? null, onApiProviderChange!, onManageApiProviders, false)}
      {renderFilterRow(t('models.type', '类型'), types, selectedType, onTypeChange, onManageTypes, !hasBottomRow)}
      {renderModelSourceRow()}
      {extraBottomRow}
      {isMobile && hasOverflowableRow && (
        <div style={{ marginTop: 6, paddingTop: 5, borderTop: isLight ? '1px solid #f0f0f0' : '1px solid #242424', display: 'flex', justifyContent: 'center' }}>
          <button
            type="button"
            onClick={() => setMobileExpanded(prev => !prev)}
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 4,
              border: 'none',
              background: 'transparent',
              padding: '2px 10px',
              fontSize: 13,
              lineHeight: '20px',
              color: isLight ? 'rgba(0,0,0,0.55)' : 'rgba(255,255,255,0.55)',
              cursor: 'pointer',
            }}
          >
            <span>{mobileExpanded ? t('common.collapse', '收起') : t('common.expand_all', '展开全部')}</span>
            {mobileExpanded ? <UpOutlined style={{ fontSize: 11 }} /> : <DownOutlined style={{ fontSize: 11 }} />}
          </button>
        </div>
      )}
    </div>
  );
};

export default ClassificationFilter;
