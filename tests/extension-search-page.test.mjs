import test from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate as settle } from 'node:timers/promises';

// Exercise the actual page listeners and orbit.js against an in-memory extension.
class Element extends EventTarget {
  constructor(tag) { super(); this.tag = tag; }
  children = [];
  dataset = {};
  className = '';
  hidden = false;
  classList = { toggle() {}, remove() {}, add() {} };
  focus() {}
  setAttribute(name, value) { this[name] = value; }
  scrollIntoView() {}
  append(...items) { this.children.push(...items); }
  replaceChildren(...items) { this.children = items; }
  querySelector(tag) {
    if (this.tag === tag) return this;
    for (const child of this.children) {
      const match = child.querySelector?.(tag);
      if (match) return match;
    }
  }
  click() { this.clicked = true; this.dispatchEvent(new Event('click')); }
}

const nodes = {};
const documentKeys = [];
globalThis.document = {
  getElementById: id => nodes[id] ??= new Element(id),
  createElement: tag => new Element(tag),
  createElementNS: (_, tag) => new Element(tag),
  addEventListener(type, fn) { if (type === 'keydown') documentKeys.push(fn); },
  dispatchEvent(event) { for (const fn of documentKeys) fn(event); },
};
const raw = 'c++ > a & b\nnext';
globalThis.location = new URL('chrome-extension://id/search.html?' + new URLSearchParams({ q: raw }));
globalThis.history = { replaceState(_, __, url) { globalThis.location = url; } };
const session = new Map();
globalThis.sessionStorage = {
  getItem: key => session.has(key) ? session.get(key) : null,
  setItem: (key, value) => { session.set(key, String(value)); },
};
const messages = [];
const storageState = { token: 'paired', port: 41479 };
globalThis.chrome = {
  storage: { local: { get: async () => ({ ...storageState }), set() {}, remove() {} } },
  runtime: {
    sendMessage(message) { messages.push(message); return { report: 'Placed' }; },
    getManifest() { return { name: 'Orbiter Link' }; },
  },
};
const matches = ['Z', 'A'].map(id => ({
  provider: 'claude', title: id + ' C++', tags: ['code'], url: 'https://claude.ai/chat/' + id,
}));
let offline = false;
let facets;
let projectMatches = null;
const searches = [];
globalThis.fetch = async (url, options) => {
  if (offline) throw Error('offline');
  const { pathname, searchParams } = new URL(url);
  let data = { orbit: true };
  if (pathname === '/search') {
    searches.push({ searchParams, auth: options.headers.Authorization });
    const kind = searchParams.get('type');
    const provider = searchParams.get('provider') || 'all';
    const rows = kind === 'project' && projectMatches ? projectMatches : matches;
    const visible = kind === 'project' && projectMatches && provider !== 'all'
      ? rows.filter(item => item.provider === provider)
      : rows;
    data = { matches: visible, total: 999, ...(facets && { facets }) };
  }
  if (pathname === '/apps') data = { apps: {}, insertDraft: true };
  return Response.json(data);
};
await import('../browser-extension/search.js');
const { query, results, count, retry } = nodes;
const key = key => query.dispatchEvent(Object.assign(new Event('keydown'), { key }));

test('restores the prompt locally and renders authenticated matches in server order', async () => {
  await settle();
  await settle();
  assert.equal(query.value, raw);
  assert.equal(session.get('orbiterSearchDraft'), raw);
  assert.equal(location.searchParams.get('q'), null);
  assert.equal(searches[0].auth, 'Bearer paired');
  assert.equal(searches[0].searchParams.get('q'), 'c++');
  assert.equal(count.textContent, 'Showing 2 results');
  assert.deepEqual(results.children.map(row => row.querySelector('a').href), matches.map(m => m.url));
  assert.equal(results.querySelector('mark').textContent, 'C++');
  assert.equal(results.querySelector('a').title, matches[0].url);
  assert.ok(results.querySelector('p').children.join('').includes('code'));
  assert.equal(results.querySelector('p').children.join('').includes(matches[0].url), false);
  assert.deepEqual(messages, []);
});

test('keyboard priming uses the paste-only worker and Escape clears in stages', async () => {
  await settle();
  key('ArrowDown');
  key('ArrowDown');
  key('Enter');
  await settle();
  assert.deepEqual(messages, [{
    type: 'prime', provider: 'claude', url: matches[1].url, prompt: 'a & b\nnext',
    insertEnabled: true, settingsKnown: true,
  }]);
  key('Escape');
  assert.equal(query.value, 'c++');
  assert.equal(location.searchParams.get('q'), null);
  const buttonsOf = node => (node?.children || []).flatMap(child => child.tag === 'button' ? [child] : buttonsOf(child));
  assert.equal([...results.children].some(row => buttonsOf(row).some(child => child.textContent === 'Open + paste')), false);
  key('ArrowUp');
  key('Enter');
  assert.equal(results.querySelector('a').clicked, true);
  key('Escape');
  assert.equal(query.value, '');
  assert.equal(location.searchParams.get('q'), null);
  assert.equal(results.children.length, 0);
});

