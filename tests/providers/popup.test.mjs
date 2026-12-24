import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// "Save current tab" runs in the popup's own module, so it is loaded here once per tab.
const html = readFileSync(new URL('../../browser-extension/popup.html', import.meta.url), 'utf8');
const ids = [...html.matchAll(/id="([^"]+)"/g)].map(([, id]) => id);
const settle = () => new Promise(resolve => setImmediate(resolve));
let tab, writes;

function element() {
  const listeners = {};
  return {
    dataset: {}, style: {}, value: '', listeners,
    classList: { add() {}, remove() {}, toggle() {} },
    addEventListener: (type, fn) => { listeners[type] = fn; },
    removeAttribute() {}, setAttribute() {}, append() {}, replaceChildren() {}, focus() {},
  };
}

globalThis.window = { close() {} };
globalThis.chrome = {
  storage: { local: { get: async () => ({}), set: async data => { writes.push(data); } } },
  permissions: { contains: async () => false },
  tabs: { query: async () => [tab] },
  runtime: {},
};

async function savedFrom(url) {
  tab = { url, title: 'Copilot tab' };
  writes = [];
  const els = Object.fromEntries(ids.map(id => [id, element()]));
  els.current.hidden = true;
  globalThis.document = {
    ...element(),
    querySelector: selector => els[selector.slice(1)],
    createElement: element, createElementNS: element, createTextNode: text => text,
  };
  await import(`../../browser-extension/popup.js?tab=${encodeURIComponent(url)}`);
  await settle();
  if (els.current.hidden) return null;
  // Orbiter is not running here, so a save is queued as it would be sent.
  await els.save.listeners.click();
  const [item] = writes.find(data => data.queue).queue;
  return { service: els.service.textContent, provider: item.provider, url: item.url };
}

test('Save current tab recognises a conversation on every Copilot host', async () => {
  for (const [url, saved] of [
    ['https://copilot.com/chat/conversation/abc-1/?ref=x', 'https://copilot.com/chat/conversation/abc-1'],
    ['https://m365.cloud.microsoft/chat/conversation/abc-1', 'https://m365.cloud.microsoft/chat/conversation/abc-1'],
    ['https://copilot.microsoft.com/chats/abc_1', 'https://copilot.microsoft.com/chats/abc_1'],
  ]) {
    assert.deepEqual(await savedFrom(url), { service: 'Copilot', provider: 'copilot', url: saved });
  }
});

test('a Copilot page that is not one conversation, or not Copilot, is not offered', async () => {
  for (const url of ['https://copilot.com/home', 'https://m365.cloud.microsoft/chat/', 'http://copilot.com/chat/conversation/abc', 'https://copilot.com.evil.example/chat/conversation/abc']) {
    assert.equal(await savedFrom(url), null, url);
  }
});
