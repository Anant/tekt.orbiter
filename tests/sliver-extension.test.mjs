import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import { chrome } from './_app.mjs';
import { readSource } from './_source.mjs';

const event = () => { const heard = []; return { heard, addListener: fn => heard.push(fn), fire: (...args) => heard.forEach(fn => fn(...args)) }; };

function fakeBrowser({ store = {}, allowed = [], registered = [], tabs = [], panel, open } = {}) {
  const calls = [];
  const note = name => async (...args) => { calls.push([name, ...args]); };
  return {
    calls, store,
    storage: {
      local: {
        get: async keys => structuredClone(keys === null ? store : Object.fromEntries([keys].flat().filter(key => key in store).map(key => [key, store[key]]))),
        set: async patch => { Object.assign(store, patch); },
      },
      onChanged: event(),
    },
    permissions: { contains: async ({ origins }) => origins.every(origin => allowed.includes(origin)), request: async asked => { calls.push(['request', asked]); return false; } },
    scripting: {
      getRegisteredContentScripts: async () => registered,
      registerContentScripts: note('register'), updateContentScripts: note('update'), unregisterContentScripts: note('unregister'),
      executeScript: async ({ target }) => { calls.push(['inject', target.tabId]); if (target.tabId === 13) throw Error('an error page'); },
    },
    tabs: { query: async asked => { calls.push(['query', asked]); return tabs; } },
    sidePanel: { open: open ?? (async () => {}), setPanelBehavior() {} },
    windows: { create: note('window') },
    runtime: { getURL: path => `chrome-extension://link/${path}`, sendMessage: async message => { if (panel === undefined) throw Error('Receiving end does not exist.'); return message.windowId === panel || undefined; } },
  };
}

// orbit.js takes the browser as it finds it when it loads.
const world = fakeBrowser();
globalThis.chrome = world;
const { SITE_PREFIX, SLIVER_KEY, SLIVER_SITES, applySliver, openFromSliver, panelIsOpen, tellDesktop } = await import('../browser-extension/background/sliver.js');
const { hiddenSites, showAgainLabel, wireSliver } = await import('../browser-extension/sliver-settings.js');
const { ROBOT_GLYPH } = await import('../browser-extension/rail.js');
const script = readSource('browser-extension/sliver.js');
const CLAUDE = 'https://claude.ai/*';

test('the content script\'s copies are the originals', () => {
  assert.ok(script.includes(`'${ROBOT_GLYPH}'`));
  assert.ok(script.includes(`const ON = '${SLIVER_KEY}'`));
  assert.ok(script.includes(`\`${SITE_PREFIX}\${location.origin}\``));
  assert.match(script, /REST = 4, HOVER = 24, HEIGHT = 48/);
  assert.match(readSource('vite.extension.config.ts'), /'sliver\.js'/);
});

test('it asks for nothing the extension did not already ask for', () => {
  const manifest = JSON.parse(readSource('browser-extension/manifest.json'));
  assert.deepEqual(manifest.permissions, ['activeTab', 'alarms', 'scripting', 'sidePanel', 'storage']);
  assert.equal(manifest.content_scripts, undefined, 'a script named in the manifest would run before anyone turned it on');
  for (const site of SLIVER_SITES) assert.ok(manifest.optional_host_permissions.includes(site), site);
});

test('off is where it starts, and nothing is registered', async () => {
  const browser = fakeBrowser({ allowed: [CLAUDE], tabs: [{ id: 1 }] });
  assert.deepEqual(await applySliver(browser), []);
  assert.deepEqual(browser.calls, []);
});

test('on, it stands on the sites Link may see and on no others', async () => {
  const browser = fakeBrowser({ store: { [SLIVER_KEY]: true }, allowed: [CLAUDE], tabs: [{ id: 7 }, { id: 13 }, { id: 8 }] });
  assert.deepEqual(await applySliver(browser), [CLAUDE]);
  const [[name, [registered]]] = browser.calls;
  assert.equal(name, 'register');
  assert.deepEqual(registered.matches, [CLAUDE]);
  assert.deepEqual(registered.js, ['sliver.js']);
  assert.deepEqual(browser.calls.filter(([call]) => call === 'inject'), [['inject', 7], ['inject', 13], ['inject', 8]], 'one refusal does not stop the rest');
});