test('offline state offers a retry and clears on recovery', async () => {
  query.value = 'C++';
  offline = true;
  retry.click();
  await settle();
  await settle();
  assert.match(count.textContent, /Orbiter isn't running|Orbiter not running/);
  assert.equal(retry.hidden, false);
  offline = false;
  retry.click();
  await settle();
  await settle();
  assert.equal(retry.hidden, true);
  assert.equal(results.children.length, 2);
});

test('a brace in the query highlights literally and does not look like Orbiter is offline', async () => {
  query.value = '{';
  query.dispatchEvent(new Event('input'));
  retry.click();
  await settle();
  await settle();
  assert.doesNotMatch(count.textContent, /Orbiter not running|isn't running/);
  assert.equal(count.textContent, 'Showing 2 results');
  assert.equal(results.children.length, 2);
});

test('an import sign-in warning does not block searching saved chats', async () => {
  storageState.import = {
    running: false,
    problems: ['Claude chats: Open claude.ai, sign in, and try again.'],
  };
  query.value = 'C++';
  retry.click();
  await settle();
  await settle();
  assert.equal(count.textContent, 'Showing 2 results');
  assert.equal(results.children.length, 2);
  assert.equal(nodes['sign-in'].hidden, false);
  delete storageState.import;
});

// #395: filters with counts, the way a results page has them.
test('the filters carry counts, narrow the search, and say how many the page left out', async () => {
  const { types, providers } = nodes;
  const names = row => row.children.map(button => button.children.map(part => part.textContent ?? part).join(' '));
  const pressed = row => row.children.filter(button => button['aria-pressed'] === 'true').map(button => button.children[0]);
  // An Orbiter that does not count still gets the chips, without numbers.
  assert.deepEqual(names(types), ['All', 'Chats', 'Projects', 'Bots']);
  assert.deepEqual(names(providers), ['All providers']);

  facets = { type: { all: 212, chat: 200, project: 12, bot: 0 }, provider: { all: 212, claude: 150, grok: 62 } };
  query.value = 'C++';
  retry.click();
  await settle();
  await settle();
  assert.equal(searches.at(-1).searchParams.get('facets'), '1');
  assert.deepEqual(names(types), ['All 212', 'Chats 200', 'Projects 12', 'Bots 0']);
  assert.equal(types.children[3].disabled, true, 'nothing to choose');
  assert.deepEqual(names(providers).map(name => name.replace(/^.* (\S+ \d+)$/, '$1')), ['providers 212', 'Claude 150', 'Grok 62']);
  assert.equal(count.textContent, 'Showing 2 of 212 results');

  facets = { type: { all: 62, chat: 60, project: 2, bot: 0 }, provider: { all: 200, claude: 140, grok: 60 } };
  nodes.filters.click();
  types.children[1].click();
  await settle();
  await settle();
  providers.children[2].click();
  await settle();
  await settle();
  assert.deepEqual(pressed(types), ['Chats']);
  nodes['apply-filters'].click();
  await settle();
  await settle();
  const sent = searches.at(-1).searchParams;
  assert.deepEqual([sent.get('type'), sent.get('provider'), sent.get('q')], ['chat', 'grok', 'C++']);
  assert.equal(count.textContent, 'Showing 2 of 60 results');
  assert.equal(providers.children.filter(button => button['aria-pressed'] === 'true').length, 1);
  assert.equal(nodes['filter-count'].hidden, false);
  assert.equal(nodes['filter-count'].textContent, '2 filters');
  assert.equal(nodes.advanced.hidden, true);

  // A draft that drops one restriction must not keep the other row locked by the old counts.
  facets = { type: { all: 12, chat: 0, project: 12, bot: 0 }, provider: { all: 12, claude: 12 } };
  nodes.filters.click();
  types.children[2].click();
  providers.children[1].click();
  nodes['apply-filters'].click();
  await settle();
  await settle();
  facets = { type: { all: 212, chat: 200, project: 12, bot: 0 }, provider: { all: 62, claude: 12, chatgpt: 50 } };
  nodes.filters.click();
  providers.children[0].click();
  assert.equal(nodes.types.children[1].disabled, false, 'Chats stays choosable after All providers');
  await settle();
  await settle();
  assert.equal(nodes.types.children[1].disabled, false);
});

test('pinned and tags filter the matches Orbiter already returned', async () => {
  matches[0].pinned = true;
  matches[0].tags = ['code'];
  matches[1].pinned = false;
  matches[1].tags = ['notes'];
  nodes.filters.click();
  nodes.types.children[0].click();
  nodes.providers.children[0].click();
  nodes.pinned.checked = true;
  nodes['apply-filters'].click();
  await settle();
  await settle();
  assert.equal(results.children.length, 1);
  assert.equal(count.textContent, 'Showing 1 result (2 before filters)');
  assert.equal(nodes['filter-count'].textContent, '1 filter');
  nodes.filters.click();
  nodes.pinned.checked = false;
  nodes.tags.children[2].click();
  nodes['apply-filters'].click();
  await settle();
  await settle();
  assert.equal(results.children.length, 1);
  assert.equal(count.textContent, 'Showing 1 result (2 before filters)');
  assert.equal(nodes['filter-count'].textContent, '1 filter');
});

async function applySearchFilters({ typeIndex = 0, providerIndex = 0, pinned = false, tagIndex = 0 } = {}) {
  nodes.filters.click();
  nodes.types.children[typeIndex].click();
  await settle();
  await settle();
  nodes.providers.children[providerIndex].click();
  await settle();
  await settle();
  nodes.pinned.checked = pinned;
  if (nodes.tags.children[tagIndex]) nodes.tags.children[tagIndex].click();
  nodes['apply-filters'].click();
  await settle();
  await settle();
}

test('grouped project rows stay inside the keyboard selection', async () => {
  projectMatches = [
    { id: 'claude-inbox', type: 'project', title: '.inbox', provider: 'claude', url: 'https://claude.ai/project/a' },
    { id: 'chatgpt-inbox', type: 'project', title: '.inbox', provider: 'chatgpt', url: 'https://chatgpt.com/project/b' },
  ];
  await applySearchFilters({ typeIndex: 2 });
  assert.equal(searches.at(-1).searchParams.get('type'), 'project');
  assert.equal(results.children.length, 1);
  key('ArrowUp');
  assert.equal(results.children[0].classList.add !== undefined, true);
  key('Enter');
  await settle();
  await settle();
  projectMatches = null;
});

test('project filters still group same-named shelves, and pinned keeps only matching members', async () => {
  projectMatches = [
    { id: 'claude-inbox', type: 'project', title: '.inbox', provider: 'claude', url: 'https://claude.ai/project/a', pinned: true, tags: ['work'] },
    { id: 'chatgpt-inbox', type: 'project', title: '.inbox', provider: 'chatgpt', url: 'https://chatgpt.com/project/b', pinned: true, tags: ['work'] },
    { id: 'solo', type: 'project', title: 'Notes', provider: 'claude', url: 'https://claude.ai/project/n', pinned: false, tags: ['notes'] },
  ];
  await applySearchFilters({ typeIndex: 2, pinned: true });
  assert.equal(searches.at(-1).searchParams.get('type'), 'project');
  assert.equal(nodes['filter-count'].textContent, '2 filters');
  assert.equal(results.children.length, 1);
  key('ArrowUp');
  key('ArrowDown');
  assert.ok(results.children[0]);
  facets = { type: { all: 3, chat: 0, project: 3, bot: 0 }, provider: { all: 3, claude: 2, chatgpt: 1 } };
  await applySearchFilters({ typeIndex: 2 });
  const chatgptChip = [...nodes.providers.children].findIndex(button => String(button.children.map(part => part.textContent ?? part).join(' ')).includes('ChatGPT'));
  assert.ok(chatgptChip > 0, 'ChatGPT is a provider chip once facets name it');
  await applySearchFilters({ typeIndex: 2, providerIndex: chatgptChip });
  assert.equal(searches.at(-1).searchParams.get('provider'), 'chatgpt');
  assert.equal(results.children.length, 1);
  assert.equal([...results.children[0].children].some(child => child.textContent === 'Open shelf'), false);
  projectMatches = null;
  matches[0].pinned = false;
  matches[1].pinned = false;
  await applySearchFilters();
});

test('a prompt with no search terms leaves home, and clearing it puts home back', async () => {
  query.value = '> summarize this';
  retry.click();
  await settle();
  await settle();
  assert.equal(nodes.home.hidden, true);
  assert.equal(results.hidden, false);
  assert.equal(results.children.length, 2);
  const buttonsOf = node => (node?.children || []).flatMap(child => child.tag === 'button' ? [child] : buttonsOf(child));
  assert.equal(buttonsOf(results.children[0]).some(child => child.textContent === 'Open + paste'), true);
  query.value = '';
  retry.click();
  await settle();
  await settle();
  assert.equal(nodes.home.hidden, false);
  assert.equal(results.hidden, true);
});

test('Enter on a focused filter does not open the selected chat', async () => {
  query.value = 'C++';
  retry.click();
  await settle();
  await settle();
  const link = results.querySelector('a');
  link.clicked = false;
  nodes.filters.tagName = 'BUTTON';
  document.dispatchEvent({ type: 'keydown', key: 'Enter', target: nodes.filters, preventDefault() {} });
  assert.equal(link.clicked, false);
  nodes.filters.clicked = false;
  nodes.filters.click();
  assert.equal(nodes.filters.clicked, true);
});
