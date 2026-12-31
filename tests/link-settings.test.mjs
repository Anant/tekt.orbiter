import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { json, loadPage, settle } from './_panel.mjs';
import { chromiumManifest, firefoxManifest } from '../scripts/package-extension.mjs';
import { activeFilterCount, applyLocalFilters, emptyFilters, tagsIn } from '../browser-extension/search-filters.js';

const read = path => readSource(new URL(`../${path}`, import.meta.url));

test('paired popup keeps pairing, import and diagnostics behind the gear', () => {
  const html = read('browser-extension/popup.html');
  const main = html.split('<section id="options"')[0];
  const options = html.split('<section id="options"')[1].split('</section>')[0];
  assert.match(html, /id="settings"[^>]*aria-label="Settings"/);
  assert.match(main, /id="pair"/);
  assert.match(main, /id="connect"/);
  assert.doesNotMatch(main, /id="import"/);
  assert.doesNotMatch(main, /id="diagnostics"/);
  assert.doesNotMatch(main, /id="grant-providers"/);
  for (const id of ['grant-providers', 'import', 'report', 'diagnostics', 'default-provider']) {
    assert.match(options, new RegExp(`id="${id}"`), id);
  }
  for (const heading of ['Connection', 'Access', 'Import', 'Default provider']) {
    assert.match(options, new RegExp(heading), heading);
  }
  assert.match(main, /id="find-scope"/);
  assert.match(html, /aria-label="Choose provider"/);
  assert.match(html, /role="listbox"/);
});

test('the panel Settings names the same four sections', () => {
  const options = read('browser-extension/panel.html').split('<section id="options"')[1].split('</section>')[0];
  for (const heading of ['Connection', 'Access', 'Import', 'Default provider']) {
    assert.match(options, new RegExp(heading), heading);
  }
  assert.match(options, /id="default-provider"/);
  assert.match(options, /id="import"/);
  assert.match(options, /id="diagnostics"/);
});

test('full-page search hides filters behind a toggle and an Apply button', () => {
  const html = read('browser-extension/search.html');
  assert.match(html, /id="filters"[^>]*aria-controls="advanced"/);
  assert.match(html, /id="advanced"[^>]*hidden/);
  assert.match(html, /id="apply-filters"/);
  assert.match(html, /id="filter-count"/);
  assert.match(html, /id="pinned"/);
  assert.match(html, /id="tags"/);
  assert.match(html, /id="clear-filters"/);
  const css = read('browser-extension/search.css') + read('browser-extension/popup.css');
  assert.match(css, /:focus-visible/);
  assert.match(css, /prefers-color-scheme: (light|dark)/);
  assert.match(read('browser-extension/search.css'), /--ol-bg/);
  assert.match(read('browser-extension/search.css'), /--ol-accent/);
});

test('local search filters count pins and tags, and leave provider to the route', () => {
  assert.deepEqual(emptyFilters(), { provider: 'all', type: 'all', pinned: false, tag: '' });
  assert.equal(activeFilterCount({ provider: 'claude', type: 'chat', pinned: true, tag: 'code' }), 4);
  const rows = [
    { title: 'A', pinned: true, tags: ['code'] },
    { title: 'B', pinned: false, tags: ['notes'] },
  ];
  assert.deepEqual(applyLocalFilters(rows, { pinned: true }).map(row => row.title), ['A']);
  assert.deepEqual(applyLocalFilters(rows, { tag: 'notes' }).map(row => row.title), ['B']);
  assert.deepEqual(tagsIn(rows), ['code', 'notes']);
});

test('Firefox and Chromium packages keep their own panel keys', () => {
  const source = JSON.parse(read('browser-extension/manifest.json'));
  const firefox = firefoxManifest(source);
  const chrome = chromiumManifest(source);
  const edge = chromiumManifest(source);
  assert.equal(firefox.browser_specific_settings.gecko.id, 'orbit@anant.us');
  assert.deepEqual(firefox.background.scripts, ['background.js']);
  assert.equal(firefox.sidebar_action.default_panel, 'panel.html');
  assert.equal(firefox.side_panel, undefined);
  assert.equal(firefox.permissions.includes('sidePanel'), false);
  assert.equal(firefox.permissions.includes('storage'), true);
  assert.equal(firefox.chrome_url_overrides.newtab, 'search.html');
  for (const manifest of [chrome, edge]) {
    assert.equal(manifest.browser_specific_settings, undefined);
    assert.equal(manifest.sidebar_action, undefined);
    assert.equal(manifest.background.scripts, undefined);
    assert.equal(manifest.background.service_worker, 'background.js');
    assert.equal(manifest.side_panel.default_path, 'panel.html');
    assert.equal(manifest.permissions.includes('sidePanel'), true);
    assert.equal(manifest.action.default_popup, 'popup.html');
    assert.equal(manifest.chrome_url_overrides.newtab, 'search.html');
  }
  assert.deepEqual(chrome, edge);
});

test('the extension talks to Firefox through browser, and asks for host access inside the click', () => {
  const orbit = read('browser-extension/orbit.js');
  assert.match(orbit, /globalThis\.browser \?\? globalThis\.chrome/);
  const popup = read('browser-extension/popup.js');
  assert.match(popup, /permissions\.request\(\{ origins \}\)/);
  assert.match(popup, /Call permissions\.request synchronously in the click handler so Firefox preserves the user gesture/);
  assert.equal(/world\s*:\s*['"]MAIN['"]/.test(read('browser-extension/background.js')), false);
});

test('a paired popup can open Settings and change the default provider', async () => {
  const store = { token: 'paired', port: 41479 };
  const page = await loadPage('popup.html', {
    store,
    desktop: url => {
      if (url.pathname === '/health') return json({ orbit: true });
      if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true, grok: true }, defaultApp: 'claude', insertDraft: false });
      if (url.pathname === '/search') return json({ matches: [{ type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' }], total: 1 });
      if (url.pathname === '/renames') return json({ renames: [] });
      return new Response('{}', { status: 404 });
    },
  });
  const { els } = page;
  assert.equal(els.options.hidden, true);
  assert.notEqual(els.pair.hidden, false);
  assert.notEqual(els.connect.hidden, false);
  els.settings.click();
  assert.equal(els.options.hidden, false);
  assert.equal(els.settings['aria-expanded'], 'true');
  await settle();
  els['default-provider'].value = 'chatgpt';
  await els['default-provider'].listeners.change();
  assert.equal(store.linkDefaultProvider, 'chatgpt');
});
