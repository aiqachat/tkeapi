import { useEffect, useMemo, useRef, useState } from 'react';
import { Button, Empty, Grid, Input, Pagination, Result, Segmented, Select, Spin } from 'antd';
import { AppstoreOutlined, ArrowDownOutlined, ArrowRightOutlined, ArrowUpOutlined, ClockCircleOutlined,
  CommentOutlined, PictureOutlined, SearchOutlined, StarFilled, StarOutlined, UnorderedListOutlined, VideoCameraOutlined } from '@ant-design/icons';
import { Trans, useTranslation } from 'react-i18next';
import useSettingsStore from '../../../store/settings';
import useAuthStore from '../../../store/auth';
import { formatApiDateTime } from '../../../utils/timedisplay';
import { useThemeStore } from '../../../store/theme';
import { DiscountSparkline, SparklineGradients, useQuotePolarity, sparklineColors } from '../ModelMarketplace/DiscountSparkline';
import MarketFooter from './MarketFooter';
import MarketHeader from './MarketHeader';
import { formatMarketDiscount, projectMarketOverview, type MarketEvent, type MarketQuote } from './quotes';
import useOverview from './useOverview';
import { portalConfig, portalText } from './portalConfig';
import './market-home.css';

type Board = 'all' | 'down' | 'up' | 'recent' | 'favorites';
const boardCards = ['down', 'up', 'recent'] as const;
const boardIcons = { down: <ArrowDownOutlined />, up: <ArrowUpOutlined />, recent: <ClockCircleOutlined /> };
const categories = ['all', 'video', 'chat', 'image'] as const;
type Category = typeof categories[number];
type View = 'list' | 'grid';
const categoryIcons = { video: <VideoCameraOutlined aria-hidden="true" />, chat: <CommentOutlined aria-hidden="true" />, image: <PictureOutlined aria-hidden="true" /> };
const viewKey = 'model_market_home_view';
const PAGE_SIZE = 25;
const watchKey = 'model_market_home_watchlist';

function Change({ value }: { value: number | null }) {
  const { t } = useTranslation('model_market_home');
  if (value == null) return <span title={t('discount.noBaseline')}>—</span>;
  return <span className={value < 0 ? 'mh-down' : value > 0 ? 'mh-up' : 'mh-muted'}>
    {value > 0 ? '+' : value < 0 ? '−' : ''}{Number(Math.abs(value).toFixed(2))}%
  </span>;
}

function ModelLink({ quote, label }: { quote: MarketQuote; label?: string }) {
  return <a className="mh-model-link" href={quote.detailPath} target={sessionStorage.getItem('token') ? '_self' : '_blank'} rel="noopener noreferrer" title={quote.callId}>
    {label || quote.name}
  </a>;
}

function readFavorites(): string[] {
  try {
    const items: unknown = JSON.parse(localStorage.getItem(watchKey) || '[]');
    return Array.isArray(items) ? items.filter((v): v is string => typeof v === 'string') : [];
  } catch { return []; }
}

