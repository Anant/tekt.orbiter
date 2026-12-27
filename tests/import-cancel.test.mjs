// Turning import off while one is running. The rule: after the answer is taken back, no chat site is
// asked for anything more and Orbiter is sent nothing more, even if the person agrees again meanwhile.
import test from 'node:test';
import assert from 'node:assert/strict';

const CHAT_ORG = '11111111-1111-1111-1111-111111111111';
const TEAM_ORG = '33333333-3333-3333-3333-333333333333';

const store = {};
const heard = new Set();
const requests = []; // What the chat sites were asked, by the worker or in a tab.
const posts = []; // What Orbiter was sent.
const cookies = [];
const removedTabs = [];
let site;
let openTabs;
let tabUrl;
let onRequest;
let onPost;

function changed(key, newValue) {
  const change = { [key]: { oldValue: store[key], newValue } };
  if (newValue === undefined) delete store[key];
  else store[key] = newValue;
  for (const fn of [...heard]) fn(change, 'local');
}

async function askSite(url, headers, body) {
  requests.push(String(url));
  await onRequest(requests.length);
  const { status = 200, data = {} } = site(String(url), headers, body);
  return { status, url: String(url), text: typeof data === 'string' ? data : JSON.stringify(data) };
}

// A tab here is loaded at once, so the 400 ms between looks at it is not waited out.
const { setTimeout: wait } = globalThis;
globalThis.setTimeout = (fn, ms, ...args) => wait(fn, ms === 400 ? 0 : ms, ...args);

let onMessage;
globalThis.chrome = {
  storage: {
    local: {
      get: async keys => structuredClone(Object.fromEntries([keys].flat().map(key => [key, store[key]]))),
      set: async patch => { for (const [key, value] of Object.entries(patch)) changed(key, structuredClone(value)); },
      remove: async key => { changed(key, undefined); },
    },
    onChanged: { addListener: fn => heard.add(fn), removeListener: fn => heard.delete(fn) },
  },
  permissions: { contains: async () => true },
  tabs: {
    query: async ({ url }) => (openTabs ? [{ id: 1, url: url.replace('*', '') }] : []),
    // Opening a tab on a chat site is a request to it.
    create: async ({ url }) => {
      requests.push(`tab ${url}`);
      tabUrl = url;
      await onRequest(requests.length);
      return { id: 2 };
    },
    get: async id => ({ id, status: 'complete', url: tabUrl }),
    remove: async id => { removedTabs.push(id); },
  },
  scripting: {
    executeScript: async ({ args: [first, headers, body] }) => {
      if (!/^(https|wss):/.test(first)) {
        const previous = cookies.at(-1) ?? CHAT_ORG;
        cookies.push(first);
        return [{ result: { previous, now: first } }];
      }
      return [{ result: await askSite(first, headers, body) }];
    },
  },
  runtime: { onMessage: { addListener: fn => { onMessage = fn; } } },
};
globalThis.WebSocket = class {
  constructor(url) {
    void askSite(url).then(() => this.onerror?.());
  }
  close() {}
};
globalThis.fetch = async (address, init = {}) => {
  const url = String(address);
  if (!url.startsWith('http://127.0.0.1')) {
    const { status, text } = await askSite(url, init.headers, init.body);
    return new Response(text, { status });
  }
  if (url.includes('/health')) return Response.json({ orbit: true });
  if (url.includes('/apps')) return Response.json({ apps: Object.fromEntries(['claude', 'chatgpt', 'grok', 'gemini', 'copilot'].map(id => [id, true])) });
  const body = JSON.parse(init.body);
  posts.push(body);
  await onPost(posts.length);
  return Response.json({ added: body.items?.length ?? 0, skipped: 0, linked: 0, renamed: 0, removed: body.sweep ? 1 : 0 });
};

const { agreeToImport, turnImportOff, TURNED_OFF } = await import('../browser-extension/background/disclosure.js');
const { registerImport, runImport } = await import('../browser-extension/background/import.js');
const { registerMessages } = await import('../browser-extension/background/messages.js');
const { visibleImportLines } = await import('../browser-extension/background/import-report.js');
const { SCANNERS, asker, newContext, retryWithBackoff } = await import('../browser-extension/providers.js');
const { cancelError } = await import('../browser-extension/providers/shared.js');

async function reset(answers) {
  for (const key of Object.keys(store)) delete store[key];
  Object.assign(store, { token: 'paired', port: 41479 });
  requests.length = posts.length = cookies.length = removedTabs.length = 0;
  site = answers;
  openTabs = true;
  onRequest = onPost = async () => {};
  await agreeToImport();
}

/** Off, then on again before the import can look. Only a signal that stays off notices. */
async function changeOfMind() {
  await turnImportOff();
  await agreeToImport();
}

const refusing = () => ({ status: 500 });
const rows = (count, from = 0) => Array.from({ length: count }, (_, at) => ({ id: `chat-${from + at}`, uuid: `chat-${from + at}`, title: `Chat ${from + at}`, name: `Chat ${from + at}` }));
const slice = (url, total) => {
  const offset = Number(new URL(url).searchParams.get('offset'));
  return rows(Math.min(100, Math.max(0, total - offset)), offset);
};

