/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useEffect, useMemo, useRef, useState } from 'react';
import { App, Modal, Select } from 'antd';
import {
  ApiOutlined,
  CheckOutlined,
  CloseOutlined,
  CodeOutlined,
  CopyOutlined,
  LinkOutlined,
  PlusOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import type { ApiToken, TokenMarketingItem } from '../types';
import useSettingsStore from '../store/settings';
import { copyToClipboard } from '../utils/clipboard';
import { withLobeIconVersion } from './SmartSvgIcon';
import { usePlainTokenAction } from './usePlainTokenAction';
import './TokenMarketingGuideModal.css';

type MarketingGuideMode = 'api' | 'mcp';

interface TokenMarketingGuideModalProps {
  open: boolean;
  item: TokenMarketingItem | null;
  mode: MarketingGuideMode;
  onModeChange: (mode: MarketingGuideMode) => void;
  onClose: () => void;
  isLight: boolean;
  isMobile?: boolean;
  siteName?: string;
  baseUrl?: string;
  /** 当前用户已创建的可用常规 API 令牌（仅令牌管理页传入；后台预览不传） */
  usableTokens?: ApiToken[];
  /** 从引导弹窗跳转新建令牌返回后，优先默认选中的新令牌 ID */
  preferredTokenId?: number;
  /** 本次会话刚新建返回的一次性明文映射，供初次直接展示与免二次验证复制 */
  freshPlainKeys?: Record<number, string>;
  /** 是否在后台预览模式（展示示例密钥态，不触发建令牌操作） */
  isPreview?: boolean;
  /** 令牌管理页：点击「立即创建 API 令牌」回调 */
  onCreateToken?: () => void;
}

function resolveLogoUrl(logo?: string): string {
  const raw = (logo || '').trim();
  if (!raw) return '';
  if (
    raw.startsWith('http://') ||
    raw.startsWith('https://') ||
    raw.startsWith('/') ||
    raw.startsWith('data:')
  ) {
    return raw;
  }
  return `/assets/icons/lobe/${raw}.svg`;
}

function resolveBaseUrlVars(raw: string | undefined, baseUrl: string): string {
  if (!raw) return '';
  return raw.replace(/\{\{\s*base_url\s*\}\}/gi, baseUrl);
}

function isEmbedVideoUrl(url: string): boolean {
  const lower = url.toLowerCase();
  return (
    lower.includes('player.bilibili.com') ||
    lower.includes('youtube.com/embed') ||
    lower.includes('youtu.be/') ||
    lower.includes('<iframe')
  );
}

function extractIframeSrc(raw: string): string {
  const trimmed = raw.trim();
  let src = trimmed;
  if (trimmed.toLowerCase().startsWith('<iframe')) {
    const match = trimmed.match(/src=["']([^"']+)["']/i);
    if (match?.[1]) src = match[1];
  }
  if (!src) return src;
  try {
    const url = new URL(src, typeof window !== 'undefined' ? window.location.origin : 'https://localhost');
    if (!url.searchParams.has('autoplay')) {
      url.searchParams.set('autoplay', '1');
    }
    if (url.hostname.includes('youtube') && !url.searchParams.has('mute')) {
      url.searchParams.set('mute', '1');
    }
    return url.toString();
  } catch {
    return src;
  }
}

function isImageMediaUrl(url: string): boolean {
  const raw = url.trim();
  if (!raw) return false;
  if (/^data:image\//i.test(raw)) return true;
  const clean = raw.split(/[?#]/, 1)[0].toLowerCase();
  return /\.(png|jpe?g|gif|webp|avif|svg)$/.test(clean);
}

function hasApiMode(item: TokenMarketingItem): boolean {
  return Boolean(item.call_url?.trim()) || Boolean(item.video_tutorial?.trim());
}

function hasMcpMode(item: TokenMarketingItem): boolean {
  return Boolean(item.mcp_call_url?.trim()) || Boolean(item.mcp_video_tutorial?.trim());
}

function formatTokenOptionLabel(tok: ApiToken): string {
  const kid = tok.kid?.trim();
  const name = tok.name?.trim() || `令牌 #${tok.id}`;
  return kid ? `${kid} · ${name}` : name;
}

function maskKeyDisplay(key: string): string {
  if (!key) return '';
  if (key.length <= 16 && (key.includes('*') || key.includes('•'))) return key;
  if (key.length <= 14) return `${key.slice(0, 5)}••••••`;
  return `${key.slice(0, 8)}••••••••••${key.slice(-4)}`;
}

function sanitizeServerKey(raw: string): string {
  const cleaned = raw
    .trim()
    .replace(/\s+/g, '-')
    .replace(/[^A-Za-z0-9_-]/g, '')
    .replace(/-+/g, '-')
    .replace(/^[-_]+|[-_]+$/g, '')
    .slice(0, 32);
  return cleaned || 'site-mcp';
}

const TokenMarketingGuideModal: React.FC<TokenMarketingGuideModalProps> = ({
  open,
  item: propItem,
  mode,
  onModeChange,
  onClose,
  isLight,
  isMobile = false,
  siteName,
  baseUrl,
  usableTokens = [],
  preferredTokenId,
  freshPlainKeys,
  isPreview = false,
  onCreateToken,
}) => {
  const { t } = useTranslation();
  const { message } = App.useApp();
  const { runWithPlainKey, fetchingPlain, totpModal } = usePlainTokenAction({
    onBeforeNavigateSetup: onClose,
  });

  const resolvedBaseUrl = (baseUrl || (typeof window !== 'undefined' ? window.location.origin : '')).replace(/\/+$/, '');
  const storeSiteLogo = useSettingsStore((s) => s.settings?.site?.logo || s.settings?.site?.favicon);
  const brandName = (siteName || 'TokensByte').trim() || 'TokensByte';
  const brandLogoUrl = resolveLogoUrl(storeSiteLogo);

  // 关闭退场动画期间保留最后一次打开的 item，避免 open=false 同时 item=null 导致弹窗切回默认宽度与非居中态闪跳
  const [cachedItem, setCachedItem] = useState<TokenMarketingItem | null>(propItem);
  const videoElRef = useRef<HTMLVideoElement | null>(null);
  const [selectedTokenId, setSelectedTokenId] = useState<number | undefined>(undefined);
  const [copiedKey, setCopiedKey] = useState<'url' | 'token' | 'snippet' | null>(null);

  useEffect(() => {
    if (propItem) {
      setCachedItem(propItem);
    }
  }, [propItem]);

  useEffect(() => {
    if (!open) {
      setCopiedKey(null);
      videoElRef.current?.pause();
      return;
    }
    if (usableTokens.length > 0) {
      if (preferredTokenId != null && usableTokens.some((tok) => tok.id === preferredTokenId)) {
        setSelectedTokenId(preferredTokenId);
        return;
      }
      setSelectedTokenId((prev) =>
        prev != null && usableTokens.some((tok) => tok.id === prev) ? prev : usableTokens[0].id,
      );
    } else {
      setSelectedTokenId(undefined);
    }
  }, [open, preferredTokenId, usableTokens]);

  const activeToken = useMemo(() => {
    if (usableTokens.length === 0) return null;
    return usableTokens.find((tok) => tok.id === selectedTokenId) || usableTokens[0];
  }, [selectedTokenId, usableTokens]);

  const triggerCopy = async (
    text: string,
    kind: 'url' | 'token' | 'snippet',
    successMsg: string,
  ) => {
    if (!text) return;
    const ok = await copyToClipboard(text);
    if (ok) {
      setCopiedKey(kind);
      message.success(successMsg);
      window.setTimeout(() => {
        setCopiedKey((prev) => (prev === kind ? null : prev));
      }, 1800);
    } else {
      message.error(t('tokens.copy_failed', '复制失败，请手动选择复制'));
    }
  };

  const tokenSelectOptions = useMemo(
    () =>
      usableTokens.map((tok) => ({
        value: tok.id,
        label: formatTokenOptionLabel(tok),
        kid: tok.kid?.trim() || '',
        tokenName: tok.name?.trim() || `令牌 #${tok.id}`,
      })),
    [usableTokens],
  );

  const selectPopupClassName = `tm-guide-select-popup${isLight ? ' is-light' : ''}`;

  const renderTokenOption = (option: {
    data: { value: number; kid?: string; tokenName?: string };
  }) => {
    const isSelected = option.data.value === activeToken?.id;
    return (
      <div className="tm-guide-select-opt">
        <span className="tm-guide-select-opt-main">
          {option.data.kid && (
            <span className="tm-guide-select-opt-kid">{option.data.kid}</span>
          )}
          <span className="tm-guide-select-opt-name">{option.data.tokenName}</span>
        </span>
        <span className={`tm-guide-select-opt-check${isSelected ? ' is-on' : ''}`}>
          {isSelected && <CheckOutlined />}
        </span>
      </div>
    );
  };

  const item = propItem || cachedItem;
  if (!item) {
    return null;
  }

  const itemHasApi = hasApiMode(item);
  const itemHasMcp = hasMcpMode(item);
  const currentMode: MarketingGuideMode =
    itemHasApi && itemHasMcp ? mode : itemHasMcp ? 'mcp' : 'api';

  const rawUrl = currentMode === 'mcp' ? item.mcp_call_url : item.call_url;
  const endpointUrl =
    resolveBaseUrlVars(rawUrl, resolvedBaseUrl).trim() ||
    (currentMode === 'mcp' ? `${resolvedBaseUrl}/mcp` : `${resolvedBaseUrl}/v1`);

  const activeMedia = (
    currentMode === 'mcp' ? item.mcp_video_tutorial : item.video_tutorial
  )?.trim() || '';
  const logoUrl = withLobeIconVersion(resolveLogoUrl(item.logo));

  const serverKey = sanitizeServerKey(brandName);
  const isGrokBuild = item.title.trim().toLowerCase().includes('grok');
  const grokCliAddCmd = `grok mcp add --transport http ${serverKey} ${endpointUrl}`;

  const handleInstallGrokBuild = () => {
    const config = { type: 'http', url: endpointUrl };
    const encoded = btoa(unescape(encodeURIComponent(JSON.stringify(config))));
    const deepLink = `cursor://anysphere.cursor-deeplink/mcp/install?name=${encodeURIComponent(
      serverKey,
    )}&config=${encodeURIComponent(encoded)}`;
    let opened = false;
    const mark = () => {
      opened = true;
    };
    window.addEventListener('blur', mark);
    window.location.href = deepLink;
    window.setTimeout(() => {
      window.removeEventListener('blur', mark);
      if (opened) {
        message.success(
          t(
            'tokens.marketing_grok_build_launched',
            '已唤起 Grok Build，请按提示完成安装',
          ),
        );
      } else {
        message.warning(
          t(
            'tokens.marketing_grok_build_not_found',
            '未检测到本地 Grok Build，请点击「创建MCP配置」手动粘贴',
          ),
        );
      }
    }, 1400);
  };

  const buildMcpSnippet = (tokenValue: string) =>
    JSON.stringify(
      {
        mcpServers: {
          [serverKey]: {
            type: 'http',
            url: endpointUrl,
            headers: {
              Authorization: `Bearer ${tokenValue}`,
            },
          },
        },
      },
      null,
      2,
    );

  // 页面默认展示脱敏串（列表本身零明文）；若为本次初次新建的令牌则直接展示并免二次验证复制，否则走单条取密接口并受安全守卫保护
  const freshPlainKey = !isPreview && activeToken ? freshPlainKeys?.[activeToken.id] : undefined;
  const mcpDisplaySnippet = buildMcpSnippet(
    activeToken ? (freshPlainKey ?? maskKeyDisplay(activeToken.token_key)) : '你的API密钥',
  );

  const handleCopyPlainToken = () => {
    if (!activeToken || isPreview || fetchingPlain) return;
    if (freshPlainKey) {
      void triggerCopy(
        freshPlainKey,
        'token',
        t('tokens.marketing_copied_token', '已复制 API 令牌'),
      );
      return;
    }
    void runWithPlainKey(activeToken.id, async (plainKey) => {
      await triggerCopy(
        plainKey,
        'token',
        t('tokens.marketing_copied_token', '已复制 API 令牌'),
      );
    });
  };

  const handleCopyMcpSnippet = () => {
    if (fetchingPlain) return;
    if (!activeToken || isPreview) {
      void triggerCopy(
        buildMcpSnippet('你的API密钥'),
        'snippet',
        t(
          'tokens.marketing_copied_mcp_json_template',
          '已复制 MCP 配置模板（请替换为你的密钥）',
        ),
      );
      return;
    }
    if (freshPlainKey) {
      void triggerCopy(
        buildMcpSnippet(freshPlainKey),
        'snippet',
        t('tokens.marketing_copied_mcp_json', '已创建并复制含完整密钥的 MCP 配置'),
      );
      return;
    }
    void runWithPlainKey(activeToken.id, async (plainKey) => {
      await triggerCopy(
        buildMcpSnippet(plainKey),
        'snippet',
        t('tokens.marketing_copied_mcp_json', '已创建并复制含完整密钥的 MCP 配置'),
      );
    });
  };

  return (
    <>
    <Modal
      open={open}
      onCancel={onClose}
      afterClose={() => setCachedItem(null)}
      footer={null}
      closable={false}
      focusable={{ trap: false }}
      maskClosable
      centered
      destroyOnHidden
      width={isMobile ? 'min(94vw, 640px)' : 'min(980px, 94vw)'}
      className="custom-premium-announcement-modal tm-guide-glass-modal"
      rootClassName="custom-premium-announcement-modal-root"
      transitionName="announcement-zoom"
      maskTransitionName="announcement-mask-fade"
      mousePosition={null}
      styles={{
        container: {
          padding: 0,
          background: 'transparent',
          boxShadow: 'none',
        },
        body: {
          padding: 0,
          background: 'transparent',
        },
      }}
      modalRender={(node) => (
        <div className="custom-premium-announcement-modal-shell">{node}</div>
      )}
    >
      <div className={`tm-guide-modal${isLight ? ' is-light' : ''}`}>
        {/* 顶栏：API/MCP 切换按钮置于 Logo 左侧 + 软件 Logo 与标题 + 右侧极简关闭按钮 */}
        <header className="tm-guide-header">
          <div className="tm-guide-brand">
            {itemHasApi && itemHasMcp ? (
              <div
                className={`tm-guide-mode-switch${currentMode === 'mcp' ? ' is-mcp' : ''}`}
                role="tablist"
                aria-label="对接模式切换"
              >
                <span className="tm-guide-mode-thumb" aria-hidden="true" />
                <button
                  type="button"
                  role="tab"
                  aria-selected={currentMode === 'api'}
                  className={`tm-guide-mode-btn${currentMode === 'api' ? ' is-active' : ''}`}
                  onClick={() => onModeChange('api')}
                >
                  <LinkOutlined className="tm-guide-mode-icon" />
                  <span>{t('tokens.marketing_mode_api_short', 'API 接口')}</span>
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={currentMode === 'mcp'}
                  className={`tm-guide-mode-btn${currentMode === 'mcp' ? ' is-active' : ''}`}
                  onClick={() => onModeChange('mcp')}
                >
                  <ApiOutlined className="tm-guide-mode-icon" />
                  <span>{t('tokens.marketing_mode_mcp_short', 'MCP 服务')}</span>
                </button>
              </div>
            ) : (
              <span className="tm-guide-mode-single">
                <span className="tm-guide-mode-pill">
                  {currentMode === 'mcp' ? (
                    <ApiOutlined className="tm-guide-mode-icon" />
                  ) : (
                    <LinkOutlined className="tm-guide-mode-icon" />
                  )}
                  <span>
                    {currentMode === 'mcp'
                      ? t('tokens.marketing_mode_mcp_short', 'MCP 服务')
                      : t('tokens.marketing_mode_api_short', 'API 接口')}
                  </span>
                </span>
              </span>
            )}
            <span className="tm-guide-brand-divider" aria-hidden="true" />
            <div className="tm-guide-brand-identity">
              <span className="tm-guide-logo">
                {logoUrl ? (
                  <img src={logoUrl} alt={item.title} />
                ) : currentMode === 'mcp' ? (
                  <ApiOutlined style={{ fontSize: 16 }} />
                ) : (
                  <LinkOutlined style={{ fontSize: 16 }} />
                )}
              </span>
              <h2 className="tm-guide-title">
                {currentMode === 'mcp'
                  ? t('tokens.marketing_title_mcp', '{{title}} 接入MCP服务', { title: item.title })
                  : t('tokens.marketing_title_api', '{{title}} 接入API服务', { title: item.title })}
              </h2>
            </div>
          </div>

          <button
            type="button"
            className="tm-guide-close"
            aria-label={t('common.close', '关闭')}
            onClick={onClose}
          >
            <CloseOutlined />
          </button>
        </header>

        {/* 主体分栏：始终保持固定双栏尺寸，切换 API / MCP 零抖动 */}
        <div className="tm-guide-body">
          <aside className="tm-guide-rail">
            {/* Step 1: 复制对接端点地址（完整显示，无背景边框） */}
            <div className="tm-guide-step">
              <span className="tm-guide-step-num">1</span>
              <div className="tm-guide-step-content">
                <h3 className="tm-guide-step-title">
                  {currentMode === 'mcp'
                    ? t('tokens.marketing_step1_mcp', '复制 MCP 服务地址')
                    : t('tokens.marketing_step1_api', '复制 API 接口地址')}
                </h3>
                <button
                  type="button"
                  className="tm-guide-url-inline"
                  title={endpointUrl}
                  onClick={() =>
                    void triggerCopy(
                      endpointUrl,
                      'url',
                      currentMode === 'mcp'
                        ? t('tokens.marketing_copied_mcp_url', '已复制 MCP 服务地址')
                        : t('tokens.marketing_copied_api_url', '已复制 API 接口地址'),
                    )
                  }
                >
                  <span className="tm-guide-url-full">{endpointUrl}</span>
                  <span className={`tm-guide-copy-icon${copiedKey === 'url' ? ' is-done' : ''}`}>
                    {copiedKey === 'url' ? <CheckOutlined /> : <CopyOutlined />}
                  </span>
                </button>
              </div>
            </div>

            {/* Step 2: 获取并复制本站常规 API 令牌 */}
            <div className="tm-guide-step">
              <span className="tm-guide-step-num">2</span>
              <div className="tm-guide-step-content">
                <h3 className="tm-guide-step-title">
                  {t('tokens.marketing_step2_title', '准备 API 令牌')}
                </h3>
                <p className="tm-guide-step-desc">
                  {currentMode === 'mcp'
                    ? t(
                        'tokens.marketing_step2_mcp_desc',
                        '使用「令牌管理」中创建的密钥即可。',
                      )
                    : t(
                        'tokens.marketing_step2_api_desc',
                        '使用「令牌管理」中创建的密钥填入 {{title}}。',
                        { title: item.title },
                      )}
                </p>

                {currentMode === 'api' ? (
                  isPreview ? (
                    <div className="tm-guide-copy-box is-static">
                      <span className="tm-guide-copy-text">••••••••••••••••••••••••</span>
                      <span className="tm-guide-copy-icon">
                        <CopyOutlined />
                      </span>
                    </div>
                  ) : activeToken ? (
                    <>
                      {usableTokens.length > 1 && (
                        <Select
                          className="tm-guide-select"
                          classNames={{ popup: { root: selectPopupClassName } }}
                          value={activeToken.id}
                          onChange={(val) => setSelectedTokenId(val)}
                          style={{ width: '100%' }}
                          listHeight={240}
                          options={tokenSelectOptions}
                          optionRender={renderTokenOption}
                        />
                      )}
                      <button
                        type="button"
                        className="tm-guide-copy-box"
                        disabled={fetchingPlain}
                        onClick={handleCopyPlainToken}
                      >
                        <span className="tm-guide-copy-text" title={freshPlainKey || undefined}>
                          {freshPlainKey ?? maskKeyDisplay(activeToken.token_key)}
                        </span>
                        <span
                          className={`tm-guide-copy-icon${copiedKey === 'token' ? ' is-done' : ''}`}
                        >
                          {copiedKey === 'token' ? <CheckOutlined /> : <CopyOutlined />}
                        </span>
                      </button>
                      {usableTokens.length === 1 && (
                        <div className="tm-guide-token-meta">
                          <span className="tm-guide-token-badge">
                            {t('tokens.marketing_current_token', '当前令牌：{{name}}', {
                              name: activeToken.name || `#${activeToken.id}`,
                            })}
                          </span>
                        </div>
                      )}
                    </>
                  ) : onCreateToken ? (
                    <button
                      type="button"
                      className="tm-guide-btn-outline"
                      onClick={onCreateToken}
                    >
                      <PlusOutlined />
                      <span>{t('tokens.marketing_create_token_now', '立即创建 API 令牌')}</span>
                    </button>
                  ) : null
                ) : !isPreview && !activeToken && onCreateToken ? (
                  <button
                    type="button"
                    className="tm-guide-btn-outline"
                    onClick={onCreateToken}
                  >
                    <PlusOutlined />
                    <span>{t('tokens.marketing_create_token_now', '立即创建 API 令牌')}</span>
                  </button>
                ) : null}
              </div>
            </div>

            {/* Step 3: 完成客户端配置并开始使用 */}
            <div className="tm-guide-step">
              <span className="tm-guide-step-num">3</span>
              <div className="tm-guide-step-content">
                <h3 className="tm-guide-step-title">
                  {t('tokens.marketing_step3_title', '完成配置并开始使用')}
                </h3>
                <p className="tm-guide-step-desc">
                  {currentMode === 'mcp'
                    ? isGrokBuild
                      ? t(
                          'tokens.marketing_step3_grok_build_mcp_desc',
                          '点下方「一键安装」，或选择密钥点「创建MCP配置」粘贴使用。',
                        )
                      : t(
                          'tokens.marketing_step3_mcp_desc',
                          '按右侧教程填入地址，或选择密钥点「创建MCP配置」粘贴使用。',
                          { title: item.title },
                        )
                    : t(
                        'tokens.marketing_step3_api_desc',
                        '在 {{title}} 中填入地址、密钥和「模型广场」的模型 ID 即可使用。',
                        { title: item.title },
                      )}
                </p>

                {currentMode === 'mcp' && (
                  <div className="tm-guide-actions">
                    {isGrokBuild && (
                      <button
                        type="button"
                        className="tm-guide-btn-outline"
                        style={{ width: '100%' }}
                        onClick={handleInstallGrokBuild}
                      >
                        <ApiOutlined />
                        <span>{t('tokens.marketing_install_grok_build', '一键安装到 Grok Build')}</span>
                      </button>
                    )}
                    <div className="tm-guide-mcp-gen-row">
                      {isPreview ? (
                        <Select
                          className="tm-guide-select tm-guide-mcp-token-select"
                          disabled
                          value="preview"
                          options={[
                            {
                              value: 'preview',
                              label: 'KID-EXAMPLE · 示例令牌',
                            },
                          ]}
                        />
                      ) : activeToken ? (
                        <Select
                          className="tm-guide-select tm-guide-mcp-token-select"
                          classNames={{ popup: { root: selectPopupClassName } }}
                          value={activeToken.id}
                          onChange={(val) => setSelectedTokenId(val)}
                          placeholder={t('tokens.marketing_select_mcp_token', '选择生成 JSON 的密钥')}
                          popupMatchSelectWidth={false}
                          listHeight={240}
                          options={tokenSelectOptions}
                          optionRender={renderTokenOption}
                        />
                      ) : (
                        <Select
                          className="tm-guide-select tm-guide-mcp-token-select"
                          disabled
                          placeholder={t('tokens.marketing_no_mcp_token', '暂无可用密钥')}
                          options={[]}
                        />
                      )}
                      <button
                        type="button"
                        className="tm-guide-btn-primary tm-guide-mcp-gen-btn"
                        disabled={fetchingPlain}
                        onClick={handleCopyMcpSnippet}
                      >
                        {copiedKey === 'snippet' ? <CheckOutlined /> : <CodeOutlined />}
                        <span>
                          {copiedKey === 'snippet'
                            ? t('common.copied', '已复制')
                            : t('tokens.marketing_copy_mcp_json', '创建MCP配置')}
                        </span>
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </div>

            <div className="tm-guide-rail-foot">
              {currentMode === 'mcp'
                ? t(
                    'tokens.marketing_foot_mcp',
                    '提示：在「令牌管理」停用或删除密钥后，已配置的连接会同步失效。',
                  )
                : t(
                    'tokens.marketing_foot_api',
                    '提示：若报 404，请对照右侧教程检查地址是否需要 /v1 后缀。',
                  )}
            </div>
          </aside>

          {/* 右侧：视频或图片演示框架（未上传时：MCP 展示标准 JSON 配置，API 展示默认视觉连接卡片以保持弹窗尺寸一致） */}
          <section className="tm-guide-stage">
            {activeMedia ? (
              isImageMediaUrl(activeMedia) ? (
                <div className="tm-guide-image-frame">
                  <a
                    href={activeMedia}
                    target="_blank"
                    rel="noreferrer"
                    title={t('common.preview', '查看大图')}
                  >
                    <img
                      src={activeMedia}
                      alt={item.title}
                      className="tm-guide-image-native"
                    />
                  </a>
                </div>
              ) : (
                <div className="tm-guide-video-frame">
                  {isEmbedVideoUrl(activeMedia) ? (
                    <div className="tm-guide-video-embed">
                      <iframe
                        key={activeMedia}
                        src={extractIframeSrc(activeMedia)}
                        title={item.title}
                        allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope"
                        allowFullScreen
                      />
                    </div>
                  ) : (
                    <video
                      key={activeMedia}
                      ref={(el) => {
                        videoElRef.current = el;
                        if (!el) return;
                        el.disablePictureInPicture = true;
                        if (open) {
                          void el.play().catch(() => {});
                        }
                      }}
                      src={activeMedia}
                      controls
                      autoPlay
                      muted
                      loop
                      playsInline
                      disablePictureInPicture
                      disableRemotePlayback
                      preload="auto"
                      className="tm-guide-video-native"
                    />
                  )}
                </div>
              )
            ) : currentMode === 'mcp' ? (
              <div className="tm-guide-fallback-stage">
                <div className="tm-guide-fallback-head">
                  <span className="tm-guide-section-label">
                    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                      <CodeOutlined />
                      <span>
                        {isGrokBuild
                          ? t('tokens.marketing_fallback_grok_build_mcp_title', 'Grok Build MCP 配置')
                          : t('tokens.marketing_fallback_mcp_title', '标准 MCP 配置片段')}
                      </span>
                    </span>
                  </span>
                  <button
                    type="button"
                    className="tm-guide-btn-outline"
                    style={{ height: 30, padding: '0 10px', fontSize: 12 }}
                    disabled={fetchingPlain}
                    onClick={handleCopyMcpSnippet}
                  >
                    {copiedKey === 'snippet' ? <CheckOutlined /> : <CopyOutlined />}
                    <span>{copiedKey === 'snippet' ? t('common.copied', '已复制') : t('common.copy', '复制')}</span>
                  </button>
                </div>
                <pre className="tm-guide-fallback-pre">{mcpDisplaySnippet}</pre>
                {isGrokBuild && (
                  <>
                    <div className="tm-guide-fallback-head" style={{ marginTop: 4 }}>
                      <span className="tm-guide-section-label">
                        <span>{t('tokens.marketing_grok_cli_title', '终端命令接入')}</span>
                      </span>
                      <button
                        type="button"
                        className="tm-guide-btn-outline"
                        style={{ height: 28, padding: '0 10px', fontSize: 12 }}
                        onClick={() =>
                          void triggerCopy(
                            grokCliAddCmd,
                            'url',
                            t('tokens.marketing_copied_grok_cli', '已复制 Grok CLI 命令'),
                          )
                        }
                      >
                        <CopyOutlined />
                        <span>{t('common.copy', '复制')}</span>
                      </button>
                    </div>
                    <pre className="tm-guide-fallback-pre">{grokCliAddCmd}</pre>
                  </>
                )}
                {activeToken && !freshPlainKey && (
                  <p className="tm-guide-fallback-security-note">
                    {t(
                      'tokens.marketing_masked_copy_hint',
                      '预览已隐藏完整密钥，点击复制后自动填入真实密钥。',
                    )}
                  </p>
                )}
              </div>
            ) : (
              <div className="tm-guide-empty-showcase">
                <div className="tm-guide-showcase-bridge">
                  <div className="tm-guide-showcase-node">
                    <span className="tm-guide-showcase-tile">
                      {logoUrl ? (
                        <img src={logoUrl} alt={item.title} />
                      ) : (
                        <LinkOutlined style={{ fontSize: 22 }} />
                      )}
                    </span>
                    <span className="tm-guide-showcase-node-label">{item.title}</span>
                  </div>

                  <div className="tm-guide-showcase-connector" aria-hidden="true">
                    <span className="tm-guide-showcase-line" />
                    <span className="tm-guide-showcase-badge">
                      <span className="tm-guide-showcase-dot" />
                      <span>API</span>
                    </span>
                    <span className="tm-guide-showcase-line" />
                  </div>

                  <div className="tm-guide-showcase-node">
                    <span className="tm-guide-showcase-tile">
                      {brandLogoUrl ? (
                        <img src={brandLogoUrl} alt={brandName} />
                      ) : (
                        <ApiOutlined style={{ fontSize: 22 }} />
                      )}
                    </span>
                    <span className="tm-guide-showcase-node-label">{brandName}</span>
                  </div>
                </div>

                <div className="tm-guide-showcase-copy">
                  <h4 className="tm-guide-showcase-heading">
                    {t('tokens.marketing_empty_api_heading', '{{title}} 直连 {{site}} 统一网关', {
                      title: item.title,
                      site: brandName,
                    })}
                  </h4>
                  <p className="tm-guide-showcase-sub">
                    {t(
                      'tokens.marketing_empty_api_desc',
                      '复制左侧接口地址和密钥，填入客户端即可使用。',
                    )}
                  </p>
                </div>

                <div className="tm-guide-showcase-chips">
                  <div className="tm-guide-showcase-chip">
                    <strong>{t('tokens.marketing_chip_protocol_title', '标准协议兼容')}</strong>
                    <span>{t('tokens.marketing_chip_protocol_desc', 'OpenAI / Anthropic 格式')}</span>
                  </div>
                  <div className="tm-guide-showcase-chip">
                    <strong>{t('tokens.marketing_chip_token_title', '灵活令牌管控')}</strong>
                    <span>{t('tokens.marketing_chip_token_desc', '支持额度与模型白名单')}</span>
                  </div>
                  <div className="tm-guide-showcase-chip">
                    <strong>{t('tokens.marketing_chip_billing_title', '透明精准计费')}</strong>
                    <span>{t('tokens.marketing_chip_billing_desc', '异常调用自动全额退费')}</span>
                  </div>
                </div>
              </div>
            )}
          </section>
        </div>
      </div>
    </Modal>
    {totpModal}
    </>
  );
};

export default TokenMarketingGuideModal;
