import { App, Button, Tooltip } from 'antd';
import { CopyOutlined, ExportOutlined, MailOutlined, MessageOutlined, SendOutlined } from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { copyToClipboard } from '../../../utils/clipboard';
import { portalText, type PortalContact } from './portalConfig';

export default function MarketContacts({ items }: { items: PortalContact[] }) {
  const { t, i18n } = useTranslation('model_market_home');
  const { message } = App.useApp();
  async function copy(value: string) {
    if (await copyToClipboard(value)) message.success(t('contact.copied'));
    else message.error(t('contact.copyFailed'));
  }
  return <ul className="m-0 grid w-full list-none grid-cols-[repeat(auto-fill,minmax(min(100%,310px),1fr))] gap-3 p-0">
    {items.map((item, i) => {
      const label = portalText(item.label, i18n.language);
      const channel = portalText(item.channel, i18n.language);
      const value = item.value.trim();
      const web = /^https?:\/\//i.test(value);
      const email = !web && /^[^\s@:/?#]+@[^\s@:/?#]+\.[^\s@:/?#]+$/.test(value);
      const Icon = email ? MailOutlined : channel.toLowerCase() === 'telegram' ? SendOutlined : MessageOutlined;
      const action = t(web ? 'contact.open' : email ? 'contact.email' : 'contact.copy');
      return <li key={i} className="flex min-w-0 items-center gap-3 rounded-xl border border-[var(--border-custom)] bg-[var(--mh-paper,var(--bg))] px-3.5 py-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-full bg-[var(--mh-surface,var(--accent-bg))] text-[var(--foreground)]">
          <Icon aria-hidden className="text-base" />
        </span>
        <div className="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <strong className="text-sm font-semibold text-[var(--foreground)]">{label}</strong>
          <div className="mt-0.5 text-xs text-[var(--mh-muted,var(--text))]">{channel}{!web && <> · {value}</>}</div>
        </div>
        <Tooltip title={action} trigger={['hover', 'focus']}>
          <Button type="text" shape="circle" className="shrink-0" aria-label={`${label} · ${action}`}
            icon={web ? <ExportOutlined /> : email ? <SendOutlined /> : <CopyOutlined />}
            href={web ? value : email ? `mailto:${encodeURIComponent(value).replace('%40', '@')}` : undefined}
            target={web ? '_blank' : undefined} rel={web ? 'noopener noreferrer' : undefined}
            onClick={web || email ? undefined : () => void copy(value)} />
        </Tooltip>
      </li>;
    })}
  </ul>;
}
