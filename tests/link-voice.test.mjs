import test from 'node:test';
import assert from 'node:assert/strict';
import { client, execute, insertActive, poll, trustedPopup } from '../browser-extension/background/voice.js';

const url = 'https://chatgpt.com/c/abc';
const receipt = { version: 1, command_id: 42, session_id: 42 };
const grant = { port: 41479, bearer: 'voice-only' };
const wire = payload => ({ ...receipt, payload, submit: false, expires_in_ms: 9500 });
const snapshot = command => ({ version: 1, commands: [command] });

function fixture() {
  const actions = [];
  const record = name => async (...args) => { actions.push([name, ...args]); };
  const browser = {
    tabs: {
      query: async () => [{ id: 1, windowId: 2, url }],
      create: record('create'), update: record('activate'),
    },
    windows: { update: record('focus') },
    runtime: { getURL: path => 'chrome-extension://paired/' + path },
    scripting: { executeScript: async options => {
      actions.push(['inject', options]);
      return [{ result: true }];
    } },
  };
  const pending = new Map([[7, { id: 1, url, text: 'private' }]]);
  return { actions, run: (payload, deadline) => execute(browser, payload, pending, deadline) };
}

for (const payload of [
  { kind: 'open_item', url }, { kind: 'focus_item', url },
  { kind: 'show_results', ids: ['a', '<b>'] }, { kind: 'insert_text', ref_id: 7 },
]) {
  test('claim before ' + payload.kind + ' and acknowledge once', async () => {
    const { actions, run } = fixture();
    const command = wire(payload);
    const posts = [];
    await poll(async (path, body) => {
      if (path === '/commands') return snapshot(command);
      posts.push([path, body]);
      if (path === '/commands/claim') {
        assert.deepEqual(actions, []);
        return command;
      }
    }, run);
    assert.deepEqual(posts, [['/commands/claim', receipt], ['/commands/result', { ...receipt, ok: true }]]);
    switch (payload.kind) {
      case 'open_item': assert.deepEqual(actions, [['create', { url }]]); break;
      case 'focus_item': assert.deepEqual(actions, [['activate', 1, { active: true }], ['focus', 2, { focused: true }]]); break;
      case 'show_results': assert.equal(decodeURIComponent(actions[0][1].url), 'chrome-extension://paired/voice.html#["a","<b>"]'); break;
      case 'insert_text':
        assert.equal(actions[0][1].func, insertActive);
        assert.equal(actions[0][1].args[1], 'private');
        assert.equal(await run(payload, Infinity), false);
        assert.equal(actions.length, 1);
    }
  });

  test('worker wakes late for ' + payload.kind + ' and 410 suppresses all browser actions', async () => {
    const { actions, run } = fixture();
    let desktop = 0;
    const posts = [];
    const request = client(grant, async (address, options) => {
      assert.equal(options.headers.Authorization, 'Bearer voice-only');
      assert.equal(options.redirect, 'error');
      assert.equal(new URL(address).origin, 'http://127.0.0.1:41479');
      if (options.method === 'GET') {
        const stale = snapshot(wire(payload));
        // Desktop wins during delivery for safe launches. Other commands expire.
        if (['open_item', 'focus_item'].includes(payload.kind)) desktop++;
        return Response.json(stale);
      }
      posts.push(new URL(address).pathname);
      return new Response(null, { status: 410 });
    });
    await poll(request, run);
    assert.deepEqual(posts, ['/voice/commands/claim']);
    assert.deepEqual(actions, []);
    assert.equal(desktop, payload.url ? 1 : 0);
  });
}

test('lost claim, mismatched receipt, stale reply and unsafe origins fail closed', async () => {
  const { run, actions } = fixture();
  const command = wire({ kind: 'open_item', url });
  for (const patch of [{ command_id: 43 }, { expires_in_ms: 0 }, { submit: true },
    { payload: { kind: 'open_item', url: 'https://chatgpt.com.evil.test/' } }]) {
    await poll(async path => path === '/commands' ? snapshot(command) : { ...command, ...patch }, run);
  }
  let attempts = 0;
  await assert.rejects(poll(async path => {
    if (path === '/commands') return snapshot(command);
    attempts++;
    throw Error('lost');
  }, run), /lost/);
  assert.equal(attempts, 1);
  assert.deepEqual(actions, []);
});

test('insertion replaces the selection and only emits input, even with a newline', () => {
  const events = [];
  globalThis.location = { href: url };
  globalThis.InputEvent = class { constructor(type) { this.type = type; } };
  globalThis.document = { activeElement: {
    selectionStart: 1, selectionEnd: 3, matches: () => true,
    setRangeText: (...args) => events.push(args),
    dispatchEvent: event => events.push(event.type),
    form: { submit: () => assert.fail('submitted') },
  } };
  assert.equal(insertActive(url, 'hello\n', Infinity), true);
  assert.deepEqual(events, [['hello\n', 1, 3, 'end'], 'input']);
});

test('voice requests require both the extension identity and its own popup', () => {
  const runtime = { id: 'paired', getURL: path => 'chrome-extension://paired/' + path };
  const sender = { id: runtime.id, url: runtime.getURL('popup.html') };
  assert.equal(trustedPopup(runtime, sender), true);
  assert.equal(trustedPopup(runtime, { ...sender, id: 'other' }), false);
  assert.equal(trustedPopup(runtime, { ...sender, url: 'https://chatgpt.com/' }), false);
});

test('a lost result cannot cause a second insertion on the next snapshot', async () => {
  const { actions, run } = fixture();
  const command = wire({ kind: 'insert_text', ref_id: 7 });
  let claimed = false;
  async function request(path) {
    if (path === '/commands') return claimed ? { version: 1, commands: [] } : snapshot(command);
    if (path === '/commands/claim') {
      claimed = true;
      return command;
    }
    throw Error('result lost');
  }
  await assert.rejects(poll(request, run), /result lost/);
  await poll(request, run);
  assert.equal(actions.length, 1);
});
