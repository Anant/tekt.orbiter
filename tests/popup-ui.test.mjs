import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// Exercise the popup's actual handlers with a cached list and no live desktop.
class Element {
  children = [];
  dataset = {};
  value = '';
  listeners = {};
  classList = {
    add: name => { this[name] = true; },
    remove: name => { this[name] = false; },
    toggle: (name, on) => { this[name] = on; },
  };
  removeAttribute(key) { delete this[key]; }
  setAttribute(key, value) { this[key] = value; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  click() { this.listeners.click({ currentTarget: this }); }
  scrollIntoView() {}
  focus() {}
}

test('cached results, tray, keyboard selection and safe prompt routing', async () => {
  const html = readFileSync(new URL('../browser-extension/popup.html', import.meta.url), 'utf8');
  const els = Object.fromEntries([...html.matchAll(/id="([^"]+)"/g)].map(([, id]) => [id, new Element()]));
  const matches = ['a', 'b'].map(id => ({ provider: 'claude', title: id, url: 'https://claude.ai/chat/' + id }));
  const tabs = [], messages = [], writes = [];
  let closed = false;
  globalThis.window = { close: () => { closed = true; } };
  globalThis.document = Object.assign(new Element(), {
    querySelector: selector => els[selector.slice(1)],
    createElement: () => new Element(),
    createElementNS: () => new Element(),
    createTextNode: text => text,
  });
  let finishPermissions;
  const permissions = new Promise(resolve => { finishPermissions = resolve; });
  globalThis.chrome = {
    storage: { local: { get: async () => ({ findCache: { matches } }), set: data => writes.push(data) } },
    permissions: { contains: () => permissions },
    tabs: { query: async () => [{ url: 'about:blank' }], create: tab => tabs.push(tab) },
    runtime: { sendMessage: async data => messages.push(data) },
  };
  await import('../browser-extension/popup.js');
  await new Promise(resolve => setImmediate(resolve));
  const key = (key, extra) => document.listeners.keydown({ key, target: els.find, preventDefault() {}, ...extra });
  assert.equal(els.current.hidden ?? true, true);
  assert.equal(els.launch.hidden, true);
  assert.equal(els['new-chat'].disabled, true);
  assert.equal(els.toggle.disabled, true);
  assert.equal(els.launch.children.length, 0);
  finishPermissions(false);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(els['new-chat'].disabled, false);
  key('Enter');
  assert.equal(tabs[0].url, matches[0].url);
  key('ArrowDown');
  key('ArrowDown');
  assert.equal(els.find['aria-activedescendant'], 'result-1');
  assert.equal(els.results.children[0]['aria-selected'], 'false');
  assert.equal(els.results.children[1]['aria-selected'], 'true');
  assert.equal(els.results.children[1].selected, true);
  els.find.value = '> explain x > y';
  els.find.listeners.input();
  assert.equal(els.search.primed, true);
  assert.equal(els.launch.hidden, false);
  key('Enter');
  assert.equal(messages[0].url, matches[1].url);
  assert.equal(messages[0].prompt, 'explain x > y');
  assert.equal(messages[0].type, 'prime');
  key('ArrowUp');
  key('Enter');
  assert.equal(messages[1].url, matches[0].url);
  key('Enter', { metaKey: true });
  assert.equal(messages[2].url, 'https://claude.ai/new');
  els.launch.children[1].click();
  assert.equal(messages[3].provider, 'chatgpt');
  assert.equal(tabs.length, 1);
  els.toggle.click();
  assert.deepEqual(writes, [{ trayOpen: false }]);
  els.find.value = 'budget > compare';
  key('Escape');
  assert.equal(els.find.value, 'budget');
  assert.equal(els.find['aria-activedescendant'], undefined);
  key('Escape');
  assert.equal(els.find.value, '');
  assert.equal(closed, false);
  key('Escape');
  assert.equal(closed, true);
});

test('the extension popup uses the larger width and body font', () => {
  const css = readFileSync(new URL('../browser-extension/popup.css', import.meta.url), 'utf8');
  assert.match(css, /width: 520px/);
  assert.match(css, /font: 14px/);
});
