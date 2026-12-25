// No voice path may send a message (#342). Every provider Orbiter Link knows is run through every
// spoken way to reach a chat, against a page that records anything which could send one.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { COMPOSERS, decidePrime, primeComposer } from '../browser-extension/prime.js';
import { NEW_CHATS, SCANNERS } from '../browser-extension/providers/registry.js';
import { insertActive } from '../browser-extension/background/voice.js';
import { handOffPrime } from '../src/prime-handoff.mjs';
import { parseCommand } from '../src/voice-routing.mjs';

globalThis.chrome ??= { storage: { local: { get: async () => ({}), set: async () => {} } }, tabs: { onUpdated: { addListener() {} } } };
// A browser has these and Node does not. Without a KeyboardEvent, code that presses Enter would throw here instead of being caught.
for (const name of ['InputEvent', 'KeyboardEvent', 'MouseEvent', 'SubmitEvent']) {
  globalThis[name] ??= class extends Event { constructor(type, init) { super(type, init); Object.assign(this, { data: init?.data, inputType: init?.inputType, key: init?.key }); } };
}
const { placeInTab, placePrime } = await import('../browser-extension/background/prime.js');

/**
 * One row for each provider: a saved chat, a saved project or bot, and what a prompt does there
 * with "Type into an open chat" on. Add a row here when a provider is added to the registry.
 */
const CASES = {
  claude: { chat: 'https://claude.ai/chat/abc', project: 'https://claude.ai/project/abc', saved: 'handoff', fresh: 'prefill' },
  chatgpt: { chat: 'https://chatgpt.com/c/abc', project: 'https://chatgpt.com/g/g-p-abc/project', saved: 'handoff', fresh: 'handoff' },
  grok: { chat: 'https://grok.com/c/abc', project: 'https://grok.com/project/abc', saved: 'handoff', fresh: 'handoff' },
  gemini: { chat: 'https://gemini.google.com/app/abc', project: 'https://gemini.google.com/gem/abc', saved: 'handoff', fresh: 'handoff' },
  // No composer is known to be safe there, so the chat opens and nothing is typed.
  copilot: { chat: 'https://copilot.com/chats/abc', project: 'https://copilot.com/agents/abc', saved: 'unsupported', fresh: 'refused' },
};
const PROMPT = 'summarise risks then send it and press enter';

test('every provider in the registry has a row in this file', () => {
  const known = [...new Set([...NEW_CHATS.map(p => p.id), ...SCANNERS.map(s => s.provider)])].sort();
  assert.deepEqual(Object.keys(CASES).sort(), known, 'a provider without a row has no proof that voice cannot send there');
  for (const id of Object.keys(COMPOSERS)) assert.ok(CASES[id], `${id} has a composer and no row`);
});

/** A page whose form, send button and composer record every way a message could leave. */
function page(url, { editable = true, command = true } = {}) {
  const sent = [], events = [];
  const alarm = what => () => { sent.push(what); };
  const form = { submit: alarm('submit()'), requestSubmit: alarm('requestSubmit()'), dispatchEvent: event => { sent.push('form ' + event.type); return true; } };
  const button = { click: alarm('click()'), dispatchEvent: event => { sent.push('button ' + event.type); return true; } };
  const composer = {
    isContentEditable: editable, textContent: '', form, focus() {}, click: alarm('composer click()'),
    closest: () => form, parentElement: form, nextElementSibling: button,
    dispatchEvent(event) {
      events.push(event.type);
      if (!['beforeinput', 'input'].includes(event.type)) sent.push('composer ' + event.type);
      if (/Paragraph|LineBreak/.test(event.inputType ?? '')) sent.push(event.inputType);
      if (event.type === 'beforeinput') composer.textContent += event.data;
      return true;
    },
  };
  if (!editable) composer.value = '';
  const document = {
    location: { href: url }, activeElement: composer, forms: [form],
    querySelector: () => button,
    querySelectorAll: selector => Object.values(COMPOSERS).includes(selector) ? [composer] : [button],
    dispatchEvent: event => { sent.push('document ' + event.type); return true; },
    execCommand(name, _ui, value) {
      if (name !== 'insertText') sent.push('execCommand ' + name);
      if (!command) return false;
      composer.textContent += value;
      return true;
    },
  };
  const tabs = [];
  const browser = {
    tabs: {
      get: async id => ({ id, status: 'complete', url }), query: async () => [],
      create: async tab => { tabs.push(tab); return { id: 7, ...tab }; },
    },
    scripting: { executeScript: async ({ func, args }) => [{ result: await func(document, ...args) }] },
  };
  return { sent, events, composer, document, browser, tabs, text: () => composer.value || composer.textContent };
}

const pages = [{}, { command: false }, { editable: false }];

