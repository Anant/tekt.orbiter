import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { COMPOSERS, PROMPT_LIMIT, decidePrime, primeComposer, splitFindPrompt } from '../browser-extension/prime.js';
import { placePrime } from '../browser-extension/background/prime.js';

const prompt = 'how do the servos fail';

test('find splits on the first > and keeps a later one in the prompt', () => {
  assert.deepEqual(splitFindPrompt('robot arm'), { query: 'robot arm', prompt: '' });
  assert.deepEqual(splitFindPrompt('robot arm > how do the servos fail'), { query: 'robot arm', prompt: 'how do the servos fail' });
  assert.deepEqual(splitFindPrompt('budget > say a > b'), { query: 'budget', prompt: 'say a > b' });
  assert.deepEqual(splitFindPrompt('> hello'), { query: '', prompt: 'hello' });
  assert.deepEqual(splitFindPrompt('budget >   '), { query: 'budget', prompt: '' });
  assert.deepEqual(splitFindPrompt('robot > line one\nline two'), { query: 'robot', prompt: 'line one\nline two' });
});

test('a wrong selector reports and does not touch anything else', async () => {
  const asked = [];
  const doc = {
    querySelectorAll(selector) {
      asked.push(selector);
      if (selector !== '#not-a-composer') throw new Error(`guessed ${selector}`);
      return [];
    },
    getElementById() { throw new Error('looked elsewhere'); },
    querySelector() { throw new Error('looked elsewhere'); },
    execCommand() { throw new Error('typed anyway'); },
  };
  const result = await primeComposer(doc, { selector: '#not-a-composer', text: prompt, waitMs: 0 });
  assert.equal(result.ok, false);
  assert.equal(result.code, 'missing');
  assert.equal(result.submitted, false);
  assert.equal(result.wrote, false);
  assert.deepEqual(asked, ['#not-a-composer']);
  assert.equal(result.report.includes(prompt), false);
  assert.match(result.report, /not found/);
  assert.match(result.report, /Nothing was sent/);
});

test('a composer that already has a draft is left alone', async () => {
  let wrote = false;
  let focused = false;
  const node = {
    isContentEditable: true,
    textContent: 'keep this draft',
    focus() { focused = true; },
  };
  const doc = {
    querySelectorAll() { return [node]; },
    execCommand() { wrote = true; return true; },
  };
  const result = await primeComposer(doc, { selector: COMPOSERS.claude, text: prompt, waitMs: 0 });
  assert.equal(result.code, 'draft');
  assert.equal(result.submitted, false);
  assert.equal(result.wrote, false);
  assert.equal(wrote, false);
  assert.equal(focused, false);
  assert.equal(node.textContent, 'keep this draft');
  assert.equal(result.report.includes(prompt), false);
  assert.match(result.report, /draft/);
});

test('an empty contenteditable is typed with insertText and never submitted', async () => {
  const events = [];
  const node = {
    isContentEditable: true,
    textContent: '\u200b',
    focus() {},
    dispatchEvent(event) { events.push(event.type); return true; },
  };
  const doc = {
    querySelectorAll() { return [node]; },
    execCommand(command) {
      assert.equal(command, 'insertText');
      return true;
    },
  };
  const result = await primeComposer(doc, { selector: '#prompt-textarea', text: prompt, waitMs: 0 });
  assert.equal(result.code, 'typed');
  assert.equal(result.submitted, false);
  assert.deepEqual(events, []);
  assert.equal(primeComposer.toString().includes('.click'), false);
  assert.equal(primeComposer.toString().includes('KeyboardEvent'), false);
  assert.equal(primeComposer.toString().includes('requestSubmit'), false);
});

test('a textarea with text stops, and an empty one takes an input event', async () => {
  const occupied = { isContentEditable: false, value: 'already' };
  const occupiedDoc = { querySelectorAll: () => [occupied], execCommand() { throw new Error('wrote'); } };
  const stopped = await primeComposer(occupiedDoc, { selector: 'textarea', text: prompt, waitMs: 0 });
  assert.equal(stopped.code, 'draft');
  assert.equal(occupied.value, 'already');

  const events = [];
  const empty = {
    isContentEditable: false,
    value: '',
    dispatchEvent(event) {
      events.push(event.type);
      if (event.type === 'keydown' || event.key === 'Enter') throw new Error('submitted');
      return true;
    },
  };
  const result = await primeComposer({ querySelectorAll: () => [empty] }, { selector: 'textarea', text: prompt, waitMs: 0 });
  assert.equal(result.code, 'typed');
  assert.equal(result.submitted, false);
  assert.equal(empty.value, prompt);
  assert.deepEqual(events, ['input']);
});

test('two composers is a stop, and a composer that rejects the text is a report', async () => {
  const nodes = [{ isContentEditable: true, textContent: '' }, { isContentEditable: true, textContent: '' }];
  const ambiguous = await primeComposer({ querySelectorAll: () => nodes, execCommand() { throw new Error('wrote'); } }, { selector: COMPOSERS.grok, text: prompt, waitMs: 0 });
  assert.equal(ambiguous.code, 'ambiguous');
  assert.equal(ambiguous.wrote, false);

  const node = { isContentEditable: true, textContent: '', focus() {}, dispatchEvent: undefined };
  const unusable = await primeComposer({ querySelectorAll: () => [node] }, { selector: COMPOSERS.gemini, text: prompt, waitMs: 0 });
  assert.equal(unusable.code, 'unusable');
  assert.equal(unusable.submitted, false);
  assert.equal(node.textContent, '');
});

