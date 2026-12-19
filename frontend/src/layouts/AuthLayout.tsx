/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia 
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

import React, { useState, useEffect } from 'react';
import { Tooltip, Dropdown } from 'antd';
import { GlobalOutlined, SunOutlined, MoonOutlined } from '@ant-design/icons';
import { Terminal } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { useThemeStore } from '../store/theme';
import useSettingsStore from '../store/settings';
import { persistUserLanguagePreference, LANG_NAME_MAP } from '../utils/language';
import { implementedLanguages } from '../i18n';
import { GridStarsEffect } from '../components/GridStarsEffect';

export interface AuthMethodOption {
  key: string;
  label: string;
  icon: React.ReactNode;
  brandColor?: string;
  onClick?: () => void;
}

interface AuthLayoutProps {
  title: string;
  subtitle?: string;
  /** 标题点击跳转地址；留空则标题不可点击 */
  titleHref?: string | null;
  logo?: string | null;
  loading?: boolean;
  children: React.ReactNode;
  bottomLinks?: React.ReactNode;
  
  methodsLabel?: string;
  methods?: AuthMethodOption[];
  activeMethod?: string;
  onMethodChange?: (key: string) => void;
}

/** 规范化标题链接：仅放行站内相对路径与 http/https 外链，严禁 javascript:/data: 等危险协议 */
export const normalizeTitleHref = (raw?: string | null): string | null => {
  const href = (raw || '').trim();
  if (!href || /[\u0000-\u001f\\]/.test(href)) return null;
  if (href.startsWith('//')) return null;
  if (href.startsWith('/') || href.startsWith('#') || href.startsWith('?')) return href;
  if (/^https?:\/\//i.test(href)) return href;
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(href)) return null;
  return `https://${href}`;
};

/** 登录页标题链接：优先 login_title_url，留空则回退 logo_title_url */
const resolveLoginTitleHref = (site?: {
  login_title_url?: string | null;
  logo_title_url?: string | null;
} | null): string | null => {
  return normalizeTitleHref(site?.login_title_url) || normalizeTitleHref(site?.logo_title_url);
};

