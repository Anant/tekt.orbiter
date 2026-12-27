import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

// #394: the toolbar opens the panel, so a browser that is not paired has to be paired from here.
test('an unpaired panel opens Settings, pairs from it, and closes it again', async () => {
  const store = {};
  let window = false;
  const page = await loadPage('panel.html', {
    store,
    session: { panelSetup: true },
    desktop: url => {
      if (url.pathname === '/health') return json({ orbit: true });
      if (url.pathname === '/pair') return window ? json({ token: 'fresh' }) : json({ error: 'Press Pair a browser in Orbiter first.' }, 403);
      if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true }, defaultApp: 'claude', insertDraft: false });
      if (url.pathname === '/search') return json({ matches: [{ type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' }], total: 1 });
      return new Response('{}', { status: 404 });
    },
  });
  const { els } = page;

  // Settings is open without being asked for, and says what to do next.
  assert.equal(els.options.hidden, false);
  assert.equal(els['set-pair'].hidden, false);
  assert.equal(els['set-pair-how'].hidden, false);
  assert.equal(els['set-connect'].hidden, true);
  assert.match(els['set-state'].textContent, /Pair this browser/);
  // The page that asked for Settings is answered once.
  assert.equal('panelSetup' in page.session, false);

  // Orbiter is not in its pairing window yet: the refusal is shown and the button stays.
  await els['set-pair'].click();
  await settle();
  assert.equal(els.message.textContent, 'Press Pair a browser in Orbiter first.');
  assert.equal(els['set-pair'].hidden, false);
  assert.equal(store.token, undefined);

  window = true;
  await els['set-pair'].click();
  await settle();
  assert.equal(store.token, 'fresh');
  assert.equal(els['set-pair'].hidden, true);
  assert.equal(els['set-state'].textContent, 'Connected to Orbiter.');
  // It opened by itself, so it gets out of the way by itself.
  assert.equal(els.options.hidden, true);
  assert.equal(page.titles()[0], 'Budget');
});

test('the search page sends pairing to the side panel, not to a popup that may not exist', async () => {
  const { readSource } = await import('./_source.mjs');
  const search = readSource(new URL('../browser-extension/search.js', import.meta.url));
  // The panel is opened inside the click, before anything is awaited, or the browser refuses it.
  assert.match(search, /pair\?\.addEventListener\('click', async \(\) => \{[^]*?const opened = openPanel\(windowId\);\s*await api\.storage\.session\.set\(\{ \[SETUP_KEY\]: true \}\);/);
  assert.doesNotMatch(search, /Open the Orbiter Link popup and pair/);
});