export default function ModelMarketHome() {
  const settings = useSettingsStore(s => s.settings)!;
  const user = useAuthStore(s => s.user);
  const { t, i18n } = useTranslation('model_market_home');
  const { t: marketText } = useTranslation('model_marketplace', { lng: i18n.language.startsWith('zh') ? 'zh' : 'en' });
  const localized = (value: string) => portalText(value, i18n.language);
  const discount = (value: number | null) => formatMarketDiscount(value, t);
  const isLight = useThemeStore(s => s.themeMode === 'light');
  const [polarity] = useQuotePolarity();
  const colors = sparklineColors(isLight, polarity);
  const isXs = !!Grid.useBreakpoint().xs;
  const { data, error, retry } = useOverview();
  const market = useMemo(() => data ? projectMarketOverview(data, settings.currency?.currency_symbol || '¥', marketText) : null, [data, settings.currency?.currency_symbol, marketText]);
  const [board, setBoard] = useState<Board>('all');
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<Category>('all');
  const [view, setView] = useState<View>(() => {
    try { return localStorage.getItem(viewKey) === 'grid' ? 'grid' : 'list'; } catch { return 'list'; }
  });
  const [selected, setSelected] = useState('');
  const [page, setPage] = useState(1);
  const [favorites, setFavorites] = useState(readFavorites);
  const tableRef = useRef<HTMLElement>(null);
  const portal = portalConfig(data?.portal, settings);
  const brand = localized(portal.navigation.brand || settings.site.name || 'TokensByte');
  const title = localized(portal.home.title);
  const logo = portal.navigation.logo || settings.site.logo;
  const pageTitle = localized(portal.appearance.page_title) || `${title} · ${brand}`;
  useEffect(() => {
    const previous = document.title;
    document.title = pageTitle;
    return () => { document.title = previous; };
  }, [pageTitle]);
  const consoleHref = user?.role === 'admin'
    ? (settings.site.admin_path ? `/${settings.site.admin_path}/dashboard` : '/login')
    : user ? '/dashboard' : '/login';
  const rankings = useMemo(() => {
    const rows = market?.rows || [];
    return {
      all: rows, favorites: rows.filter(row => favorites.includes(row.key)),
      down: rows.filter(row => row.delta != null && row.delta < 0).sort((a,b) => a.delta! - b.delta!),
      up: rows.filter(row => row.delta != null && row.delta > 0).sort((a,b) => b.delta! - a.delta!),
    };
  }, [market, favorites]);
  const featured = rankings.all.find(row => row.key === selected) || rankings.down[0] || rankings.all[0];
  const events = market?.events || [];
  const asOf = market?.asOf || 0;
  const search = query.trim().toLowerCase();
  const matches = (row: MarketQuote) => (category === 'all' || row.category === category)
    && (!search || row.name.toLowerCase().includes(search) || row.callId.toLowerCase().includes(search));
  const listed = board === 'recent' ? [] : rankings[board].filter(matches);
  const recent = board === 'recent' ? events.filter(item => matches(item.quote)) : [];
  const count = board === 'recent' ? recent.length : listed.length;
  const currentPage = Math.min(page, Math.max(1, Math.ceil(count / PAGE_SIZE)));
  const start = (currentPage - 1) * PAGE_SIZE;
  const ranked = board === 'down' || board === 'up';
  const visible: { quote: MarketQuote; event?: MarketEvent }[] = board === 'recent'
    ? recent.slice(start, start + PAGE_SIZE).map(event => ({ quote: event.quote, event }))
    : listed.slice(start, start + PAGE_SIZE).map(quote => ({ quote }));
  function selectBoard(next: Board) {
    setBoard(next);
    setCategory('all');
    setQuery('');
    setPage(1);
    tableRef.current?.scrollIntoView({ block: 'start' });
  }
  function toggleFavorite(row: MarketQuote) {
    const next = favorites.includes(row.key) ? favorites.filter(k => k !== row.key) : [...favorites,row.key];
    setFavorites(next);
    try { localStorage.setItem(watchKey, JSON.stringify(next)); } catch { /* 浏览器禁用本地存储时，本页仍可使用自选。 */ }
  }
  function favoriteButton(q: MarketQuote) {
    const saved = favorites.includes(q.key);
    return <button className="mh-star" aria-label={t(saved ? 'watch.remove' : 'watch.add', { name: q.name })}
      aria-pressed={saved} onClick={() => toggleFavorite(q)}>{saved ? <StarFilled /> : <StarOutlined aria-hidden="true" />}</button>;
  }
  function changeFor(q: MarketQuote) {
    return q.baseline24h === 0 && q.discount != null && q.discount > 0
      ? t('discount.becamePaid') : <Change value={q.delta} />;
  }
  function identity(q: MarketQuote) {
    const kind = q.category;
    const meta = [q.provider, kind && t(`category.${kind}`)].filter(Boolean).join(' · ');
    return <div className="mh-identity">
      <span className="mh-type-icon" data-kind={kind} aria-hidden="true">{kind ? categoryIcons[kind] : <AppstoreOutlined aria-hidden="true" />}</span>
      <div><ModelLink quote={q} />{meta && <small>{meta}</small>}</div>
    </div>;
  }
  function renderTrend(quote: MarketQuote, large = false) {
    if (!quote.trend) return <span className="mh-muted">{t('state.noTrend')}</span>;
    const { sparkPoints, changeDirection } = quote.trend;
    return <DiscountSparkline points={sparkPoints} colors={colors} direction={changeDirection}
      label={t('discount.trend', { first: discount(sparkPoints[0]), last: discount(sparkPoints[sparkPoints.length - 1]) })}
      width={large ? 320 : isXs ? 62 : 114} height={large ? 55 : isXs ? 26 : 32} />;
  }
  const catalogue = data?.marketplace_status;
  const loginRequired = catalogue === 'login_required';
  if (error === 401) {
    return <Result status="info" title={t('state.signInTitle')} extra={<Button type="primary" href="/login?redirect=%2F">{t('state.signIn')}</Button>} />;
  }
  if (error === 403) {
    return <Result status="403" title={t('state.forbiddenTitle')} subTitle={t('state.forbiddenDetail')}
      extra={<Button href={consoleHref}>{t('state.dashboard')}</Button>} />;
  }
  const forbidden = catalogue === 'forbidden';
  const loading = !data && !error;
  if (loading && !user) return <div className="mh-empty"><Spin /></div>;
  const headings = board === 'recent' ? ['column.time','column.model','column.price','column.previous','column.next'] :
    ranked ? ['column.rank','column.model','column.price','column.baseline','column.discount','column.change','column.trend'] :
      ['column.watch','column.model','column.price','column.discount','column.change','column.trend'];
  return <div className="market-home" data-palette={portal.appearance.palette} id="market-top">
    <SparklineGradients colors={colors} />
    <MarketHeader brand={brand} logo={logo} navigation={portal.navigation} palette={portal.appearance.palette} consoleHref={consoleHref} user={user} site={settings.site}
      showMarketplace={catalogue === 'available'} showContacts={portal.contacts.items.length > 0} />
    <main className="mh-wrap mh-main">
      <section className="mh-hero">
        {portal.home.cover && <div className="mh-hero-cover" aria-hidden="true"><img src={portal.home.cover} alt="" /></div>}
        <div className="mh-intro">
          <h1>{title}</h1>
          <p>{localized(portal.home.subtitle) || (data?.history_enabled && rankings.all.some(row => row.delta != null) ? <Trans t={t} i18nKey="hero.summary"
            values={{ down: rankings.down.length, up: rankings.up.length }} components={{ strong: <strong /> }} /> : t('hero.description'))}</p>
          <button className="mh-cta" onClick={() => selectBoard('all')}>{t('hero.viewAll')} <span aria-hidden="true">↓</span></button>
        </div>
        {featured && <div className="mh-spotlight">
          <div className="mh-spot-head"><span>{t('hero.trend')}</span>
            <Select aria-label={t('hero.selectModel')} size="small" showSearch optionFilterProp="label" value={featured.key}
              onChange={setSelected} options={rankings.all.map(q => ({value:q.key,label:q.name}))} popupMatchSelectWidth={false} />
          </div>
          <div className="mh-hero-quote"><b>{discount(featured.discount)}</b><span>24h <Change value={featured.delta} /></span><ModelLink quote={featured} label={t('hero.details') + ' ↗'} /></div>
          <div className="mh-spot-price">{t('column.price')} {featured.currentPrice}</div>
          <div className="mh-plot">{renderTrend(featured, true)}</div>
        </div>}
      </section>
      {(error !== 0 || (catalogue && catalogue !== 'available')) && <div className="mh-notice" role="status">
        <span>{loginRequired ? t('state.loginRequired') : forbidden ? t('state.forbidden') :
          catalogue === 'disabled' ? t('state.disabled') : error === 404 ? t('state.unavailable') :
          data ? t('state.stale') : t('state.fetchError')}</span>
        {loginRequired ? <a href="/login">{t('state.signIn')}</a> : !forbidden && <Button size="small" onClick={retry}>{t('state.retry')}</Button>}
      </div>}
      <div className="mh-section-head" id="market-boards"><h2>{t('rankings')}</h2>
        {asOf > 0 && <small>{t('updated', { time: formatApiDateTime(new Date(asOf), 'MM-DD HH:mm') })}</small>}
      </div>
      <div className="mh-boards">
        {boardCards.map(kind => {
          const previews = kind === 'recent' ? events.slice(0,2).map(e => ({quote:e.quote,id:e.id,caption:formatApiDateTime(new Date(e.time),'MM-DD HH:mm')})) :
            rankings[kind].slice(0,2).map(q => ({quote:q,id:q.key,caption:<Change value={q.delta} />}));
          const total = kind === 'recent' ? events.length : rankings[kind].length;
          return <article key={kind} data-board={kind} className={'mh-card' + (board === kind ? ' selected' : '')}>
            <h3><button onClick={() => selectBoard(kind)} aria-label={t('viewBoard', { board: t(`board.${kind}`) })}><span className="mh-board-icon">{boardIcons[kind]}</span>{t(`board.${kind}`)}
              <span className="mh-board-total">{loading || catalogue !== 'available' ? '—' : total}</span><ArrowRightOutlined /></button></h3>
            {previews.map(({quote,id,caption}) => <div className="mh-preview" key={id}>
              <ModelLink quote={quote} /><span>{caption}</span><div className="mh-card-price">{quote.currentPrice}</div>
            </div>)}
            {!previews.length && <small className="mh-board-empty">{loading ? t('state.loading') : error && !data ? t('state.noData') : kind === 'recent' ? t('state.noChanges') : t('state.noRanked')}</small>}
          </article>;
        })}
      </div>
      <section ref={tableRef} className="mh-market" aria-label={t(`board.${board}`)}>
        <div className="mh-section-head"><h2>{t(`board.${board}`)} <span className="mh-result-count">{count}</span>{board === 'recent' && <small className="mh-period">{t('lastWeek')}</small>}</h2>
          <div className="mh-tools">
            <Input aria-label={t('search')} allowClear prefix={<SearchOutlined />} placeholder={t('searchPlaceholder')} value={query}
              onChange={e => { setQuery(e.target.value); setPage(1); }} />
            {board !== 'all' && <Button onClick={() => selectBoard('all')}>{t('allPrices')}</Button>}
            {board !== 'favorites' && <Button icon={<StarOutlined aria-hidden="true" />} onClick={() => selectBoard('favorites')}>{t('column.watch')}</Button>}
          </div>
        </div>
        <div className="mh-list-controls">
          <div className="mh-type-filters" role="group" aria-label={t('category.label')}>
            {categories.map(kind => <button key={kind} aria-pressed={category === kind}
              onClick={() => { setCategory(kind); setPage(1); }}>
              {kind !== 'all' && categoryIcons[kind]}{t(`category.${kind}`)}
            </button>)}
          </div>
          <Segmented<View> aria-label={t('view.label')} value={view} onChange={next => {
            setView(next);
            try { localStorage.setItem(viewKey, next); } catch { /* 受限浏览器仍可在本页切换。 */ }
          }} options={[
            { value: 'list', icon: <UnorderedListOutlined aria-hidden="true" />, label: t('view.list') },
            { value: 'grid', icon: <AppstoreOutlined aria-hidden="true" />, label: t('view.grid') },
          ]} />
        </div>
        {view === 'list' ? <div className="mh-table-scroll"><table><thead><tr>{headings.map(h => <th key={h} scope="col">{t(h)}</th>)}</tr></thead>
          <tbody>{visible.map(({quote: q, event}, i) => event ? <tr key={event.id}>
            <td>{formatApiDateTime(new Date(event.time),'MM-DD HH:mm')}</td><td>{identity(q)}</td><td className="mh-unit-price">{q.currentPrice}</td>
            <td>{discount(event.previous)}</td><td className={event.current < event.previous ? 'mh-down' : 'mh-up'}>{discount(event.current)}</td>
          </tr> : <tr key={q.key}>
            <td>{ranked ? start+i+1 : favoriteButton(q)}</td>
            <td>{identity(q)}</td><td className="mh-unit-price">{q.currentPrice}</td>
            {ranked && <td>{discount(q.baseline24h)}</td>}
            <td className="mh-rate">{discount(q.discount)}</td><td>{changeFor(q)}</td>
            <td>{renderTrend(q)}</td>
          </tr>)}</tbody>
        </table></div> : <div className="mh-quote-grid">
          {visible.map(({quote: q, event}, i) => <article key={event?.id ?? q.key} className="mh-quote-card">
            <header>{identity(q)}{favoriteButton(q)}</header>
            {event ? <>
              <time dateTime={new Date(event.time).toISOString()}>{formatApiDateTime(new Date(event.time),'MM-DD HH:mm')}</time>
              <div className="mh-event-rates"><span>{t('column.previous')}<b>{discount(event.previous)}</b></span>
                <ArrowRightOutlined /><span>{t('column.next')}<b className={event.current < event.previous ? 'mh-down' : 'mh-up'}>{discount(event.current)}</b></span></div>
            </> : <>
              <div className="mh-quote-metrics">
                <div><small>{t('column.discount')}</small><b>{discount(q.discount)}</b></div>
                <div><small>{t('column.change')}</small>{changeFor(q)}</div>
                <div className="mh-card-trend">{renderTrend(q)}</div>
              </div>
              {ranked && <div className="mh-rank-detail">
                <span>{t('column.rank')} {start+i+1}</span><span>{t('column.baseline')} {discount(q.baseline24h)}</span></div>}
            </>}
            <footer><small>{t('column.price')}</small>{q.currentPrice}</footer>
          </article>)}
        </div>}
        {loading ? <div className="mh-empty"><Spin /></div> : !count && <Empty image={Empty.PRESENTED_IMAGE_SIMPLE}
          description={query || category !== 'all' ? t('state.noMatches') : board === 'favorites' ? t('state.emptyWatchlist') : t('state.emptyMarket')} />}
        {count > PAGE_SIZE && <Pagination align="end" current={currentPage} pageSize={PAGE_SIZE} total={count} showSizeChanger={false} onChange={setPage} />}
      </section>
    </main>
    <MarketFooter footer={portal.footer} contacts={portal.contacts} />
  </div>;
}
