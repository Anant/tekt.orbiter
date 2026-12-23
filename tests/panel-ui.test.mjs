import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// panel.html runs popup.js. This drives its real handlers against a paired, answering desktop.
class Element {
  children = [];
  dataset = {};
  value = '';
  listeners = {};
  classList = { add() {}, remove() {}, toggle() {} };
  removeAttribute(key) { delete this[key]; }
  setAttribute(key, value) { this[key] = value; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  click() { this.listeners.click({ currentTarget: this }); }
  scrollIntoView() {}
  focus() {}
}

function event() {
  const listeners = [];
  return { addListener: fn => listeners.push(fn), fire: (...args) => listeners.forEach(fn => fn(...args)) };
}

const settle = async () => { for (let i = 0; i < 20; i++) await new Promise(resolve => setImmediate(resolve)); };
const json = data => new Response(JSON.stringify(data), { headers: { 'Content-Type': 'application/json' } });

test('the rail: tabs, projects, a new chat, and keeping up with the browser', async () => {
  const html = readFileSync(new URL('../browser-extension/panel.html', import.meta.url), 'utf8');
  const els = Object.fromEntries([...html.matchAll(/id="([^"]+)"/g)].map(([, id]) => [id, new Element()]));
  els.options.hidden = true;
  const store = { token: 'paired', port: 41479 };
  const searches = [], sent = [];
  let tab = { url: 'https://claude.ai/chat/one', title: 'One' };
  let running = true;
  let closed = false;
  const onActivated = event(), onUpdated = event(), onChanged = event();
  globalThis.window = { close: () => { closed = true; } };
  globalThis.document = Object.assign(new Element(), {
    body: { dataset: { surface: 'panel' } },
    querySelector: selector => els[selector.slice(1)] ?? null,
    createElement: () => new Element(),
    createElementNS: () => new Element(),
    createTextNode: text => text,
  });
  globalThis.fetch = async address => {
    if (!running) throw TypeError('fetch failed');
    const url = new URL(address);
    if (url.pathname === '/health') return json({ orbit: true });
    if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true, grok: false, gemini: false, copilot: false }, defaultApp: 'chatgpt', insertDraft: true });
    if (url.pathname !== '/search') return new Response('{}', { status: 404 });
    if (url.searchParams.get('limit')) return json({ matches: [], total: 0 });
    const type = url.searchParams.get('type');
    searches.push([type, url.searchParams.get('q')]);
    const item = type === 'project'
      ? { type, title: 'Apollo', provider: 'claude', url: 'https://claude.ai/project/a' }
      : { type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' };
    return json({ matches: [item], total: 1 });
  };
  globalThis.chrome = {
    storage: {
      local: {
        get: async keys => Object.fromEntries([keys].flat().map(key => [key, store[key]])),
        set: async data => { Object.assign(store, data); },
        remove: async key => { delete store[key]; },
      },
      session: { get: async () => ({}), remove: async () => {} },
      onChanged,
    },
    permissions: { contains: async () => true },
    tabs: { query: async () => [tab], create: () => {}, onActivated, onUpdated },
    runtime: { sendMessage: async data => { sent.push(data); return {}; } },
  };
  await import('../browser-extension/popup.js');
  await settle();
  const tabs = Object.fromEntries(els.tabs.children.map(button => [button.id, button]));
  const rowName = () => els.results.children[0]?.children[1].textContent;
  const key = (name, extra) => document.listeners.keydown({ key: name, target: els.find, preventDefault() {}, ...extra });

  assert.deepEqual(els.tabs.children.map(button => button.textContent), ['Voice', 'New chat', 'Find', 'Projects']);
  assert.equal(tabs['tab-find']['aria-selected'], 'true');
  assert.deepEqual(searches, [['all', '']]);
  assert.equal(rowName(), 'Budget');
  assert.equal(els['status-text'].textContent, 'Connected to Orbiter.');
  assert.equal(els.current.hidden, false);
  assert.equal(els.title.value, 'One');
  // No panel API in this browser, so there is no choice to offer.
  assert.equal(els['surface-choice'].hidden, undefined);

  tabs['tab-projects'].click();
  await settle();
  assert.deepEqual(searches.at(-1), ['project', '']);
  assert.equal(rowName(), 'Apollo');
  assert.equal(store.findCache.matches[0].title, 'Budget', 'projects must not replace the cached recent chats');

  tabs['tab-new'].click();
  assert.equal(els.find.value, '> ');
  assert.equal(els['new-view'].hidden, false);
  assert.equal(els['list-view'].hidden, true);
  els.find.value = '> outline a talk';
  els.find.listeners.input();
  key('Enter');
  await settle();
  const primed = sent.filter(message => message.type === 'prime');
  assert.equal(primed.length, 1);
  assert.equal(primed[0].provider, 'chatgpt');
  assert.equal(primed[0].prompt, 'outline a talk');

  // Deleting the mark is a search again.
  els.find.value = 'outline';
  els.find.listeners.input();
  assert.equal(tabs['tab-find']['aria-selected'], 'true');
  key('Escape');
  key('Escape');
  assert.equal(els.find.value, '');
  assert.equal(closed, false, 'Escape must not close a docked panel');
  // A bare prompt has no chat to go to, so it is a new one.
  els.find.value = '> hi';
  els.find.listeners.input();
  assert.equal(tabs['tab-new']['aria-selected'], 'true');

  tabs['tab-voice'].click();
  assert.equal(els['voice-view'].hidden, false);
  assert.equal(els.compose.hidden, true);
  key('Escape', { target: els['voice-text'] });
  assert.equal(els.find.value, '> hi', 'keys on Voice must not reach the hidden field');

  // The person renames the chat, then the site changes its own title, then they change tab.
  els.title.value = 'Mine';
  tab = { ...tab, title: 'One, renamed by the site' };
  onUpdated.fire(1, { title: tab.title }, { active: true });
  await settle();
  assert.equal(els.title.value, 'Mine');
  tab = { url: 'https://chatgpt.com/c/two', title: 'Two' };
  onActivated.fire({});
  await settle();
  assert.equal(els.title.value, 'Two');
  tab = {};
  onActivated.fire({});
  await settle();
  assert.equal(els.current.hidden, true);

  // An import that finishes reads the list again. Orbiter has quit by then, and the panel says so.
  running = false;
  onChanged.fire({ import: { oldValue: { running: true }, newValue: { running: false, added: 1, skipped: 0 } } }, 'local');
  await settle();
  assert.match(els['find-hint'].textContent, /isn't running/);
  assert.equal(els.retry.hidden, false);
  running = true;
  els.retry.click();
  await settle();
  assert.equal(els['status-text'].textContent, 'Connected to Orbiter.');
});
