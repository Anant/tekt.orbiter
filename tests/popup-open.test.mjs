import test from 'node:test';
import assert from 'node:assert/strict';
import { launchList, PAINT_BUDGET_MS, bridgeError, grantProvidersLabel, loadingLabel, missingHostOrigins, openPopup, refreshBridge, sameQuery, selectionAfterApps, shellFromCache, withDefaultProvider } from '../browser-extension/open.js';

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

test('pending probes do not drop a provider the saved-chat check may keep', () => {
  assert.equal(selectionAfterApps('grok', ['claude', 'chatgpt'], true), 'grok');
  assert.equal(selectionAfterApps('grok', ['claude', 'chatgpt'], false), 'all');
  assert.equal(selectionAfterApps('grok', ['claude', 'chatgpt', 'grok'], false), 'grok');
  assert.equal(selectionAfterApps('all', ['claude'], false), 'all');
});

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

function bridge(over) {
  return {
    now: () => performance.now(),
    permissions: async () => true,
    findOrbit: async () => 41479,
    query: () => ({ q: '', provider: 'all', type: 'all' }),
    search: async () => ({ matches: [], total: 0 }),
    apps: async () => ({ appState: { apps: { claude: true, chatgpt: true, grok: true } }, savedProviders: [] }),
    renames: async () => ({ summary: '' }),
    flush: async () => ({ sent: 0 }),
    remember: async () => {},
    ...over,
  };
}

test('a failed search after a queued save keeps the rows and says so', async () => {
  const ui = viewOf();
  let searches = 0;
  await refreshBridge(bridge({
    search: async () => {
      searches += 1;
      if (searches > 1) throw new Error('Orbiter could not search.');
      return {
        matches: [{ id: 'a', title: 'Before', type: 'chat', provider: 'claude', url: 'https://claude.ai/chat/a' }],
        total: 1,
      };
    },
    flush: async () => ({ sent: 1 }),
  }), shellFromCache({ token: 'paired', queue: [{ url: 'https://claude.ai/chat/a' }] }), ui.paint);
  assert.equal(ui.view().matches[0].title, 'Before');
  assert.match(ui.view().hint, /could not search/);
});

test('a flush of queued saves is searched again before the recent list is cached', async () => {
  const ui = viewOf();
  const seen = [];
  let searches = 0;
  await refreshBridge(bridge({
    search: async () => {
      searches += 1;
      const title = searches === 1 ? 'Before' : 'After';
      return { matches: [{ id: title, title, type: 'chat', provider: 'claude', url: 'https://claude.ai/chat/x' }], total: searches };
    },
    flush: async () => ({ sent: 1 }),
    remember: async saved => { seen.push(saved.findCache.matches[0].title); },
  }), shellFromCache({ token: 'paired', queue: [{ url: 'https://claude.ai/chat/x' }] }), ui.paint);
  assert.equal(ui.view().matches[0].title, 'After');
  assert.deepEqual(seen, ['After']);
});

test('a filtered response is dropped once the box has been cleared', async () => {
  const ui = viewOf();
  let live = { q: 'robot', provider: 'all', type: 'all' };
  let release;
  const pending = refreshBridge(bridge({
    query: () => live,
    search: () => new Promise(resolve => { release = resolve; }),
    remember: async () => { throw new Error('a filtered response must not become the recent list'); },
  }), shellFromCache({ token: 'paired' }), ui.paint);
  await new Promise(resolve => setTimeout(resolve, 10));
  live = { q: '', provider: 'all', type: 'all' };
  release({ matches: [{ id: 'r', title: 'Robot only', type: 'chat', provider: 'claude', url: 'https://claude.ai/chat/r' }], total: 1 });
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.notEqual(ui.view().matches?.[0]?.title, 'Robot only');
  assert.equal(sameQuery({ q: 'robot', provider: 'all', type: 'all' }, live), false);
  pending.catch(() => {});
});

