import { readSource } from './_source.mjs';

// Runs popup.js on panel.html or popup.html with a stand-in browser and desktop. The module keeps
// its state for the life of the process, so each test file loads one page.
export class Element {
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
  click() { return this.listeners.click({ currentTarget: this }); }
  scrollIntoView() {}
  focus() {}
}

function event() {
  const listeners = [];
  return { addListener: fn => listeners.push(fn), fire: (...args) => listeners.forEach(fn => fn(...args)) };
}

export const settle = async () => { for (let i = 0; i < 40; i++) await new Promise(resolve => setImmediate(resolve)); };
export const json = (data, status = 200) => new Response(JSON.stringify(data), { status, headers: { 'Content-Type': 'application/json' } });

function area(name, data, onChanged) {
  return {
    get: async keys => structuredClone(Object.fromEntries([keys].flat().filter(key => key in data).map(key => [key, data[key]]))),
    set: async patch => {
      const changes = Object.fromEntries(Object.entries(patch).map(([key, newValue]) => [key, { oldValue: data[key], newValue }]));
      Object.assign(data, structuredClone(patch));
      onChanged.fire(changes, name);
    },
    remove: async key => {
      const oldValue = data[key];
      delete data[key];
      onChanged.fire({ [key]: { oldValue } }, name);
    },
  };
}

/** `desktop(url, options)` answers every loopback request. `extra` adds to the browser API. */
export async function loadPage(page, { store, session = {}, desktop, tab = {}, extra = {} }) {
  const html = readSource(new URL(`../browser-extension/${page}`, import.meta.url));
  const els = Object.fromEntries([...html.matchAll(/id="([^"]+)"/g)].map(([, id]) => [id, new Element()]));
  els.options.hidden = true;
  const onActivated = event(), onUpdated = event(), onChanged = event();
  const world = { els, store, session, tab, sent: [], closed: false, onActivated, onUpdated, onChanged };
  globalThis.window = { close: () => { world.closed = true; } };
  globalThis.document = Object.assign(new Element(), {
    body: { dataset: page === 'panel.html' ? { surface: 'panel' } : {} },
    querySelector: selector => els[selector.slice(1)] ?? null,
    createElement: () => new Element(),
    createElementNS: () => new Element(),
    createTextNode: text => text,
  });
  globalThis.fetch = async (address, options) => desktop(new URL(address), options);
  globalThis.chrome = {
    storage: { local: area('local', store, onChanged), session: area('session', session, onChanged), onChanged },
    permissions: { contains: async () => true },
    tabs: { query: async () => [world.tab], create() {}, getCurrent: async () => undefined, onActivated, onUpdated },
    windows: { getCurrent: async () => ({ id: 1 }) },
    runtime: { onMessage: event(), sendMessage: async data => { world.sent.push(data); return {}; } },
    ...extra,
  };
  world.key = (key, more) => document.listeners.keydown({ key, target: els.find, preventDefault() {}, ...more });
  world.type = text => { els.find.value = text; els.find.listeners.input(); };
  world.titles = () => els.results.children.map(row => row.children[1].textContent);
  world.chips = () => els['find-tools'].children.map(button => button.children.at(-1));
  await import('../browser-extension/popup.js');
  await settle();
  world.tabs = Object.fromEntries((els.tabs?.children ?? []).map(button => [button.id.slice(4), button]));
  return world;
}
