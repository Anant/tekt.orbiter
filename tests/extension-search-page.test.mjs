import test from 'node:test';
import assert from 'node:assert/strict';
import { setImmediate as settle } from 'node:timers/promises';

// Exercise the actual page listeners and orbit.js against an in-memory extension.
class Element extends EventTarget {
  constructor(tag) { super(); this.tag = tag; }
  children = [];
  classList = { toggle() {}, remove() {}, add() {} };
  setAttribute() {}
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
globalThis.document = {
  getElementById: id => nodes[id] ??= new Element(id),
  createElement: tag => new Element(tag),
  createElementNS: (_, tag) => new Element(tag),
};
const raw = 'c++ > a & b\nnext';
globalThis.location = new URL('chrome-extension://id/search.html?' + new URLSearchParams({ q: raw }));
globalThis.history = { replaceState(_, __, url) { globalThis.location = url; } };
const messages = [];
globalThis.chrome = {
  storage: { local: { get: async () => ({ token: 'paired', port: 41479 }), set() {}, remove() {} } },
  runtime: { sendMessage(message) { messages.push(message); return { report: 'Placed' }; } },
};
const matches = ['Z', 'A'].map(id => ({
  provider: 'claude', title: id + ' C++', tags: ['code'], url: 'https://claude.ai/chat/' + id,
}));
let offline = false;
const searches = [];
globalThis.fetch = async (url, options) => {
  if (offline) throw Error('offline');
  const { pathname, searchParams } = new URL(url);
  let data = { orbit: true };
  if (pathname === '/search') {
    searches.push({ searchParams, auth: options.headers.Authorization });
    data = { matches, total: 999 };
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
  assert.equal(location.searchParams.get('q'), null);
  assert.equal(searches[0].auth, 'Bearer paired');
  assert.equal(searches[0].searchParams.get('q'), 'c++');
  assert.equal(count.textContent, 'Showing 2 results');
  assert.deepEqual(results.children.map(row => row.querySelector('a').href), matches.map(m => m.url));
  assert.equal(results.querySelector('mark').textContent, 'C++');
  assert.ok(results.querySelector('p').children.join('').includes(matches[0].url));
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
  assert.equal(results.querySelector('button'), undefined);
  key('ArrowUp');
  key('Enter');
  assert.equal(results.querySelector('a').clicked, true);
  key('Escape');
  assert.equal(query.value, '');
  assert.equal(location.searchParams.get('q'), null);
  assert.equal(results.children.length, 0);
});

test('offline state offers a retry and clears on recovery', async () => {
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
