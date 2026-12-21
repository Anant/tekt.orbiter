import test from 'node:test';
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { sendVoiceRequest } from '../browser-extension/open.js';
import { pairVoice, requestInsertion, client, execute, insertActive, poll, trustedPopup } from '../browser-extension/background/voice.js';

const url = 'https://chatgpt.com/c/abc';
const receipt = { version: 1, command_id: 42, session_id: 42 };
const grant = { port: 41479, bearer: 'voice-only', responseKey: 'a'.repeat(64) };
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
  const pending = new Map([[7, { id: 1, url, text: 'private', finish() {} }]]);
  return { browser, actions, run: (payload, deadline) => execute(browser, payload, pending, deadline) };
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
      assert.equal(options.method, 'POST');
      if (new URL(address).pathname === '/voice/commands') {
        const stale = snapshot(wire(payload));
        // Desktop wins during delivery for safe launches. Other commands expire.
        if (['open_item', 'focus_item'].includes(payload.kind)) desktop++;
        return signed(address, options, stale);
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

function signed(address, options, value, key = grant.responseKey) {
  const nonce = options.headers['X-Orbiter-Nonce'];
  const body = JSON.stringify(value);
  const proof = createHmac('sha256', key)
    .update([new URL(address).pathname, nonce, body].join('\n')).digest('base64');
  return new Response(body, { headers: { 'X-Orbiter-Proof': proof } });
}

test('Firefox pairing and polling use POST and keep the proof key out of requests', async () => {
  const paired = await pairVoice(grant.port, async (address, options) => {
    assert.equal(options.method, 'POST');
    assert.equal(new URL(address).searchParams.get('voice'), '1');
    return Response.json({ version: 1, token: 'index', voice_token: grant.bearer, response_key: grant.responseKey });
  });
  assert.deepEqual(paired.grant, grant);
  const { actions, run } = fixture();
  const command = wire({ kind: 'open_item', url });
  const nonces = new Set();
  await poll(client(paired.grant, async (address, options) => {
    assert.equal(options.method, 'POST');
    assert.ok(!JSON.stringify([address, options]).includes(grant.responseKey));
    nonces.add(options.headers['X-Orbiter-Nonce']);
    const path = new URL(address).pathname;
    return signed(address, options, path.endsWith('/commands') ? snapshot(command)
      : path.endsWith('/claim') ? command : { ok: true });
  }), run);
  assert.equal(nonces.size, 3);
  assert.deepEqual(actions, [['create', { url }]]);
});

test('a replacement listener with the bearer cannot forge a snapshot or claim', async () => {
  const command = wire({ kind: 'open_item', url });
  for (const forged of ['/voice/commands', '/voice/commands/claim']) {
    const { actions, run } = fixture();
    const request = client(grant, async (address, options) => {
      const path = new URL(address).pathname;
      const value = path === '/voice/commands' ? snapshot(command) : command;
      return signed(address, options, value, path === forged ? grant.bearer : grant.responseKey);
    });
    await assert.rejects(poll(request, run), /Unverified/);
    assert.deepEqual(actions, []);
  }
});

test('a previous snapshot cannot be replayed for a new nonce', async () => {
  let saved;
  const request = client(grant, async (address, options) => {
    saved ??= signed(address, options, snapshot(wire({ kind: 'open_item', url })));
    return saved.clone();
  });
  await request('/commands');
  const { actions, run } = fixture();
  await assert.rejects(poll(request, run), /Unverified/);
  assert.deepEqual(actions, []);
});

test('focus never creates a duplicate when provider URLs are redacted', async () => {
  const { browser, actions, run } = fixture();
  browser.tabs.query = async () => [{ id: 1 }];
  browser.permissions = { contains: async ({ origins }) => {
    assert.deepEqual(origins, ['https://chatgpt.com/*']);
    return false;
  } };
  assert.equal(await run({ kind: 'focus_item', url }, Infinity), false);
  assert.deepEqual(actions, []);
  browser.permissions.contains = async () => true;
  browser.tabs.query = async () => [];
  assert.equal(await run({ kind: 'focus_item', url }, Infinity), true);
  assert.deepEqual(actions, [['create', { url }]]);
});

test('queueing preserves the draft until insertion succeeds and never clears later edits', async () => {
  for (const [result, edited, expected] of [[false, false, 'draft'], [true, true, 'edited'], [true, false, '']]) {
    const { browser } = fixture();
    browser.scripting.executeScript = async () => [{ result }];
    const pending = new Map();
    const field = { value: 'draft' };
    let command;
    const runtime = { sendMessage: ({ text }) =>
      requestInsertion(pending, { id: 1, url }, text, async (path, body) => {
        assert.equal(path, '/intent');
        command = body.command;
        return receipt;
      }) };
    const sent = sendVoiceRequest(runtime, 'voice-insert', grant.port, field);
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(field.value, 'draft');
    if (edited) field.value = 'edited';
    await execute(browser, command, pending, Infinity);
    assert.equal(await sent, result);
    assert.equal(field.value, expected);
    assert.equal(pending.size, 0);
  }
});
