import test from 'node:test';
import assert from 'node:assert/strict';
import { IMPORT_TTL_MS, createImportWriter, importIsLive, staleImportState, STALE_IMPORT_ERROR } from '../browser-extension/background/import-lock.js';
import { linkSurfaceState, signedOutFromImport, signedOutProvider, OFFLINE_MESSAGE, UNPAIRED_MESSAGE } from '../browser-extension/background/link-state.js';
import { escapeRegExp, highlightPattern, seedSearchInput, urlWithoutQuery } from '../browser-extension/search-query.js';

test('regex and glob metacharacters, including braces, stay literal', () => {
  assert.equal(escapeRegExp('{'), '\\{');
  assert.equal(escapeRegExp('}'), '\\}');
  assert.equal(escapeRegExp('a*b?c[d]'), 'a\\*b\\?c\\[d\\]');
  const pattern = highlightPattern('{foo}');
  assert.ok(pattern);
  assert.equal('{foo} bar'.split(pattern)[1], '{foo}');
  assert.equal(String(highlightPattern('{')), String(highlightPattern('{')));
  assert.doesNotThrow(() => '{'.split(highlightPattern('{')));
  assert.equal(urlWithoutQuery('chrome-extension://id/search.html?q=%7Bsecret%7D').searchParams.get('q'), null);
});

test('offline, unpaired and signed-out each have their own message and action', () => {
  const offline = linkSurfaceState({ port: null, token: 'paired' });
  const unpaired = linkSurfaceState({ port: 41479, token: null });
  const signedOut = linkSurfaceState({
    port: 41479,
    token: 'paired',
    signedOut: signedOutProvider('https://claude.ai/login'),
  });
  assert.equal(offline.kind, 'offline');
  assert.equal(offline.message, OFFLINE_MESSAGE);
  assert.equal(offline.action, 'retry');
  assert.equal(unpaired.kind, 'unpaired');
  assert.equal(unpaired.message, UNPAIRED_MESSAGE);
  assert.equal(unpaired.action, 'pair');
  assert.equal(signedOut.kind, 'signed-out');
  assert.match(signedOut.message, /Sign in to Claude/);
  assert.equal(signedOut.action, 'sign-in');
  assert.equal(linkSurfaceState({ port: 41479, token: 'paired' }).kind, 'ready');
  assert.equal(signedOutProvider('https://claude.ai/chat/abc'), null);
  assert.equal(signedOutFromImport({ problems: ['Claude chats: Open claude.ai, sign in, and try again.'] })?.id, 'claude');
});

test('Copilot sign-in follows the host named in the import note', () => {
  const m365 = signedOutFromImport({
    problems: ['Copilot chats: Open m365.cloud.microsoft, sign in, and try again. Those chats were not indexed.'],
  });
  const consumer = signedOutFromImport({
    problems: ['Copilot chats: Open copilot.com, sign in, and try again. Those chats were not indexed.'],
  });
  assert.equal(m365?.host, 'm365.cloud.microsoft');
  assert.equal(m365?.url, 'https://m365.cloud.microsoft/chat/');
  assert.equal(consumer?.host, 'copilot.com');
  assert.equal(consumer?.url, 'https://copilot.com/');
});

test('a full-search reload restores the per-tab draft after the popup handoff is gone', () => {
  assert.equal(seedSearchInput({ pending: 'from popup > keep', draft: 'old', fromUrl: 'url' }), 'from popup > keep');
  assert.equal(seedSearchInput({ pending: '', draft: 'release notes > Draft a follow-up', fromUrl: '' }), 'release notes > Draft a follow-up');
  assert.equal(seedSearchInput({ draft: '', fromUrl: 'legacy' }), 'legacy');
});

test('a late heartbeat cannot overwrite the finished import report', async () => {
  let stored = { import: { running: true, found: 12, added: 0 } };
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  let reads = 0;
  const writer = createImportWriter({
    get: async () => {
      reads += 1;
      if (reads === 1) await gate;
      return { import: stored.import };
    },
    set: async data => { stored = { ...stored, ...data }; },
  }, () => 50);
  writer.begin();
  const beat = writer.heartbeat();
  writer.end();
  const terminal = writer.write({ running: false, added: 12, found: 12, report: { rows: ['done'] } });
  release();
  await beat;
  await terminal;
  assert.equal(stored.import.running, false);
  assert.equal(stored.import.added, 12);
  assert.deepEqual(stored.import.report, { rows: ['done'] });
});