test('turned off, or with its last site taken away, it is unregistered', async () => {
  for (const [on, allowed] of [[false, [CLAUDE]], [true, []]]) {
    const browser = fakeBrowser({ store: { [SLIVER_KEY]: on }, allowed, registered: [{ id: 'orbiter-sliver' }] });
    assert.deepEqual(await applySliver(browser), []);
    assert.deepEqual(browser.calls.map(([name]) => name), ['unregister']);
  }
});

test('a click opens the panel in the turn it arrives in, and the quick panel when that is refused', async () => {
  let asked = null;
  const browser = fakeBrowser({ open: async where => { asked = where; } });
  const opening = openFromSliver(4, browser);
  assert.deepEqual(asked, { windowId: 4 }, 'asked before anything was waited for');
  assert.equal(await opening, 'panel');

  const warn = console.warn;
  const said = [];
  console.warn = text => said.push(text);
  const refused = fakeBrowser({ open: async () => { throw Error('needs a user gesture'); } });
  assert.equal(await openFromSliver(4, refused).finally(() => { console.warn = warn; }), 'popup');
  assert.equal(refused.calls[0][1].url, 'chrome-extension://link/popup.html');
  assert.match(said[0], /needs a user gesture/);
});

test('the panel answers for its own window, and silence means it is shut', async () => {
  assert.equal(await panelIsOpen(4, fakeBrowser({ panel: 4 })), true);
  assert.equal(await panelIsOpen(4, fakeBrowser({ panel: 5 })), false);
  assert.equal(await panelIsOpen(4, fakeBrowser()), false);
});

test('the desktop is told a tab number and whether its handle is up, and nothing about the page', async () => {
  const posted = [];
  const { fetch } = globalThis;
  globalThis.fetch = async (url, options) => { posted.push([url, options]); throw Error('Orbiter is not running'); };
  try {
    await tellDesktop(3, true);
    assert.equal(posted.length, 0, 'an unpaired browser has nobody to tell');
    Object.assign(world.store, { port: 41479, token: 'paired' });
    await tellDesktop(3, true);
  } finally {
    globalThis.fetch = fetch;
  }
  const [[url, options]] = posted;
  assert.match(url, /^http:\/\/127\.0\.0\.1:41479\/handle(\?browser=|$)/);
  assert.deepEqual(JSON.parse(options.body), { tab: 3, up: true });
});

function controls() {
  const make = () => ({ listeners: {}, addEventListener(type, fn) { this.listeners[type] = fn; } });
  const els = { 'edge-sliver': make(), 'sliver-again': make() };
  return { els, el: id => els[id] };
}

test('Settings asks for a site when there is none to stand on, and stays off when that is refused', async () => {
  const browser = fakeBrowser();
  const { els, el } = controls();
  const said = [];
  await wireSliver(el, browser, text => said.push(text));
  els['edge-sliver'].checked = true;
  await els['edge-sliver'].listeners.change();
  assert.deepEqual(browser.calls, [['request', { origins: SLIVER_SITES }]]);
  assert.equal(browser.store[SLIVER_KEY], undefined);
  assert.equal(els['edge-sliver'].checked, false);
  assert.match(said[0], /needs access to a chat site/);
});

test('Settings turns it on where Link may already stand, and brings back the sites it was hidden on', async () => {
  const claude = `${SITE_PREFIX}https://claude.ai`;
  const browser = fakeBrowser({ allowed: [CLAUDE], store: { [claude]: { hidden: true, side: 'left', y: .2 }, token: 'paired' } });
  const { els, el } = controls();
  await wireSliver(el, browser, assert.fail);
  els['edge-sliver'].checked = true;
  await els['edge-sliver'].listeners.change();
  assert.equal(browser.store[SLIVER_KEY], true);
  assert.equal(els['sliver-again'].hidden, false);
  assert.equal(els['sliver-again'].textContent, 'Show it again on 1 hidden site');
  assert.equal(showAgainLabel(2), 'Show it again on 2 hidden sites');
  await els['sliver-again'].listeners.click();
  assert.deepEqual(browser.store[claude], { hidden: false, side: 'left', y: .2 }, 'where it stood is kept');
  assert.deepEqual(await hiddenSites(browser), {});
  assert.equal(els['sliver-again'].hidden, true);
});

