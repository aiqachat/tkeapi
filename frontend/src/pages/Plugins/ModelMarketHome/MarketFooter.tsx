import { useTranslation } from 'react-i18next';
import { portalText, type PortalConfig } from './portalConfig';
import MarketContacts from './MarketContacts';

export default function MarketFooter({ footer, contacts }: Pick<PortalConfig, 'footer' | 'contacts'>) {
  const { t, i18n } = useTranslation('model_market_home');
  const localized = (value: string) => portalText(value, i18n.language);
  const links = footer.links.filter(link => link.enabled !== false && link.href);
  const terms = footer.terms_enabled && footer.terms_text && footer.terms_link;
  const privacy = footer.privacy_enabled && footer.privacy_text && footer.privacy_link;
  const hasLegal = Boolean(terms || privacy || footer.icp_number);
  return <footer className="mh-footer"><div className="mh-wrap">
    <div className="mh-footer-cols">
      {(footer.brand_name || footer.description || footer.company_name || footer.company_address) && <div className="mh-footer-brand">
        {footer.brand_name && <strong>{localized(footer.brand_name)}</strong>}
        {footer.description && <p>{localized(footer.description)}</p>}
        {(footer.company_name || footer.company_address) && <div className="mh-footer-company">
          {footer.company_name && <div>{localized(footer.company_name)}</div>}
          {footer.company_address && <div>{localized(footer.company_address)}</div>}
        </div>}
      </div>}
      {links.length > 0 && <nav aria-label={localized(footer.links_title) || t('footer.links')}>
        {footer.links_title && <h3>{localized(footer.links_title)}</h3>}
        {links.map((link, i) => <a key={i} href={link.href}>{localized(link.label)}</a>)}
      </nav>}
      {(footer.news_title || footer.news_description) && <section>
        {footer.news_title && <h3>{localized(footer.news_title)}</h3>}
        {footer.news_description && <p>{localized(footer.news_description)}</p>}
      </section>}
    </div>
    {contacts.items.length > 0 && <section id="market-contact" aria-labelledby="market-contact-heading">
      <h3 id="market-contact-heading">{t('contact.title')}</h3>
      <MarketContacts items={contacts.items} />
    </section>}
    {(footer.copyright || hasLegal) && <div className="mh-footer-base">
      {footer.copyright && <span>{localized(footer.copyright)}</span>}
      {hasLegal && <nav aria-label={t('footer.legal')}>
        {terms && <a href={footer.terms_link}>{localized(footer.terms_text)}</a>}
        {privacy && <a href={footer.privacy_link}>{localized(footer.privacy_text)}</a>}
        {footer.icp_number && <a href="https://beian.miit.gov.cn/" target="_blank" rel="noopener noreferrer">{footer.icp_number}</a>}
      </nav>}
    </div>}
  </div></footer>;
}
