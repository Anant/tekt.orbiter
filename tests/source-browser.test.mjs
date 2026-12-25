import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { chatBody } from '../browser-extension/orbit.js';
import { browserMark, indexedBrowser, sourceMap, spokenBrowser } from '../src/source-browser.mjs';

test('a recorded browser is a name, and a missing row is not a guess', () => {
  assert.equal(indexedBrowser(null), null);
  assert.equal(indexedBrowser({}), null);
  assert.equal(indexedBrowser({ name: '  ' }), null);
  assert.deepEqual(indexedBrowser({ name: 'Firefox' }), { name: 'Firefox', profile: '', label: 'Firefox' });
  assert.deepEqual(
    indexedBrowser({ name: ' Firefox ', profile: ' default-release ' }),
    { name: 'Firefox', profile: 'default-release', label: 'Firefox · default-release' },
  );
});

test('each known browser has its own mark, and an unnamed row has none', () => {
  assert.equal(browserMark(''), null);
  assert.notEqual(browserMark('Firefox').letter, browserMark('Chrome').letter);
  assert.notEqual(browserMark('Firefox').color, browserMark('Chrome').color);
  assert.equal(browserMark('Brave').letter, 'B');
  assert.equal(browserMark('Edge').letter, 'E');
  assert.equal(browserMark('Chromium').letter, 'Cr');
  assert.equal(browserMark('Orion').letter, 'O');
  const mapped = sourceMap([
    { id: 'chatgpt-1', name: 'Firefox', profile: '' },
    { id: 'chatgpt-2', name: '  ' },
    { name: 'Edge' },
  ]);
  assert.deepEqual(mapped['chatgpt-1'], { name: 'Firefox', profile: '', label: 'Firefox' });
  assert.equal(mapped['chatgpt-2'], undefined);
  assert.equal(Object.keys(mapped).length, 1);
});

test('speech opens in the named browser, then the recorded one, and otherwise decides nothing', () => {
  const recorded = { name: 'Firefox', profile: '', label: 'Firefox' };
  assert.equal(spokenBrowser('Edge', recorded), 'Edge');
  assert.equal(spokenBrowser('', recorded), 'Firefox');
  assert.equal(spokenBrowser(null, { name: 'Google Chrome' }), 'Chrome');
  // Unknown: the default-browser settings decide, as they do for a click.
  for (const unknown of [undefined, null, { name: '' }, { name: 'Chrome or Edge' }, { name: 'A browser' }]) {
    assert.equal(spokenBrowser('', unknown), undefined);
  }
});

test('an import names the browser Link reported, and nothing else', () => {
  assert.deepEqual(chatBody([{ id: 'chatgpt-1' }], undefined, { name: 'Firefox' }), {
    items: [{ id: 'chatgpt-1' }],
    sourceBrowser: { name: 'Firefox' },
  });
  assert.equal('profile' in chatBody([], undefined, { name: 'Firefox' }).sourceBrowser, false);
  const sweep = { provider: 'chatgpt', type: 'chat', ids: ['chatgpt-1'] };
  assert.deepEqual(chatBody([], sweep, { name: ' Brave ' }), {
    items: [],
    sweep,
    sourceBrowser: { name: 'Brave' },
  });
  assert.equal(chatBody([{ id: 'a' }], undefined, null).sourceBrowser, undefined);
  assert.equal(chatBody([{ id: 'a' }], undefined, {}).sourceBrowser, undefined);
  assert.equal(chatBody([{ id: 'a' }], undefined, { name: '   ' }).sourceBrowser, undefined);
});

test('the index row shows the browser Link recorded, and Open in uses the setting list', () => {
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const menu = readFileSync(new URL('../src/row-menu.mjs', import.meta.url), 'utf8');
  const prefs = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  const mark = readFileSync(new URL('../src/browser-mark.tsx', import.meta.url), 'utf8');
  assert.match(app, /BrowserMark/);
  assert.match(app, /Indexed in /);
  assert.match(app, /source_browsers/);
  assert.match(app, /source-browsers-changed/);
  assert.match(app, /openingBrowser/);
  assert.match(app, /menuActions/);
  assert.match(menu, /Open in…/);
  assert.match(prefs, /Default browser for /);
  assert.match(prefs, /providerBrowserOptions/);
  assert.match(prefs, /onProviderBrowser/);
  assert.match(mark, /browserMark/);
});