/** Runs in the page, before sliver.js. */
function play() {
  const event = () => { const heard = []; return { addListener: fn => heard.push(fn), removeListener: fn => heard.splice(heard.indexOf(fn), 1), fire: (...args) => [...heard].forEach(fn => fn(...args)), heard }; };
  const store = {}, sent = [];
  const site = `sliver:${location.origin}`;
  const browser = globalThis.browser = {
    runtime: { id: 'link', onMessage: event(), sendMessage: async message => { sent.push(message); return { panel: false }; } },
    storage: { onChanged: event(), local: { get: async () => ({ ...store }), set: async patch => put(patch) } },
  };
  const put = patch => {
    const changes = Object.fromEntries(Object.entries(patch).map(([key, newValue]) => [key, { newValue }]));
    Object.assign(store, patch);
    browser.storage.onChanged.fire(changes, 'local');
  };
  addEventListener('load', async () => {
    const seen = {};
    const host = () => document.querySelector('orbiter-link-edge');
    const at = () => { const box = host()?.getBoundingClientRect(); return box && box.width ? [innerWidth - box.right, box.left, box.width, box.height, box.top / (innerHeight - box.height)].map(n => Math.round(n * 100) / 100) : null; };
    const said = () => sent.filter(m => m.type === 'sliver-up').at(-1)?.up;
    await 0; await 0;
    seen.off = [at(), said()];
    put({ edgeSliver: true });
    seen.on = [at(), said()];
    const scroller = document.querySelector('#scroller');
    seen.bar = scroller.offsetWidth - scroller.clientWidth;
    scroller.style.overflowY = 'hidden';
    dispatchEvent(new Event('resize'));
    seen.noBar = at();
    // What lies beside the handle still belongs to the page.
    const box = host().getBoundingClientRect();
    seen.beside = document.elementFromPoint(box.left - 1, box.top + 20)?.id;
    seen.above = document.elementFromPoint(box.left + 1, box.top - 1)?.id;
    seen.over = document.elementFromPoint(box.left + 1, box.top + 20) === host();
    put({ [site]: { side: 'left', y: .25 } });
    seen.left = at();
    put({ [site]: { side: 'nonsense', y: 9 } });
    seen.nonsense = at();
    browser.runtime.onMessage.fire({ type: 'sliver-panel' });
    seen.panel = [at(), said()];
    put({ [site]: { hidden: true } });
    seen.hidden = [at(), said()];
    globalThis.orbiterSliverStop();
    seen.stopped = [host(), browser.storage.onChanged.heard.length, browser.runtime.onMessage.heard.length];
    document.body.dataset.seen = JSON.stringify(seen);
  });
}

test('on a page: flush to the edge or to a scrollbar, no wider than it looks, and gone when it should be', { skip: !chrome && 'no Chrome here' }, t => {
  const temp = mkdtempSync(join(tmpdir(), 'orbiter-sliver-'));
  t.after(() => rmSync(temp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  const page = join(temp, 'page.html');
  writeFileSync(page, `<!doctype html><style>html,body{margin:0;height:100%}div{display:flex;opacity:.5}#scroller{height:100%;overflow-y:scroll}#scroller::-webkit-scrollbar{width:12px}</style>
    <body><div id="scroller"><div style="height:3000px"></div></div><script>(${play})()</script><script>${script}</script>`);
  const run = spawnSync(chrome, ['--headless', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-first-run', `--user-data-dir=${join(temp, 'profile')}`,
    '--window-size=900,700', '--virtual-time-budget=1500', '--dump-dom', pathToFileURL(page).href], { encoding: 'utf8', timeout: 60_000 });
  const said = /data-seen="([^"]*)"/.exec(run.stdout)?.[1];
  assert.ok(said, `the page never reported: ${run.stderr}`);
  const seen = JSON.parse(said.replaceAll('&quot;', '"'));
  assert.deepEqual(seen.off, [null, false]);
  assert.equal(seen.bar, 12);
  const [right, , width, height, down] = seen.on[0];
  assert.deepEqual([right, width, height, down, seen.on[1]], [12, 4, 48, .5, true]);
  assert.equal(seen.noBar[0], 0);
  assert.deepEqual([seen.beside, seen.above, seen.over], ['scroller', 'scroller', true]);
  assert.deepEqual([seen.left[1], seen.left[4]], [0, .25]);
  assert.deepEqual([seen.nonsense[0], seen.nonsense[4]], [0, 1]);
  assert.deepEqual(seen.panel, [null, true], 'the browser still has Orbiter in hand');
  assert.deepEqual(seen.hidden, [null, false], 'hidden here, the desktop may show its own');
  assert.deepEqual(seen.stopped, [null, 0, 0]);
});