/** Enough of every site for the walks to get past their first request. The team organization refuses. */
function answering(url) {
  if (url === 'https://claude.ai/api/organizations') {
    return { data: [CHAT_ORG, TEAM_ORG].map(uuid => ({ uuid, name: uuid[0], capabilities: ['chat'] })) };
  }
  if (url.includes(TEAM_ORG)) return { status: 403 };
  if (url.includes('/chat_conversations')) return { data: slice(url, 101) };
  if (url.startsWith('https://claude.ai/api/')) return { data: rows(1) };
  if (url.endsWith('/api/auth/session')) return { data: { accessToken: 'token', account: { id: 'account' } } };
  if (url.includes('/gizmos/g-p-1/conversations')) return { status: 500 };
  if (url.includes('/gizmos/snorlax/sidebar')) return { data: { items: [{ gizmo: { gizmo: { id: 'g-p-1', display: { name: 'Project' } } } }] } };
  if (url.includes('/backend-api/conversations')) return { data: slice(url, 101) };
  if (url.includes('grok.com/rest/workspaces')) return { data: { workspaces: [{ workspaceId: 'w1', name: 'One' }, { workspaceId: 'w2', name: 'Two' }] } };
  if (url.includes('grok.com/rest/auth/get-user')) return { data: { userId: 'user' } };
  if (url.includes('grok.com/rest/app-chat/conversations?') && url.includes('workspaceId')) return { status: 500 };
  if (url.includes('grok.com/rest/app-chat/conversations')) return { data: { conversations: [{ conversationId: 'c1', title: 'One' }] } };
  if (url === 'https://gemini.google.com/app') return { data: '<script>{"SNlM0e":"at","cfb2h":"bl","FdrFJe":"1","S06Grb":"2"}</script>' };
  if (url.includes('/c/api/agents')) return { data: { agents: [{ id: 'agent', name: 'Agent' }], next: `${url.split('?')[0]}?cursor=more` } };
  if (url === 'https://copilot.com/resources/app-shell-action') {
    return { data: { store: { conversationPageHistoryList: { chats: [{ conversationId: 'shell', chatName: 'Shell' }], syncState: 'more' } } } };
  }
  if (url.includes('copilot.microsoft.com/c/api/conversations')) return { data: { results: [{ id: 'chat', title: 'Chat' }], next: 'more' } };
  return { status: 500 };
}

test('every provider scan lets a cancel straight through, whichever request it lands on', async () => {
  for (const [name, answers] of Object.entries({ refusing, answering })) {
    for (const scanner of SCANNERS) {
      let cuts = 0;
      for (let cut = 1; ; cut += 1) {
        let checks = 0;
        const transport = async (url, headers, body) => {
          const { status = 200, data } = answers(url, headers, body);
          return { status, url, ...(typeof data === 'string' ? { text: data } : { data: data ?? {} }) };
        };
        transport.activateOrg = async () => true;
        const ask = asker(
          transport, [], 'sign in.',
          async () => { checks += 1; if (checks === cut) throw cancelError(TURNED_OFF); },
        );
        const context = { ...newContext(), chatgptProjects: ['g-p-1', 'g-p-2'], grokProjects: ['w1', 'w2'], grokBots: ['b1', 'b2'] };
        const failure = await scanner.scan(ask, () => {}, context).then(() => null, error => error);
        if (checks < cut) break;
        assert.equal(failure?.cancelled, true, `${scanner.id}, ${name}, request ${cut}: ${failure?.message ?? 'returned a list'}`);
        assert.equal(checks, cut, `${scanner.id}, ${name}: asked again after request ${cut} was cancelled`);
        cuts += 1;
      }
      assert.ok(cuts > 0, `${scanner.id} asked for nothing`);
    }
  }
});

test('no chat site is asked and nothing is sent after import is turned off, even when it is turned on again', async () => {
  for (const answers of [refusing, answering]) {
    for (const provider of ['claude', 'chatgpt', 'grok', 'gemini', 'copilot']) {
      for (const open of [true, false]) {
        const start = async () => { await reset(answers); openTabs = open; };
        await start();
        await runImport([provider]);
        const total = requests.length;
        assert.ok(total > 1, provider);
        for (let cut = 1; cut <= total; cut += 1) {
          await start();
          let sentBefore;
          let written;
          onRequest = async count => {
            if (count !== cut) return;
            sentBefore = posts.length;
            written = cookies.length;
            await changeOfMind();
          };
          const state = await runImport([provider]);
          const at = `${provider}, request ${cut} of ${total}`;
          // Putting the Claude organization back needs a claude.ai page, and reads nothing in it.
          const after = requests.slice(cut).filter(url => !(cookies.length && url === 'tab https://claude.ai/new'));
          assert.deepEqual(after, [], `${at}: asked for more`);
          assert.ok(!cookies.length || cookies.at(-1) === CHAT_ORG, `${at}: left the wrong organization active`);
          if (requests[cut - 1] !== 'tab https://claude.ai/new') assert.ok(!cookies.slice(written).includes(TEAM_ORG), `${at}: switched organization`);
          assert.equal(posts.length, sentBefore, `${at}: sent a list`);
          assert.equal(removedTabs.length, requests.filter(url => url.startsWith('tab ')).length, `${at}: left a tab open`);
          assert.equal(heard.size, 0, 'the run must stop listening when it ends');
          assert.ok(!state.problems.some(problem => problem.includes('a second read failed')), at);
          // The very last answer can be the end of the work. Anything earlier has to say it stopped, once.
          if (cut === total) continue;
          assert.equal(state.error, TURNED_OFF, at);
          assert.equal(state.problems.filter(problem => problem.includes(TURNED_OFF)).length, 1, at);
        }
      }
    }
  }
});