test('a running import without a fresh heartbeat is treated as stopped', () => {
  const now = 1_000_000;
  assert.equal(importIsLive({ running: true, at: now - 1_000 }, now), true);
  assert.equal(importIsLive({ running: true, at: now - IMPORT_TTL_MS - 1 }, now), false);
  assert.equal(importIsLive({ running: true }, now), false);
  const recovered = staleImportState({ running: true, at: now - IMPORT_TTL_MS - 1, added: 2 }, now);
  assert.equal(recovered.running, false);
  assert.equal(recovered.added, 2);
  assert.equal(recovered.error, STALE_IMPORT_ERROR);
  assert.equal(staleImportState({ running: true, at: now }, now).running, true);
});

function json(data, status = 200) {
  return new Response(typeof data === 'string' ? data : JSON.stringify(data), {
    status,
    headers: { 'Content-Type': typeof data === 'string' ? 'text/html' : 'application/json' },
  });
}

const store = { token: 'paired', port: 41479 };
const seen = [];
globalThis.chrome = {
  storage: {
    local: {
      get: async keys => {
        if (keys == null) return { ...store };
        const list = Array.isArray(keys) ? keys : [keys];
        return Object.fromEntries(list.map(key => [key, store[key]]));
      },
      set: async data => { Object.assign(store, data); },
      remove: async key => { delete store[key]; },
    },
  },
  permissions: { contains: async () => true },
  tabs: {
    query: async () => [],
    create: async () => null,
    get: async () => null,
    remove: async () => {},
  },
  runtime: {},
};

test('a Claude rate limit records a warning and still reads later providers', async () => {
  store.token = 'paired';
  store.port = 41479;
  seen.length = 0;
  globalThis.fetch = async url => {
    const href = String(url);
    seen.push(href);
    if (href.includes('127.0.0.1') && href.includes('/health')) return json({ orbit: true });
    if (href.includes('/apps')) {
      return json({ apps: { claude: true, chatgpt: true, grok: false, gemini: true, copilot: true } });
    }
    if (href.includes('/chats')) return json({ added: 0, skipped: 0, linked: 0, renamed: 0 });
    if (href.includes('claude.ai')) return json({ error: 'slow down' }, 429);
    if (href.includes('chatgpt.com')) return json({ error: 'nope' }, 500);
    if (href.includes('gemini.google.com')) return json('<html></html>');
    if (href.includes('copilot')) return json({ error: 'nope' }, 500);
    return json({}, 404);
  };

  const { agreeToImport } = await import('../browser-extension/background/disclosure.js');
  await agreeToImport();
  const { runImport } = await import('../browser-extension/background/import.js');
  const result = await runImport();
  assert.equal(result.running, false);
  assert.ok(seen.some(url => url.includes('claude.ai')), 'Claude should have been read');
  assert.ok(seen.some(url => url.includes('chatgpt.com')), 'ChatGPT should still be read after Claude 429');
  assert.ok(seen.some(url => url.includes('gemini.google.com')), 'Gemini should still be read after Claude 429');
  assert.ok(seen.some(url => url.includes('copilot')), 'Copilot should still be read after Claude 429');
  assert.ok(
    (result.problems ?? []).some(problem => /asked to slow down/i.test(problem) && /still be imported/i.test(problem)),
    result.problems?.join(' | '),
  );
  assert.equal(store.import?.running, false);
});

test('an abandoned running import is cleared when the worker starts again', async () => {
  store.import = { running: true, provider: 'Claude chats', found: 3, at: Date.now() - 5_000 };
  const { recoverAbandonedImport } = await import('../browser-extension/background/import.js');
  const recovered = await recoverAbandonedImport();
  assert.equal(recovered.running, false);
  assert.equal(store.import.running, false);
  assert.match(store.import.error, /background worker/);
});
