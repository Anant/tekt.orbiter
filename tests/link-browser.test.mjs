import assert from 'node:assert/strict';
import test from 'node:test';
import { browserFromClientHints, linkBrowserParam, reportForContext, resetLinkBrowser, withLinkBrowser } from '../browser-extension/background/browser.js';

const grease = { brand: 'Not_A Brand', version: '24' };
const chromium = { brand: 'Chromium', version: '120' };
const chrome = { brand: 'Google Chrome', version: '120' };

test('brands name the browser, and a grease brand is ignored', () => {
  assert.deepEqual(browserFromClientHints({
    brands: [chromium, chrome, grease],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36',
  }), { name: 'Chrome' });
  assert.deepEqual(browserFromClientHints({
    brands: [
      { brand: 'Microsoft Edge', version: '120' },
      chromium,
      chrome,
      { brand: 'Not;A=Brand', version: '99' },
    ],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0',
  }), { name: 'Edge' });
  assert.deepEqual(browserFromClientHints({
    brands: [{ brand: 'Opera', version: '106' }, chromium, grease],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 OPR/106.0.0.0',
  }), { name: 'Opera' });
  assert.deepEqual(browserFromClientHints({
    brands: [{ brand: 'Vivaldi', version: '6' }, chromium],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Vivaldi/6.0',
  }), { name: 'Vivaldi' });
  assert.deepEqual(browserFromClientHints({
    brands: [{ brand: 'Arc', version: '1' }, chromium, chrome],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36',
  }), { name: 'Arc' });
});

test('Chromium without Google Chrome stays Chromium even when the user agent says Chrome', () => {
  assert.deepEqual(browserFromClientHints({
    brands: [chromium, { brand: 'Not/A)Brand', version: '24' }],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36',
  }), { name: 'Chromium' });
});

test('a fork named only in the user agent is not hidden by a generic brand', () => {
  const generic = [chromium, grease];
  assert.deepEqual(browserFromClientHints({
    brands: generic,
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 OPR/106.0.0.0',
  }), { name: 'Opera' });
  assert.deepEqual(browserFromClientHints({
    brands: generic,
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Vivaldi/6.5',
  }), { name: 'Vivaldi' });
  assert.deepEqual(browserFromClientHints({
    brands: generic,
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0',
  }), { name: 'Edge' });
  assert.deepEqual(browserFromClientHints({
    brands: [chrome, grease],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Arc/1.2.0',
  }), { name: 'Arc' });
});

test('Brave copies Chrome, so the Brave API is what names it', () => {
  const hints = {
    brands: [chromium, chrome, grease],
    userAgent: 'Mozilla/5.0 (Macintosh) AppleWebKit/537.36 Chrome/120.0.0.0 Safari/537.36',
  };
  assert.deepEqual(browserFromClientHints({ ...hints, brave: true }), { name: 'Brave' });
  assert.deepEqual(browserFromClientHints({ ...hints, brave: false }), { name: 'Chrome' });
  assert.deepEqual(browserFromClientHints({
    brands: [{ brand: 'Microsoft Edge', version: '120' }, chromium],
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Edg/120.0.0.0',
    brave: true,
  }), { name: 'Edge' });
});

test('the user agent is the fallback when there are no brands', () => {
  assert.deepEqual(browserFromClientHints({
    userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0',
  }), { name: 'Firefox' });
  assert.deepEqual(browserFromClientHints({
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Edg/120.0.0.0',
  }), { name: 'Edge' });
  assert.deepEqual(browserFromClientHints({
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 OPR/106.0.0.0',
  }), { name: 'Opera' });
  assert.deepEqual(browserFromClientHints({
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36 Arc/1.2.0',
  }), { name: 'Arc' });
  assert.deepEqual(browserFromClientHints({
    userAgent: 'Mozilla/5.0 (X11; rv:128.0) Gecko/20100101 Firefox/128.0 LibreWolf/128.0',
  }), { name: 'LibreWolf' });
  assert.equal(browserFromClientHints({ userAgent: 'SomeNewBrowser/1.0' }), null);
  assert.equal(browserFromClientHints({}), null);
});

test('a service worker does not announce Chrome until a page has checked for Brave', () => {
  const chrome = { name: 'Chrome' };
  const brave = { name: 'Brave' };
  assert.equal(reportForContext({ detected: chrome, stored: null, braveApi: false, worker: true }), null);
  assert.deepEqual(reportForContext({ detected: chrome, stored: brave, braveApi: false, worker: true }), brave);
  assert.deepEqual(reportForContext({ detected: chrome, stored: null, braveApi: false, worker: false }), chrome);
  assert.deepEqual(reportForContext({ detected: chrome, stored: null, braveApi: true, worker: true }), chrome);
  assert.deepEqual(reportForContext({ detected: { name: 'Edge' }, stored: null, braveApi: false, worker: true }), { name: 'Edge' });
  assert.deepEqual(reportForContext({ detected: null, stored: brave, braveApi: false, worker: true }), brave);
});

test('the report is the name only, and it joins a query that already has one', () => {
  const report = { name: 'Brave' };
  assert.equal(linkBrowserParam(report), `browser=${encodeURIComponent(JSON.stringify({ name: 'Brave' }))}`);
  assert.equal(JSON.parse(new URLSearchParams(linkBrowserParam(report)).get('browser')).name, 'Brave');
  assert.equal(Object.keys(JSON.parse(new URLSearchParams(linkBrowserParam(report)).get('browser'))).join(','), 'name');
  assert.equal(withLinkBrowser('/pair', report).startsWith('/pair?browser='), true);
  assert.equal(withLinkBrowser('/search?q=arm&provider=all', report).includes('&browser='), true);
  assert.equal(withLinkBrowser('/search?q=arm', report).includes('q=arm'), true);
  assert.equal(withLinkBrowser('/health', null), '/health');
  assert.equal(linkBrowserParam(null), '');
  assert.equal(linkBrowserParam({ name: '' }), '');
});

test('health is not a browser report, and a Link call sends the name', async () => {
  resetLinkBrowser({
    userAgent: 'Mozilla/5.0 Chrome/120.0.0.0 Safari/537.36',
    userAgentData: {
      brands: [chromium, grease],
      getHighEntropyValues: async () => ({ fullVersionList: [chromium, chrome, grease] }),
    },
    brave: { isBrave: async () => false },
  });
  globalThis.browser = {
    storage: { local: { get: async () => ({}), set: async () => {}, remove: async () => {} } },
  };
  const urls = [];
  globalThis.fetch = async url => {
    urls.push(String(url));
    return {
      ok: true,
      status: 200,
      json: async () => ({ orbit: true, apps: { claude: true } }),
    };
  };
  try {
    const { findOrbit, readApps } = await import('../browser-extension/orbit.js');
    assert.equal(await findOrbit(), 41479);
    await readApps(41479, 't'.repeat(64));
    assert.equal(urls[0].includes('/health'), true);
    assert.equal(urls[0].includes('browser='), false);
    const params = new URL(urls[1]).searchParams;
    assert.equal(new URL(urls[1]).pathname, '/apps');
    assert.deepEqual(JSON.parse(params.get('browser')), { name: 'Chrome' });
  } finally {
    resetLinkBrowser(undefined);
  }
});