test('renames and app settings paint while a flush is still pending', async () => {
  const ui = viewOf();
  const pending = refreshBridge(bridge({
    apps: async (_port, _token, ready) => {
      const appState = { apps: { claude: true, chatgpt: true, grok: false } };
      ready({ appState, savedProviders: [] });
      return { appState, savedProviders: [] };
    },
    renames: async () => ({ summary: '1 rename is queued for this browser. Nothing has been renamed yet.' }),
    flush: () => new Promise(() => {}),
  }), shellFromCache({ token: 'paired' }), ui.paint);
  await new Promise(resolve => setTimeout(resolve, 20));
  assert.equal(ui.view().showImport, true);
  assert.equal(ui.view().appState.apps.grok, false);
  assert.match(ui.view().renamesSummary, /1 rename is queued/);
  pending.catch(() => {});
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

test('missingHostOrigins finds ungranted Firefox origins individually and builds a one-click label', async () => {
  const granted = new Set(['https://grok.com/*', 'wss://grok.com/*']);
  const missing = await missingHostOrigins(
    [
      'https://claude.ai/*',
      'https://chatgpt.com/*',
      'https://grok.com/*',
      'wss://grok.com/*',
      'https://gemini.google.com/*',
      'https://copilot.microsoft.com/*',
      'https://m365.cloud.microsoft/*',
    ],
    async origin => granted.has(origin),
  );
  assert.deepEqual(missing, [
    'https://claude.ai/*',
    'https://chatgpt.com/*',
    'https://gemini.google.com/*',
    'https://copilot.microsoft.com/*',
    'https://m365.cloud.microsoft/*',
  ]);
  assert.equal(grantProvidersLabel(missing), 'Allow access to all chat sites');
  assert.equal(
    grantProvidersLabel(['https://gemini.google.com/*', 'https://m365.cloud.microsoft/*']),
    'Allow access to Gemini, M365 Copilot',
  );
  assert.equal(grantProvidersLabel([]), '');
});

test('the first paint restores only an explicitly open provider tray', async () => {
  assert.equal(shellFromCache(cached).trayOpen, false);
  assert.equal(shellFromCache({ trayOpen: 'false' }).trayOpen, false);
  let painted;
  await openPopup({
    now: () => 0,
    stored: async keys => ({ trayOpen: keys.includes('trayOpen') }),
    paint: shell => { painted = shell; },
    bridge: async () => {},
  });
  assert.equal(painted.trayOpen, true);
});

test('default launch follows enabled apps without changing the registry order', () => {
  const providers = ['claude', 'chatgpt', 'grok'].map(id => ({ id }));
  const ids = state => launchList(providers, state).map(app => app.id);
  assert.deepEqual(ids({ defaultApp: 'grok', apps: { chatgpt: false } }), ['grok', 'claude']);
  assert.deepEqual(ids({ defaultApp: 'grok', apps: { grok: false } }), ['claude', 'chatgpt']);
  assert.deepEqual(ids(null), ['claude', 'chatgpt', 'grok']);
});

test('a Link default provider wins only while that app is still on', () => {
  const apps = { claude: true, chatgpt: true, grok: false };
  assert.equal(withDefaultProvider({ apps, defaultApp: 'claude' }, 'chatgpt').defaultApp, 'chatgpt');
  assert.equal(withDefaultProvider({ apps, defaultApp: 'claude' }, 'grok').defaultApp, 'claude');
  assert.equal(withDefaultProvider({ apps, defaultApp: 'claude' }, '').defaultApp, 'claude');
  assert.deepEqual(launchList(['claude', 'chatgpt', 'grok'].map(id => ({ id })), withDefaultProvider({ apps, defaultApp: 'claude' }, 'chatgpt')).map(app => app.id), ['chatgpt', 'claude']);
  assert.equal(withDefaultProvider(null, 'chatgpt').defaultApp, 'chatgpt');
  assert.deepEqual(launchList(['claude', 'chatgpt', 'grok'].map(id => ({ id })), withDefaultProvider(null, 'chatgpt')).map(app => app.id), ['chatgpt', 'claude', 'grok']);
});
