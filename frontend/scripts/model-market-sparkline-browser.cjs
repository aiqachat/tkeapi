const assert = require('node:assert/strict');
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || 'playwright');

// Run against an already running frontend. Both public APIs are replayed locally.
const origin = process.env.TEST_FRONTEND_ORIGIN || 'http://127.0.0.1:5173';
const model = { id: 42, name: 'Trend fixture', model_id: 'trend-fixture', mid: 'trend-fixture',
  global_discount_enabled: 1, global_discount: 0.5, original_id: 'trend-fixture', type_name: '视频', type_name_en: 'Video' };
const catalog = { enabled: true, models: [model], grouped_models: [{ ...model, variants: [model] }],
  providers: [], types: [], price_history_config: { enabled: true, live_quotes_enabled: true } };
const now = Date.UTC(2026, 10, 27), day = 86400000;
const overview = { ...catalog, marketplace_status: 'available', current_discounts: { 42: 0.5 },
  as_of: now, window_start: now - 7 * day, day_start: now - day, history_enabled: true,
  baselines: [{ model_id: 42, discount: 0.5, created_at: now - 3 * day }], history: [] };
const event = { model_id: 42, model_name: model.name, previous_discount: 1, current_discount: 0.5,
  created_at: new Date(now - 8 * day).toISOString() };
const trendPath = 'path[fill="none"][stroke-linejoin="round"]';
const chart = 'svg:has(path[fill^="url(#lq-spark-"])';

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.BROWSER_EXECUTABLE, headless: true });
  try {
    const context = await browser.newContext({ viewport: { width: 1200, height: 900 }, serviceWorkers: 'block' });
    // Align the viewer's theme before either tab mounts so color comparisons use the same palette.
    await context.addInitScript(() => localStorage.setItem('tokensbyte-theme-storage', JSON.stringify({
      state: { themePreference: 'light', themeMode: 'light' }, version: 0,
    })));
    let live = { enabled: true, items: [event], sparklines: { 42: [0.6, 0.8, 1, 0.5] } };
    const fixtures = {
      settings: { site: { name: 'Test', default_language: 'zh', default_theme: 'light' },
        currency: {}, login: {}, registration: {}, agreement: {}, menu_config: {} },
      'plugins/active': { active_plugins: [{ name: 'model_market_home' }, { name: 'model_marketplace' }] },
      'marketplace/public': catalog, 'model-market-home/overview': overview,
    };
    await context.route('**/api/v1/**', route => {
      const u = new URL(route.request().url());
      const key = u.pathname.split('/api/v1/')[1];
      const body = key === 'marketplace/public/price-history' && u.searchParams.get('scope') === 'live_quotes'
        ? live : fixtures[key] || {};
      return route.fulfill({ json: body });
    });
    const home = await context.newPage(), plaza = await context.newPage();
    async function openPages() {
      await Promise.all([home.goto(origin), plaza.goto(origin + '/models?tab=quotes')]);
    }
    const row = home.locator('.mh-market tbody tr').first();
    const mini = plaza.locator(chart).first();
    const hero = home.locator('.mh-plot svg');
    const shape = svg => svg.evaluate(el => ({
      paths: Array.from(el.querySelectorAll('path'), p => [p.getAttribute('d'), p.getAttribute('fill'), p.getAttribute('stroke')]),
      dots: Array.from(el.querySelectorAll('circle'), c => [c.getAttribute('cx'), c.getAttribute('cy')]),
      viewBox: el.getAttribute('viewBox'),
    }));
    // Match actual rendered SVGs, including event history outside the overview's 7-day window.
    for (const expectedPoints of [4, 2]) {
      await openPages();
      await row.locator(chart).waitFor();
      assert.deepEqual(await shape(row.locator(chart)), await shape(mini));
      // Each discount contributes a vertex; between discounts the renderer adds a horizontal step.
      const path = await hero.locator(trendPath).getAttribute('d');
      assert.equal((path.match(/[ML]/g) || []).length, 2 * expectedPoints);
      assert.equal(await row.locator('td').nth(4).innerText(), '0%');
      live = { ...live, sparklines: {} }; // legacy response falls back to the event's previous/current rates
    }
    const board = home.locator('.mh-market');
    await board.getByRole('button', { name: /^(视频|Video)$/ }).click();
    await board.locator('.ant-segmented-item').filter({ hasText: /卡片|Cards/ }).click();
    const card = board.locator('.mh-quote-card');
    assert.deepEqual(await shape(card.locator(chart)), await shape(mini));
    await board.getByRole('button', { name: /^(聊天|Chat)$/ }).click();
    await board.getByText(/没有匹配的模型|No matching models/).waitFor();
    assert.equal(await card.count(), 0);
    await board.getByRole('button', { name: /^(全部|All)$/ }).click();
    await board.locator('.ant-segmented-item').filter({ hasText: /列表|List/ }).click();
    live = { enabled: true, items: [], sparklines: {} };
    await home.reload();
    await row.locator(chart).waitFor();
    assert.equal(await row.locator(trendPath).getAttribute('stroke-dasharray'), '3 3');
    live = { enabled: false, items: [], sparklines: {} };
    await Promise.all([
      home.waitForResponse(response => response.url().includes('scope=live_quotes')),
      home.reload(),
    ]);
    await row.getByText(/暂无走势|Trend unavailable/).waitFor();
    assert.equal(await row.locator(chart).count(), 0);
    console.log('Portal list, spotlight and marketplace sparkline checks passed.');
  } finally {
    await browser.close();
  }
})().catch(error => { console.error(error); process.exitCode = 1; });