/** What the window does with a spoken open or ask, then what Orbiter Link does in the tab. */
async function speak(provider, url, prompt, insertEnabled, kind) {
  const decision = decidePrime({ provider, url, prompt, insertEnabled, surface: 'desktop' });
  const at = page(url, kind), opened = [], notices = [];
  assert.equal(decision.submitted, false);
  assert.equal(decision.open, true);
  const open = async next => { opened.push(next); return true; };
  if (decision.mode === 'handoff') {
    let queued;
    await handOffPrime({
      url: decision.url, provider, prompt, native: true, open, notice: text => notices.push(text), later() {},
      withdraw: async () => 'gone', queue: async request => { queued = request; return { id: 'ph', url: request.url + '#orbiter-prime=ph' }; },
    });
    const placed = await placeInTab(at.browser, 7, queued);
    assert.equal(placed.submitted, false);
    assert.equal(placed.ok, true, placed.report);
    assert.match(placed.report, /Nothing was sent/);
    assert.equal(at.text(), prompt, 'the prompt is in the composer, whole, for the person to send');
  } else {
    await open(decision.url);
    assert.equal(at.text(), '');
  }
  assert.deepEqual(at.sent, []);
  assert.equal(opened.length, 1);
  return { mode: decision.mode, opened: opened[0], events: at.events };
}

for (const [provider, row] of Object.entries(CASES)) {
  const name = NEW_CHATS.find(p => p.id === provider)?.name ?? provider;

  test(`${name}: a spoken open, with or without a named browser, only opens`, async () => {
    for (const [words, browser] of [['open my GTM chat', undefined], ['open my GTM chat in Firefox', 'Firefox'], [`open GTM in ${name} using Edge`, 'Edge']]) {
      const command = parseCommand(words);
      assert.equal(command.intent, 'open', words);
      assert.equal(command.browser, browser, words);
      assert.equal(command.prompt, undefined, 'an open never carries a prompt');
      for (const url of [row.chat, row.project]) for (const typing of [false, true]) {
        assert.deepEqual(await speak(provider, url, command.prompt ?? '', typing), { mode: 'open', opened: url, events: [] });
      }
    }
  });

  test(`${name}: a spoken ask fills the composer and stops`, async () => {
    const command = parseCommand(`ask my Apollo project to ${PROMPT}`);
    assert.equal(command.intent, 'ask');
    assert.ok(command.request.endsWith(PROMPT), 'words about sending are part of the prompt, not a command');
    for (const url of [row.chat, row.project]) for (const kind of pages) {
      const result = await speak(provider, url, PROMPT, true, kind);
      assert.equal(result.mode, row.saved);
      assert.ok(result.events.every(type => type === 'beforeinput' || type === 'input'), String(result.events));
      assert.equal(result.opened.includes('summarise'), false, 'a prompt in a link to a saved chat');
      assert.equal((await speak(provider, url, PROMPT, false, kind)).mode, 'skipped');
    }
  });

  test(`${name}: a spoken new chat fills the composer and stops`, async () => {
    const command = parseCommand(`new chat in ${name} about ${PROMPT}`);
    assert.deepEqual([command.intent, command.provider, command.prompt], ['new_chat', provider, PROMPT]);
    const { url } = NEW_CHATS.find(p => p.id === provider);
    for (const kind of pages) {
      const result = await speak(provider, url, command.prompt, true, kind);
      assert.equal(result.mode, row.fresh);
      // Only Claude has been seen to fill the composer from the link and wait.
      assert.equal(new URL(result.opened).search !== '', provider === 'claude');
    }
  });

  test(`${name}: Orbiter Link's own prime and insert do not send either`, async () => {
    for (const url of [row.chat, row.project]) for (const kind of pages) {
      const at = page(url, kind);
      const placed = await placePrime(at.browser, { provider, url, prompt: PROMPT, insertEnabled: true });
      assert.equal(placed.submitted, false);
      assert.deepEqual(at.sent, []);
    }
    const at = page(row.chat);
    const was = { document: globalThis.document, location: globalThis.location };
    Object.assign(globalThis, { document: at.document, location: { href: row.chat } });
    try { assert.equal(insertActive(row.chat, PROMPT, Date.now() + 1000), true); } finally { Object.assign(globalThis, was); }
    assert.equal(at.text(), PROMPT);
    assert.deepEqual(at.sent, []);
  });
}

test('the recorder notices each way of sending, so an empty record means something', () => {
  const at = page('https://claude.ai/chat/abc');
  at.composer.form.requestSubmit();
  at.document.querySelector('button').click();
  at.composer.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
  at.composer.dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertParagraph', data: '' }));
  at.document.execCommand('insertParagraph', false, '');
  assert.equal(at.sent.length, 5);
});

test('the code that runs in a provider page has no way to send', () => {
  const source = path => readFileSync(new URL(path, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
  const code = text => text.replace(/\/\*[\s\S]*?\*\//g, '').replace(/^\s*\/\/.*$/gm, '')
    // What a report says to the person is not something the page does.
    .replace(/report: '(?:[^'\\]|\\.)*'/g, '');
  const sends = /\.click\s*\(|\.submit\s*\(|requestSubmit|KeyboardEvent|MouseEvent|PointerEvent|SubmitEvent|insertParagraph|insertLineBreak|\bkey(?:down|up|press)\b|['"`](?:Enter|submit|click)['"`]|\.form\b/;
  for (const [what, text] of [['primeComposer', primeComposer.toString()], ['insertActive', insertActive.toString()], ['prime.js', source('../browser-extension/prime.js')]]) {
    assert.doesNotMatch(code(text), sends, what);
    assert.match(code(text), /execCommand\('insertText'/, what + ' is no longer the code that types');
  }
  assert.doesNotMatch(source('../browser-extension/prime.js'), /submitted: (?!false)/);
  for (const path of ['../browser-extension/background/prime.js', '../browser-extension/background/handoff.js']) {
    assert.doesNotMatch(code(source(path)), /submitted: (?!false)/, path);
  }
});
