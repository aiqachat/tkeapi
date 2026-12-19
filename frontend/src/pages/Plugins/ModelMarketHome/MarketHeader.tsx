import { useState } from 'react';
import { Avatar, Button, Drawer, Dropdown, Grid, Input } from 'antd';
import { GlobalOutlined, MenuOutlined, MoonOutlined, SearchOutlined, SunOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import useAuthStore from '../../../store/auth';
import { useThemeStore } from '../../../store/theme';
import type { AllSettings, User } from '../../../types';
import { buildRegisterPath } from '../../../utils/inviteTracking';
import { LANG_NAME_MAP, persistUserLanguagePreference, resolveContentLang } from '../../../utils/language';
import request from '../../../utils/request';
import { portalText, type PortalConfig } from './portalConfig';

interface Props {
  navigation: PortalConfig['navigation'];
  palette: PortalConfig['appearance']['palette'];
  brand: string;
  logo?: string;
  consoleHref: string;
  user: User | null;
  site: AllSettings['site'];
  showMarketplace: boolean;
  showContacts: boolean;
}

export default function MarketHeader({ brand, logo, navigation, palette, consoleHref, user, site, showMarketplace, showContacts }: Props) {
  const { md: desktop } = Grid.useBreakpoint();
  const [menuOpen, setMenuOpen] = useState(false);
  const [switching, setSwitching] = useState(false);
  const { themeMode, toggleTheme } = useThemeStore();
  const { t, i18n } = useTranslation('model_market_home');
  const language = resolveContentLang(i18n.language);
  const portalLanguage = language.startsWith('zh') ? 'zh' : 'en';
  const languages = ['zh', 'en'].filter(lang => !site.supported_languages?.length || site.supported_languages.includes(lang));
  const displayName = user?.nickname || user?.username || '?';
  const contactLink = <a className="mh-contact-link" href="#market-contact">{t('contact.nav')}</a>;

  async function changeLanguage(next: string) {
    if (switching || next === language) return;
    setSwitching(true);
    try {
      const session = !!sessionStorage.getItem('token');
      if (user && next !== user.language) {
        await request.put('/user/profile', { language: next });
        const auth = useAuthStore.getState();
        if (auth.user?.id !== user.id) return;
        auth.setUser({ ...auth.user, language: next }, session);
      }
      if (!session) persistUserLanguagePreference(next);
      await i18n.changeLanguage(next);
    } catch { /* 资料保存失败时由请求拦截器提示，保留当前语言。 */ }
    finally { setSwitching(false); }
  }

  const languagePicker = site.enable_multilingual !== false && languages.length > 0 && <Dropdown
    trigger={['click']} disabled={switching} placement="bottomRight"
    menu={{ selectable: true, selectedKeys: [portalLanguage], items: languages.map(key => ({ key, label: LANG_NAME_MAP[key] })),
      onClick: ({ key }) => void changeLanguage(key) }}>
    <Button type="text" icon={<GlobalOutlined />} aria-label={t('header.language')} title={t('header.language')} />
  </Dropdown>;
  const avatar = user && <a className="mh-avatar" href={consoleHref} aria-label={t('header.account', { name: displayName })} title={displayName}>
    <Avatar size={34} src={user.avatar || undefined}>{Array.from(displayName)[0].toUpperCase()}</Avatar>
  </a>;
  const brandLink = <a className="mh-brand" href="#market-top">{logo && <img src={logo} alt="" />}<span>{brand}</span></a>;
  const search = showMarketplace && navigation.search && <form className="mh-header-search" role="search" action="/models">
    <Input name="q" aria-label={t('header.search')} placeholder={t('header.placeholder')} prefix={<SearchOutlined />} />
  </form>;
  const centered = desktop && navigation.links_align === 'center';
  const menu = <div className="mh-header-content">
    {!centered && search}
    <nav className="mh-header-nav" aria-label={t('header.navigation')} onClick={() => setMenuOpen(false)}>
      {navigation.links.filter(link => (showMarketplace || link.href !== '/models') && (link.href !== '#market-contact' || showContacts)).map(({ label, href }, index) =>
        <a key={index} href={href} aria-current={href === '#market-top' ? 'page' : undefined}>{portalText(label, language)}</a>)}
      {desktop && showContacts && !navigation.links.some(link => link.href === '#market-contact') && contactLink}
    </nav>
    <div className="mh-header-actions">
      {desktop && languagePicker}
      {site.enable_theme_toggle !== false && <Button type="text" aria-label={t('header.theme')} title={t('header.theme')} onClick={toggleTheme}
        icon={themeMode === 'dark' ? <SunOutlined /> : <MoonOutlined />} />}
      {user ? desktop && avatar : <>
        <a href={consoleHref}>{t('header.login')}</a>
        <a className="mh-header-cta" href={buildRegisterPath()}>{t('header.register')}</a>
      </>}
    </div>
  </div>;

  return <header className="mh-mast"><div className="mh-wrap" data-align={desktop ? navigation.links_align : undefined}>
    {centered ? <div className="mh-header-start">{brandLink}{search}</div> : brandLink}
    {desktop ? menu : <>
      <div className="mh-mobile-actions">{showContacts && contactLink}{languagePicker}{avatar}
        <Button type="text" icon={<MenuOutlined />} aria-label={t('header.openMenu')} aria-expanded={menuOpen} onClick={() => setMenuOpen(true)} />
      </div>
      <Drawer title={t('header.menu')} rootClassName={palette === 'forest' ? 'mh-forest-menu' : undefined} size="min(320px, 100vw)" open={menuOpen} onClose={() => setMenuOpen(false)}>
        {menu}
      </Drawer>
    </>}
  </div></header>;
}