test('new chats use ?q= only where that does not send, and say so otherwise', () => {
  const claude = decidePrime({ provider: 'claude', url: 'https://claude.ai/new', prompt, surface: 'desktop' });
  assert.equal(claude.mode, 'prefill');
  assert.equal(claude.url, `https://claude.ai/new?q=${encodeURIComponent(prompt).replace(/%20/g, '+')}`);
  assert.equal(new URL(claude.url).searchParams.get('q'), prompt);
  assert.match(claude.report, /ignored/);
  assert.match(claude.report, /Nothing was sent/);

  const chatgpt = decidePrime({ provider: 'chatgpt', url: 'https://chatgpt.com/', prompt, insertEnabled: false, surface: 'desktop' });
  assert.equal(chatgpt.mode, 'refused');
  assert.equal(new URL(chatgpt.url).searchParams.get('q'), null);
  assert.match(chatgpt.report, /signed out/);
  const chatgptTyped = decidePrime({ provider: 'chatgpt', url: 'https://chatgpt.com/', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(chatgptTyped.mode, 'insert');
  assert.equal(new URL(chatgptTyped.url).searchParams.get('q'), null);

  const thread = decidePrime({ provider: 'chatgpt', url: 'https://chatgpt.com/c/abc', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(thread.mode, 'insert');
  assert.equal(new URL(thread.url).searchParams.get('q'), null);
  assert.equal(thread.selector, COMPOSERS.chatgpt);

  for (const [provider, url, pattern] of [
    ['grok', 'https://grok.com/', /sends a prompt/],
    ['gemini', 'https://gemini.google.com/app', /ignores/],
    ['copilot', 'https://copilot.com/', /does not take a prompt/],
  ]) {
    const decision = decidePrime({ provider, url, prompt, insertEnabled: false, surface: 'desktop' });
    assert.equal(decision.mode, 'refused', provider);
    assert.equal(new URL(decision.url).searchParams.get('q'), null);
    assert.match(decision.report, pattern);
    assert.match(decision.report, /Nothing was sent/);
  }

  const grokTyped = decidePrime({ provider: 'grok', url: 'https://grok.com/', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(grokTyped.mode, 'insert');
  assert.equal(new URL(grokTyped.url).searchParams.get('q'), null);
  assert.equal(grokTyped.selector, COMPOSERS.grok);
});

test('in-thread typing is off by default, and the desktop does not type', () => {
  const off = decidePrime({ provider: 'claude', url: 'https://claude.ai/chat/abc', prompt, surface: 'desktop' });
  assert.equal(off.mode, 'skipped');
  assert.equal(off.open, true);
  assert.match(off.report, /off/);
  assert.equal(off.url, 'https://claude.ai/chat/abc');

  const on = decidePrime({ provider: 'claude', url: 'https://claude.ai/chat/abc', prompt, insertEnabled: true, surface: 'desktop' });
  assert.equal(on.mode, 'handoff');
  assert.equal(on.open, true);
  assert.equal(on.submitted, false);
  assert.equal(on.url, 'https://claude.ai/chat/abc');

  const link = decidePrime({ provider: 'claude', url: 'https://claude.ai/chat/abc', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(link.mode, 'insert');
  assert.equal(link.selector, COMPOSERS.claude);

  const copilot = decidePrime({ provider: 'copilot', url: 'https://copilot.microsoft.com/chats/abc', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(copilot.mode, 'unsupported');
  assert.match(copilot.report, /Copilot/);

  const codex = decidePrime({ provider: 'codex', url: 'https://chatgpt.com/codex', prompt, insertEnabled: true, surface: 'extension' });
  assert.equal(codex.mode, 'unsupported');
  assert.match(codex.report, /Codex/);

  const unknown = decidePrime({ provider: 'claude', url: 'https://claude.ai/chat/abc', prompt, insertEnabled: true, surface: 'extension', settingsKnown: false });
  assert.equal(unknown.mode, 'skipped');
  assert.match(unknown.report, /has not read Settings/);
});

test('a prompt past the limit is not shortened and not opened', () => {
  const text = 'x'.repeat(PROMPT_LIMIT + 1);
  const decision = decidePrime({ provider: 'claude', url: 'https://claude.ai/new', prompt: text });
  assert.equal(decision.mode, 'stop');
  assert.equal(decision.open, false);
  assert.match(decision.report, /does not shorten/);
});

function browser(scriptResult, tabs = []) {
  const created = [];
  const scripts = [];
  let updated = false;
  return {
    created,
    scripts,
    api: {
      tabs: {
        create: async options => {
          created.push(options);
          return { id: 4, url: options.url, status: 'complete' };
        },
        query: async () => tabs,
        get: async id => ({ id, status: 'complete', url: created[0]?.url }),
        update: async () => { updated = true; },
      },
      scripting: {
        executeScript: async options => {
          scripts.push(options);
          const selector = options.args?.[0]?.selector;
          const allowed = new Set([...Object.values(COMPOSERS), '#not-a-composer']);
          if (!allowed.has(selector)) throw new Error(`guessed ${selector}`);
          if (options.func !== primeComposer) throw new Error('the injected function is not primeComposer');
          if (String(options.func).includes('new Function')) throw new Error('the injected function compiles code');
          return [{ result: scriptResult }];
        },
      },
      wasActivated: () => updated,
    },
  };
}

test('a missing composer is reported once and the tab stays inactive', async () => {
  const fake = browser({ ok: false, code: 'missing', submitted: false, report: 'The composer was not found, so nothing was typed. Nothing was sent.' });
  const result = await placePrime(fake.api, {
    provider: 'claude',
    url: 'https://claude.ai/chat/abc',
    prompt,
    insertEnabled: true,
    settingsKnown: true,
  });
  assert.equal(result.code, 'missing');
  assert.equal(result.submitted, false);
  assert.equal(fake.scripts.length, 1);
  assert.equal(fake.scripts[0].args[0].selector, COMPOSERS.claude);
  assert.equal(fake.scripts[0].func, primeComposer);
  assert.deepEqual(fake.created, [{ url: 'https://claude.ai/chat/abc', active: false }]);
  assert.equal(fake.api.wasActivated(), false);
  assert.equal(result.report.includes(prompt), false);
});

test('an existing draft stops the extension, and an open tab is not focused', async () => {
  const open = [{ id: 9, url: 'https://claude.ai/chat/abc', discarded: false }];
  const fake = browser({ ok: false, code: 'draft', submitted: false, report: 'The composer already has a draft, so it was left as it is. Nothing was sent.' }, open);
  const result = await placePrime(fake.api, {
    provider: 'claude',
    url: 'https://claude.ai/chat/abc?open=1',
    prompt,
    insertEnabled: true,
    settingsKnown: true,
  });
  assert.equal(result.code, 'draft');
  assert.equal(fake.created.length, 0);
  assert.equal(fake.scripts.length, 1);
  assert.equal(fake.scripts[0].target.tabId, 9);
  assert.equal(fake.api.wasActivated(), false);
  assert.match(result.report, /draft/);
});

test('Claude new chats are prefilled in a background tab and not typed twice', async () => {
  const fake = browser({ ok: true, code: 'typed', submitted: false, report: 'should not run' });
  const result = await placePrime(fake.api, {
    provider: 'claude',
    url: 'https://claude.ai/new',
    prompt,
    insertEnabled: true,
    settingsKnown: true,
  });
  assert.equal(result.mode, 'prefill');
  assert.equal(fake.scripts.length, 0);
  assert.equal(fake.created.length, 1);
  assert.equal(fake.created[0].active, false);
  assert.equal(new URL(fake.created[0].url).searchParams.get('q'), prompt);
  assert.equal(fake.api.wasActivated(), false);
});

test('the page function runs without compiling source, and ChatGPT gets no q', async () => {
  const worker = readFileSync(new URL('../browser-extension/background/prime.js', import.meta.url), 'utf8');
  assert.equal(/new Function\s*\(/.test(worker), false);
  const previous = globalThis.document;
  globalThis.document = { querySelectorAll: () => [] };
  try {
    const typed = await primeComposer({ selector: '#not-a-composer', text: prompt, waitMs: 0 });
    assert.equal(typed.code, 'missing');
    assert.equal(typed.submitted, false);
  } finally {
    if (previous === undefined) delete globalThis.document;
    else globalThis.document = previous;
  }
  const fake = browser({ ok: true, code: 'typed', submitted: false, report: 'The prompt is in the composer. Nothing was sent.' });
  const result = await placePrime(fake.api, {
    provider: 'chatgpt',
    url: 'https://chatgpt.com/',
    prompt,
    insertEnabled: true,
    settingsKnown: true,
  });
  assert.equal(result.mode, 'insert');
  assert.equal(new URL(fake.created[0].url).searchParams.get('q'), null);
  assert.equal(fake.scripts[0].func, primeComposer);
  assert.equal(fake.created[0].active, false);
});

test('Grok never receives ?q=, and a refused new chat opens without it', async () => {
  const fake = browser(null);
  const result = await placePrime(fake.api, {
    provider: 'grok',
    url: 'https://grok.com/',
    prompt,
    insertEnabled: false,
    settingsKnown: true,
  });
  assert.equal(result.mode, 'refused');
  assert.equal(new URL(fake.created[0].url).searchParams.get('q'), null);
  assert.equal(fake.created[0].active, false);
  assert.equal(fake.scripts.length, 0);
  assert.match(result.report, /sends a prompt/);
});

test('bare prompts preserve multiline comparisons without contributing a search query', () => {
  assert.deepEqual(splitFindPrompt('  >  compare a > b\nthen b > c '), {
    query: '', prompt: 'compare a > b\nthen b > c',
  });
});