test('turning import off between two pages stops before the next page, the second read and the save', async () => {
  await reset(answering);
  const pages = () => requests.filter(url => url.includes('/backend-api/conversations'));
  onRequest = async () => { if (pages().length === 1) await turnImportOff(); };
  const state = await runImport(['chatgpt']);
  assert.deepEqual(pages().map(url => new URL(url).searchParams.get('offset')), ['0']);
  assert.ok(posts.every(post => post.items.every(item => item.type === 'project')), 'no chat was sent');
  assert.equal(state.error, TURNED_OFF);
  assert.equal(state.added, 1, 'the project list was saved before that');

  await reset(answering);
  await runImport(['chatgpt']);
  assert.deepEqual(pages().map(url => new URL(url).searchParams.get('offset')), ['0', '100', '0', '100'], 'what an import that is left alone reads');
});

test('turning import off between batches keeps what was saved and sends no more, and no reconciliation', async () => {
  const chatPosts = () => posts.filter(post => post.sweep?.type === 'chat' || post.items?.some(item => item.type === 'chat'));
  const oneProjectless = url => (url.includes('/gizmos/') ? { data: { items: [] } } : answering(url));

  await reset(oneProjectless);
  await runImport(['chatgpt']);
  assert.deepEqual(chatPosts().map(post => post.items.length), [100, 1, 0], 'two batches, then the reconciliation');
  assert.equal(chatPosts()[2].sweep.ids.length, 101);

  for (const [batch, saved] of [[1, 100], [2, 101]]) {
    await reset(oneProjectless);
    onPost = async () => { if (chatPosts().length === batch) await changeOfMind(); };
    const state = await runImport(['chatgpt']);
    assert.equal(chatPosts().length, batch, `after batch ${batch}`);
    assert.ok(posts.every(post => !post.sweep), 'a reconciliation would remove entries from the desktop index');
    assert.equal(state.error, TURNED_OFF);
    assert.equal(state.added, saved, 'the batches Orbiter saved are still counted');
    assert.equal(state.removed, 0);
    const row = state.report.rows.find(entry => entry.provider === 'chatgpt');
    assert.equal(row.added, saved);
    assert.equal(row.retry, false, 'stopping on purpose is not a failure to retry');
    assert.equal(visibleImportLines(state)[0], `Import stopped: ${TURNED_OFF}`);
    assert.equal(store.import.added, saved, 'the popup reads the stored report');
  }
});

test('a batch that fails for another reason also keeps the batches before it', async () => {
  await reset(url => (url.includes('/gizmos/') ? { data: { items: [] } } : answering(url)));
  onPost = async count => { if (count === 2) throw Error('Orbiter went away.'); };
  const state = await runImport(['chatgpt']);
  assert.equal(state.added, 100);
  assert.equal(state.error, undefined);
  assert.ok(state.problems.some(problem => problem.includes('Orbiter went away.')));
});

test('agreeing again starts a new import; one asked for before import was turned off does not run', async () => {
  registerImport();
  registerMessages();
  const importAgain = () => onMessage({ type: 'import' }, {}, () => {});
  const settled = async () => { for (let i = 0; i < 200 && store.import?.running !== false; i += 1) await new Promise(resolve => setTimeout(resolve, 5)); };

  await reset(refusing);
  onRequest = async count => { if (count === 1) { importAgain(); await turnImportOff(); } };
  await runImport(['chatgpt']);
  await settled();
  assert.equal(requests.length, 1);
  assert.equal(store.import.error, TURNED_OFF, 'the report is not replaced by a refusal to start');

  await agreeToImport();
  onRequest = async () => {};
  const state = await runImport(['chatgpt']);
  assert.ok(requests.length > 2);
  assert.equal(state.error, undefined);
});

test('the Claude organization cookie is put back when an import is turned off', async () => {
  await reset(answering);
  // The first request after the switch to the team organization.
  onRequest = async () => { if (cookies.length === 1) await turnImportOff(); };
  const state = await runImport(['claude']);
  assert.equal(state.error, TURNED_OFF);
  assert.deepEqual(cookies, [TEAM_ORG, CHAT_ORG]);
});

test('a retry with backoff does not retry a cancel', async () => {
  let calls = 0;
  await assert.rejects(retryWithBackoff(() => { calls += 1; throw cancelError('stop'); }), /stop/);
  assert.equal(calls, 1);
});
