import type { AllSettings } from '../../../types';
import type { PortalFooterSettings } from '../shared/PortalFooterFields';

export interface PortalLink { label: string; href: string }
export interface PortalContact { label: string; channel: string; value: string }

export interface PortalConfig {
  home: { title: string; subtitle: string; cover: string };
  navigation: { brand: string; logo: string; search: boolean; links_align: 'left' | 'center' | 'right'; links: PortalLink[] };
  footer: PortalFooterSettings;
  contacts: { items: PortalContact[] };
  appearance: { page_title: string; palette: 'indigo' | 'forest' };
}

const defaults: PortalConfig = {
  home: { title: 'AI 模型行情|AI Model Prices', subtitle: '', cover: '' },
  navigation: { brand: '', logo: '', search: true, links_align: 'right', links: [
    { label: '首页|Home', href: '#market-top' }, { label: '行情榜单|Market rankings', href: '#market-boards' }, { label: '模型广场|Model marketplace', href: '/models' },
  ] },
  footer: {
    brand_name: '', description: '单价按各模型的计费单位展示。24 小时涨跌与 调价走势均按模型公开折扣计算。|Unit prices use each model’s billing unit. The 24-hour change and price change trend reflect public model discounts.',
    links_title: '产品与服务|Products & Services',
    links: [{ label: '站点首页|Home', href: '#market-top' }, { label: '行情榜单|Market rankings', href: '#market-boards' }],
    news_title: '开发者资讯|Developer News', news_description: '在行情榜单查看模型折扣、价格走势和最近调价。|Explore model discounts, price trends and recent changes in the market rankings.',
    company_name: '', company_address: '', copyright: '', icp_number: '',
    terms_enabled: false, terms_text: '服务条款|Terms of Service', terms_link: '/legal/terms',
    privacy_enabled: false, privacy_text: '隐私政策|Privacy Policy', privacy_link: '/legal/privacy',
  },
  contacts: { items: [] },
  appearance: { page_title: '', palette: 'indigo' },
};

// 已保存的旧默认值仅含中文，按同一份内置文案补足英文。
const defaultEnglish = new Map([
  defaults.home.title, ...defaults.navigation.links.map(link => link.label),
  defaults.footer.description, defaults.footer.news_description,
].map(value => {
  const [zh, en] = value.split('|');
  return [zh, en] as const;
}));

export function portalText(value: string, language: string) {
  const [zh, en] = value.split('|').map(part => part.trim());
  if (language.startsWith('zh')) return zh || en || '';
  return en || defaultEnglish.get(zh) || zh;
}

export type SavedPortalConfig = Omit<Partial<PortalConfig>, 'footer' | 'navigation'> & {
  footer?: Partial<PortalFooterSettings>;
  navigation?: Partial<PortalConfig['navigation']>;
};

export function portalConfig(saved?: SavedPortalConfig, settings?: AllSettings | null): PortalConfig {
  const brand = saved?.navigation?.brand || settings?.site.name || 'TokensByte';
  const copyright = settings?.site.copyright || brand.split('|').map(name => `© ${new Date().getFullYear()} ${name.trim()}`).join('|');
  const footer = saved?.footer;
  return {
    home: { ...defaults.home, ...saved?.home },
    navigation: { ...defaults.navigation, ...saved?.navigation },
    contacts: saved?.contacts ?? defaults.contacts,
    footer: {
      ...defaults.footer, brand_name: brand, company_name: settings?.site.company_name ?? '',
      icp_number: settings?.site.icp_number ?? '', terms_enabled: !!settings?.agreement?.tos_enabled,
      privacy_enabled: !!settings?.agreement?.privacy_enabled, ...footer,
      // 旧版内置说明随走势图更新，保留管理员自行填写的页脚文案。
      description: footer?.description === '单价按各模型的计费单位展示。24 小时涨跌与 7 日走势均按模型公开折扣计算。|Unit prices use each model’s billing unit. The 24-hour change and 7-day trend reflect public model discounts.' ||
        footer?.description === '单价按各模型的计费单位展示。24 小时涨跌与 7 日走势均按模型公开折扣计算。'
        ? defaults.footer.description : footer?.description ?? defaults.footer.description,
      // 旧版空版权继承站点设置。新版显式清空时，前台隐藏版权行。
      copyright: footer?.brand_name == null ? footer?.copyright || copyright : footer.copyright ?? copyright,
    },
    appearance: { ...defaults.appearance, ...saved?.appearance },
  };
}