const AuthLayout: React.FC<AuthLayoutProps> = ({
  title,
  subtitle,
  titleHref,
  logo,
  loading,
  children,
  bottomLinks,
  methodsLabel,
  methods,
  activeMethod,
  onMethodChange,
}) => {
  const { i18n, t } = useTranslation();
  const { themeMode, toggleTheme } = useThemeStore();
  const { settings } = useSettingsStore();

  // 乐观使用本地缓存的登录风格，彻底消除刷新时从默认 split 闪现到 classic 的突兀感
  const [loginStyle, setLoginStyle] = useState<'split' | 'classic'>(() => {
    return (localStorage.getItem('tokensbyte_login_style') as 'split' | 'classic') || 'split';
  });

  // 记录配置数据是否已完全就绪 (如果 settings 已经在内存里就绪则直接为 true 以防路由热跳转时发生多余的淡入延迟)
  const [isReady, setIsReady] = useState(() => !!settings);

  useEffect(() => {
    // 如果 settings 已成功加载，或者外部的 loading 状态已经结束 (不论网络请求成败)
    if (settings || loading === false) {
      setIsReady(true);
      if (settings?.site?.login_style) {
        setLoginStyle(settings.site.login_style as 'split' | 'classic');
        localStorage.setItem('tokensbyte_login_style', settings.site.login_style);
      }
    }
  }, [settings, loading]);
  
  const enableThemeToggle = settings?.site?.enable_theme_toggle !== false;
  const enableMultilingual = settings?.site?.enable_multilingual !== false;

  const supportedLanguages = settings?.site?.supported_languages?.length ? settings.site.supported_languages : ['zh', 'en'];
  const implementedLangs = implementedLanguages;

  const langItems = supportedLanguages
    .filter(lng => implementedLangs.includes(lng))
    .map(lng => ({
      key: lng,
      label: LANG_NAME_MAP[lng] || lng,
      onClick: () => {
        i18n.changeLanguage(lng);
        persistUserLanguagePreference(lng);
      },
    }));

  const getLanguageLabel = () => {
    return LANG_NAME_MAP[i18n.language] || i18n.language.toUpperCase();
  };

  const renderIconBtn = (method: AuthMethodOption) => {
    const isActive = activeMethod === method.key;
    return (
      <Tooltip key={method.key} title={method.label}>
        <button
          type="button"
          onClick={method.onClick ? method.onClick : () => onMethodChange?.(method.key)}
          className={`flex items-center justify-center w-10 h-10 rounded-md border text-sm transition-all duration-200 hover:-translate-y-0.5 active:scale-95 cursor-pointer
            ${isActive 
              ? 'bg-zinc-100 dark:bg-zinc-800 border-zinc-300 dark:border-zinc-700 text-zinc-900 dark:text-zinc-50 shadow-inner scale-[1.03]' 
              : 'bg-background border-zinc-200 dark:border-zinc-800 hover:bg-zinc-50 dark:hover:bg-zinc-900 hover:border-zinc-300 dark:hover:border-zinc-700 text-zinc-500 dark:text-zinc-400'
            }`}
        >
          <span className={`text-base flex items-center justify-center transition-transform duration-200 ${isActive ? 'scale-105' : ''}`}>{method.icon}</span>
        </button>
      </Tooltip>
    );
  };

  // 根据语言选择左侧 Quote 名言 (优先从 settings 里拉取用户自定义的广告语)
  const getQuote = () => {
    if (settings?.site?.login_quote && settings.site.login_quote.trim() !== '') {
      return settings.site.login_quote;
    }
    return t(
      'auth.default_quote',
      '“下一代大语言模型 API 统一网关，帮助团队实现大模型调用的敏捷控制与精细化管理。”',
    );
  };

  const rawHref = titleHref !== undefined && titleHref !== null && String(titleHref).trim() !== ''
    ? titleHref
    : resolveLoginTitleHref(settings?.site);
  const href = normalizeTitleHref(rawHref);

  return (
    <div className={`min-h-screen bg-background text-foreground relative overflow-hidden font-sans transition-opacity duration-300 ${
      isReady ? 'opacity-100' : 'opacity-0'
    } ${
      loginStyle === 'split' ? 'grid lg:grid-cols-2' : 'flex items-center justify-center'
    }`}>
      {/* 未就绪时的极致高雅骨架屏加载遮罩，遮挡加载过程中的一切突变 */}
      {!isReady && (
        <div className="absolute inset-0 flex flex-col items-center justify-center bg-background z-50 transition-all duration-300">
          <div className="w-6 h-6 border-2 border-primary border-t-transparent rounded-full animate-spin" />
        </div>
      )}
      {/* 1. 左侧装饰栏（大屏显示） */}
      {loginStyle === 'split' && (
        <div className="relative hidden lg:flex flex-col justify-between p-10 text-white border-r border-zinc-800/60 shadcn-auth-grid select-none z-10">
          {/* 星星闪烁与流星轨迹背景效果 */}
          <GridStarsEffect />

          {/* 顶部 Logo 与系统名称 */}
          {href ? (
            <a
              href={href}
              className="relative z-20 flex items-center gap-2.5 text-lg font-semibold tracking-tight text-white hover:opacity-80 transition-opacity cursor-pointer no-underline"
            >
              {logo ? (
                <img src={logo} alt="logo" className="w-7 h-7 object-contain rounded" />
              ) : (
                <div className="flex items-center justify-center w-7 h-7 rounded bg-primary text-primary-foreground shadow-sm shadow-primary/30">
                  <Terminal className="w-4 h-4" />
                </div>
              )}
              <span className="font-semibold tracking-tight">{settings?.site?.name || 'Tkeapi'}</span>
            </a>
          ) : (
            <div className="relative z-20 flex items-center gap-2.5 text-lg font-semibold tracking-tight">
              {logo ? (
                <img src={logo} alt="logo" className="w-7 h-7 object-contain rounded" />
              ) : (
                <div className="flex items-center justify-center w-7 h-7 rounded bg-primary text-primary-foreground shadow-sm shadow-primary/30">
                  <Terminal className="w-4 h-4" />
                </div>
              )}
              <span className="font-semibold tracking-tight">{settings?.site?.name || 'Tkeapi'}</span>
            </div>
          )}

          {/* 底部名言引用 */}
          <div className="relative z-20 mt-auto max-w-lg">
            <div className="p-5 rounded-2xl bg-zinc-950/40 backdrop-blur-md border border-white/10 shadow-2xl shadow-black/40">
              <blockquote className="space-y-2.5">
                <p className="text-base font-normal leading-relaxed text-zinc-100">
                  {getQuote()}
                </p>
                <footer className="text-xs text-zinc-400 flex items-center gap-2 pt-1">
                  <span className="h-px w-4 bg-zinc-600 inline-block" />
                  <span className="text-zinc-300 font-medium">{settings?.site?.name || 'Tkeapi'} Team</span>
                </footer>
              </blockquote>
            </div>
          </div>
        </div>
      )}

      {/* 2. 右侧表单栏 */}
      <div className="flex flex-col justify-center items-center p-6 md:p-10 min-h-screen relative z-10 w-full">
        
        {/* 右上角漂浮控制浮窗 */}
        <div className="absolute right-3 top-3 md:right-4 md:top-4 flex items-center gap-2 z-50">
          {enableThemeToggle && (
            <Tooltip title={themeMode === 'light' ? t('header.switch_dark_mode', '切换暗色模式') : t('header.switch_light_mode', '切换亮色模式')} placement="bottom">
              <button 
                onClick={toggleTheme}
                className="w-9 h-9 rounded-md border border-zinc-200 dark:border-zinc-800 bg-background flex items-center justify-center text-muted-foreground hover:bg-zinc-100 dark:hover:bg-zinc-900 hover:text-zinc-900 dark:hover:text-zinc-50 transition-colors cursor-pointer"
              >
                {themeMode === 'light' ? (
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                    <path d="M21 12.79A9 9 0 1111.21 3 7 7 0 0021 12.79Z" fill="currentColor" />
                  </svg>
                ) : (
                  <svg width="18" height="18" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                    <circle cx="12" cy="12" r="6" fill="currentColor" />
                    <path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
                  </svg>
                )}
              </button>
            </Tooltip>
          )}
          {enableMultilingual && (
            <Dropdown menu={{ items: langItems, style: { maxHeight: 176, overflowY: 'auto' } }} placement="bottomRight">
              <button className="h-9 px-3 rounded-md border border-zinc-200 dark:border-zinc-800 bg-background flex items-center gap-2 text-sm text-muted-foreground hover:bg-zinc-100 dark:hover:bg-zinc-900 hover:text-zinc-900 dark:hover:text-zinc-50 transition-colors cursor-pointer">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
                  <circle cx="12" cy="12" r="8.5" stroke="currentColor" strokeWidth="2" />
                  <path d="M3.5 12h17" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
                  <ellipse cx="12" cy="12" rx="3.5" ry="8.5" stroke="currentColor" strokeWidth="2" />
                </svg>
                <span>{getLanguageLabel()}</span>
              </button>
            </Dropdown>
          )}
        </div>

        {/* 移动端/小屏幕下的 Logo & 标题在一行展示 (位于卡片外部上方) */}
        {href ? (
          <a
            href={href}
            className={`flex ${loginStyle === 'split' ? 'lg:hidden' : ''} items-center justify-center gap-2 mb-4 select-none text-foreground hover:opacity-80 transition-opacity cursor-pointer no-underline`}
          >
            {logo ? (
              <img src={logo} alt="logo" className="w-8 h-8 object-contain rounded-lg shadow-xs" />
            ) : (
              <div className="flex items-center justify-center w-8 h-8 rounded-lg bg-primary text-primary-foreground">
                <Terminal className="w-4 h-4" />
              </div>
            )}
            <span className="font-semibold tracking-tight text-base text-foreground">{settings?.site?.name || 'Tkeapi'}</span>
          </a>
        ) : (
          <div className={`flex ${loginStyle === 'split' ? 'lg:hidden' : ''} items-center justify-center gap-2 mb-4 select-none`}>
            {logo ? (
              <img src={logo} alt="logo" className="w-8 h-8 object-contain rounded-lg shadow-xs" />
            ) : (
              <div className="flex items-center justify-center w-8 h-8 rounded-lg bg-primary text-primary-foreground">
                <Terminal className="w-4 h-4" />
              </div>
            )}
            <span className="font-semibold tracking-tight text-base text-foreground">{settings?.site?.name || 'Tkeapi'}</span>
          </div>
        )}

        {/* 表单容器卡片 */}
        <div className="w-full max-w-[400px] rounded-xl overflow-hidden bg-zinc-50/30 dark:bg-zinc-900/35 shadow-md flex flex-col">
          
          {/* 上部主表单及第三方登录区 */}
          <div className="pt-6 pb-6 px-5 md:px-7 space-y-4">

            {/* 标题 & 副标题 */}
            <div className="flex flex-col items-center text-center select-none space-y-1.5">
              {href ? (
                <h1 className="!m-0 !text-xl md:!text-[22px] font-semibold tracking-tight text-foreground leading-snug break-words">
                  <a
                    href={href}
                    className="text-inherit no-underline hover:opacity-80 transition-opacity cursor-pointer"
                  >
                    {title}
                  </a>
                </h1>
              ) : (
                <h1 className="!m-0 !text-xl md:!text-[22px] font-semibold tracking-tight text-foreground leading-snug break-words">{title}</h1>
              )}
              {subtitle && (
                <p className="!m-0 text-xs text-muted-foreground leading-relaxed max-w-full break-words">
                  {subtitle}
                </p>
              )}
            </div>

            {/* 表单核心区域 */}
            {loading ? (
              <div className="flex flex-col items-center justify-center py-10 space-y-3">
                <div className="w-6 h-6 border-2 border-primary border-t-transparent rounded-full animate-spin" />
                <p className="text-sm text-muted-foreground">{t('common.loading')}</p>
              </div>
            ) : (
              <div className="space-y-4">
                
                {/* 表单主体 */}
                <div className="space-y-4">
                  {children}
                </div>

                {/* 第三方登录渠道 */}
                {methods && methods.length > 0 && (
                  <div className="space-y-3.5 pt-1">
                    <div className="flex items-center gap-3 select-none">
                      <span className="h-px flex-1 bg-border" />
                      <span className="text-[11px] uppercase tracking-wider text-muted-foreground font-semibold whitespace-nowrap">
                        {methodsLabel || t('auth.switch_method')}
                      </span>
                      <span className="h-px flex-1 bg-border" />
                    </div>
                    <div className="flex items-center justify-center gap-3">
                      {methods.map(renderIconBtn)}
                    </div>
                  </div>
                )}

              </div>
            )}
          </div>

          {/* 下部页脚/跳转链接区分割区 */}
          {bottomLinks && (
            <div className="px-6 py-4 bg-zinc-50 dark:bg-zinc-900 flex items-center justify-center text-xs select-none">
              {bottomLinks}
            </div>
          )}

        </div>

        {/* 页脚版权声明 (位于卡片外部下方) */}
        {(settings?.site?.copyright || settings?.merchant?.contact) && (
          <div className="text-center text-[11px] text-muted-foreground/50 select-none mt-4">
            {settings?.merchant?.contact && <div>{t('menu.merchant_contact', '客服联系方式')}：{settings.merchant.contact}</div>}
            {settings?.site?.copyright}
          </div>
        )}
      </div>
    </div>
  );
};

export default AuthLayout;
