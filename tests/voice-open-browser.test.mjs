import test from 'node:test';
import assert from 'node:assert/strict';
import { chrome, inApp } from './_app.mjs';

/** Runs in the page: the real App on a Tauri bridge that records which browser each link went to. */
function play() {
  const callbacks = new Map(), listeners = [], errors = [], opened = [];
  let next = 1;
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const chat = (id, title, provider = 'claude') => ({ id, type: 'chat', title, provider, url: 'https://claude.ai/chat/' + id });
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    load_data: () => JSON.stringify({ items: [chat('g1', 'GTM launch'), chat('g2', 'GTM pricing'), chat('r', 'Roadmap'), chat('u', 'Budget')], settings: { insertDraft: true } }),
    capabilities: () => ({ os: 'linux', session: 'x11', tray: true, shortcut: true }),
    source_browsers: () => [{ id: 'r', name: 'Firefox' }, { id: 'g1', name: 'Firefox' }, { id: 'g2', name: 'Firefox' }],
    prime_handoff: ({ url }) => ({ id: 'ph', url: url + '#primed' }),
    prime_withdraw: () => 'gone',
    open_url: ({ url }) => { opened.push([url, null]); },
    open_in_browser: ({ url, browser }) => {
      opened.push([url, browser]);
      const missing = browser === 'Vivaldi';
      return { browser: missing ? 'system default' : browser, fallback: missing ? 'Vivaldi is not installed, so this opens in the system default browser.' : null, warning: null };
    },
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { return answers[command]?.(args) ?? null; },
  };

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + '. The page shows: ' + (document.body.innerText.slice(0, 600) || 'nothing') + '\nPage errors: ' + (errors.join('\n') || 'none'));
  };
  const notice = () => document.querySelector('.toast [aria-label="Dismiss message"]')?.closest('.toast').querySelector('span').textContent ?? '';
  const rows = () => ['GTM launch', 'GTM pricing', 'Roadmap', 'Budget'].filter(title => document.querySelector('.list-panel')?.innerText.includes(title));
  const open = async payload => {
    opened.length = 0;
    emit('voice-open', { prompt: '', browser: null, ...payload, url: 'https://claude.ai/chat/' + payload.id });
    await until('a link to open for ' + JSON.stringify(payload), () => opened.length);
    await wait(150);
    return { opened: opened.slice(), notice: notice() };
  };

  window.addEventListener('load', async () => {
    const seen = {};
    try {
      await until('the voice listeners', () => listeners.some(l => l.event === 'voice-open'));
      await until('the saved chats', () => document.querySelector('.rail-header'));
      await wait(500);
      seen.recorded = (await open({ id: 'r' })).opened;
      seen.named = (await open({ id: 'r', browser: 'Edge' })).opened;
      seen.unknown = (await open({ id: 'u' })).opened;
      seen.missing = await open({ id: 'r', browser: 'Vivaldi' });
      seen.primed = await open({ id: 'r', prompt: 'summarise risks', browser: 'Vivaldi' });

      opened.length = 0;
      emit('voice-find', { query: 'GTM', provider: null, scope: 'all', prompt: '', browser: 'Edge', ids: ['g1', 'g2'] });
      await until('both matches', () => rows().length === 2);
      await wait(300);
      seen.tied = { rows: rows(), opened: opened.slice(), notice: notice() };
      [...document.querySelectorAll('.list-panel button')].find(b => b.textContent.includes('GTM pricing')).click();
      await until('the chosen one to open', () => opened.length);
      seen.chosen = opened.slice();
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

// Skipping is for a developer without Chrome. On CI it would pass a platform nobody tested.
test('a spoken open uses the named browser, then the recorded one, and opens no tie', { skip: !chrome && !process.env.CI }, async t => {
  const seen = await inApp(t, play);
  assert.equal(seen.error, undefined);
  assert.deepEqual(seen.recorded, [['https://claude.ai/chat/r', 'Firefox']]);
  assert.deepEqual(seen.named, [['https://claude.ai/chat/r', 'Edge']]);
  assert.deepEqual(seen.unknown, [['https://claude.ai/chat/u', null]], 'an unknown browser is the default-browser setting');
  assert.deepEqual(seen.missing, {
    opened: [['https://claude.ai/chat/r', 'Vivaldi']],
    notice: 'Vivaldi is not installed, so this opens in the system default browser.',
  });
  assert.deepEqual(seen.primed.opened, [['https://claude.ai/chat/r#primed', 'Vivaldi']]);
  assert.match(seen.primed.notice, /^Vivaldi is not installed, .* does not send it\.$/);
  assert.deepEqual(seen.tied, { rows: ['GTM launch', 'GTM pricing'], opened: [], notice: 'Nothing is open yet. Choose the one to open in Edge.' });
  assert.deepEqual(seen.chosen, [['https://claude.ai/chat/g2', 'Edge']], 'the match that was chosen opens in the browser that was named');
});
