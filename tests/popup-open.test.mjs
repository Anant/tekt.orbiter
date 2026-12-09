import test from 'node:test';
import assert from 'node:assert/strict';
import { PAINT_BUDGET_MS, bridgeError, loadingLabel, openPopup, refreshBridge, shellFromCache } from '../browser-extension/open.js';

const cached = {
  token: 'paired',
  port: 41479,
  queue: [],
  findCache: {
    total: 1240,
    matches: [{ id: 'c', title: 'Cached chat', provider: 'claude', type: 'chat', url: 'https://claude.ai/chat/c' }],
  },
};

function viewOf(paint) {
  let view = {};
  return {
    view: () => view,
    paint: partial => { view = { ...view, ...partial }; },
  };
}

test('a remembered port is not treated as a live Orbiter', () => {
  assert.equal(shellFromCache({ ...cached, port: 41480 }).port, null);
});

test('the loading line names the index size', () => {
  assert.equal(loadingLabel(0), 'Loading saved chats…');
  assert.equal(loadingLabel(1), 'Loading 1 chat…');
  assert.equal(loadingLabel(1240), 'Loading 1,240 chats…');
});

test('a timed-out bridge says so, and keeps the last list when there is one', () => {
  const failure = new Error('The operation was aborted due to timeout');
  failure.name = 'TimeoutError';
  assert.match(bridgeError(failure, true), /did not answer in time/);
  assert.match(bridgeError(failure, true), /last time this popup opened/);
  assert.equal(bridgeError(failure, false), 'Orbiter did not answer in time.');
  assert.equal(bridgeError(new Error('Orbiter could not search.'), false), 'Orbiter could not search.');
});

test('the popup paints cached chats before the bridge answers', async () => {
  const ui = viewOf();
  let bridgeStarted = false;
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  const started = performance.now();
  const open = await openPopup({
    now: () => performance.now(),
    stored: async () => cached,
    paint: ui.paint,
    bridge: () => {
      bridgeStarted = true;
      return gate;
    },
  });
  const paintMs = performance.now() - started;
  assert.ok(paintMs < PAINT_BUDGET_MS, `shell painted in ${paintMs}ms`);
  assert.ok(open.timings.paintMs < PAINT_BUDGET_MS, `recorded paint ${open.timings.paintMs}ms`);
  assert.equal(ui.view().matches[0].title, 'Cached chat');
  assert.equal(ui.view().hint, 'Loading 1,240 chats…');
  assert.equal(ui.view().statusText, 'Looking for Orbiter…');
  assert.equal(bridgeStarted, true);
  let finished = false;
  open.refresh.then(() => { finished = true; });
  await new Promise(resolve => setTimeout(resolve, 40));
  assert.equal(finished, false);
  release({ searchMs: 1500 });
  const timings = await open.refresh;
  assert.equal(timings.searchMs, 1500);
  console.log(`popup open timings: paint ${open.timings.paintMs}ms, bridge held ${timings.totalMs}ms (paint budget ${PAINT_BUDGET_MS}ms)`);
});

test('search results paint while the rename list is still unanswered', async () => {
  const ui = viewOf();
  const shell = shellFromCache(cached);
  let sawFresh = false;
  const pending = refreshBridge({
    now: () => performance.now(),
    permissions: async () => true,
    findOrbit: async () => 41479,
    query: () => ({ q: '', provider: 'all', type: 'all' }),
    search: async () => ({
      matches: [{ id: 'n', title: 'Fresh', provider: 'claude', type: 'chat', url: 'https://claude.ai/chat/n' }],
      total: 1240,
    }),
    apps: () => new Promise(() => {}),
    renames: () => new Promise(() => {}),
    flush: () => new Promise(() => {}),
    remember: async saved => { assert.equal(saved.findCache.total, 1240); },
  }, shell, partial => {
    ui.paint(partial);
    if (partial.matches?.[0]?.title === 'Fresh') sawFresh = true;
  });
  await new Promise(resolve => setTimeout(resolve, 30));
  assert.equal(sawFresh, true);
  assert.equal(ui.view().hint, '');
  assert.equal(ui.view().statusText, 'Connected to Orbiter.');
  assert.notEqual(ui.view().showImport, true);
  pending.catch(() => {});
});

test('a port that no longer answers is not left for Save', async () => {
  const ui = viewOf();
  ui.paint({ port: 41479, token: 'paired' });
  await refreshBridge({
    now: () => performance.now(),
    permissions: async () => true,
    findOrbit: async () => null,
    query: () => ({ q: '', provider: 'all' }),
    search: async () => { throw new Error('should not search'); },
    apps: async () => { throw new Error('should not read apps'); },
    renames: async () => { throw new Error('should not list renames'); },
    flush: async () => { throw new Error('should not flush'); },
    remember: async () => {},
  }, shellFromCache(cached), ui.paint);
  assert.equal(ui.view().port, null);
  assert.match(ui.view().statusText, /not running/);
});

test('import stays hidden until the app list arrives', async () => {
  const ui = viewOf();
  let release;
  const apps = new Promise(resolve => { release = resolve; });
  const pending = refreshBridge({
    now: () => performance.now(),
    permissions: async () => true,
    findOrbit: async () => 41479,
    query: () => ({ q: '', provider: 'all', type: 'all' }),
    search: async () => ({ matches: [], total: 3 }),
    apps: () => apps,
    renames: () => new Promise(() => {}),
    flush: async () => {},
    remember: async () => {},
  }, shellFromCache({ token: 'paired' }), ui.paint);
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(ui.view().statusText, 'Connected to Orbiter.');
  assert.equal(ui.view().port, 41479);
  assert.notEqual(ui.view().showImport, true);
  release({
    appState: { apps: { claude: true, chatgpt: true, grok: false } },
    savedProviders: [],
  });
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(ui.view().showImport, true);
  assert.equal(ui.view().appState.apps.grok, false);
  pending.catch(() => {});
});

test('a search that times out stops the loading line and leaves the cached rows', async () => {
  const ui = viewOf();
  const shell = shellFromCache(cached);
  ui.paint(shell);
  const failure = new Error('signal timed out');
  failure.name = 'TimeoutError';
  const timings = await refreshBridge({
    now: () => performance.now(),
    permissions: async () => true,
    findOrbit: async () => 41479,
    query: () => ({ q: '', provider: 'all', type: 'all' }),
    search: async () => { throw failure; },
    apps: async () => ({ error: new Error('which apps are on did not name them') }),
    renames: async () => ({ summary: '' }),
    flush: async () => {},
    remember: async () => { throw new Error('a failed search must not replace the cache'); },
  }, shell, ui.paint);
  assert.match(ui.view().hint, /did not answer in time/);
  assert.equal(ui.view().refreshing, false);
  assert.equal(ui.view().matches[0].title, 'Cached chat');
  assert.equal(typeof timings.search, 'number');
});

test('a missing loopback permission stops looking and asks', async () => {
  const ui = viewOf();
  await refreshBridge({
    now: () => performance.now(),
    permissions: async () => false,
    findOrbit: async () => { throw new Error('should not probe'); },
    query: () => ({ q: '', provider: 'all' }),
    search: async () => { throw new Error('should not search'); },
    apps: async () => { throw new Error('should not read apps'); },
    renames: async () => { throw new Error('should not list renames'); },
    flush: async () => { throw new Error('should not flush'); },
    remember: async () => {},
  }, shellFromCache({ token: 'paired' }), ui.paint);
  assert.equal(ui.view().showConnect, true);
  assert.equal(ui.view().refreshing, false);
  assert.equal(ui.view().hint, '');
  assert.match(ui.view().statusText, /permission/);
});
