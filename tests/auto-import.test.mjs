// Automatic import, over a browser with a fake clock: tabs, alarms and storage are stand-ins, the chat
// sites answer from fixture pages, and Orbiter keeps the rows it is sent the way the desktop does.
import test, { beforeEach, mock } from 'node:test';
import assert from 'node:assert/strict';

const MINUTE = 60_000;
const START = Date.UTC(2026, 11, 25, 9);
mock.timers.enable({ apis: ['Date'], now: START });

const event = () => {
  const heard = new Set();
  return { addListener: fn => heard.add(fn), removeListener: fn => heard.delete(fn), fire: (...args) => { for (const fn of [...heard]) fn(...args); } };
};

const store = {};
const index = new Map(); // What Orbiter has saved.
const requests = []; // What the chat sites were asked.
const posts = []; // What Orbiter was sent.
const opened = [];
const cookies = [];
let tabs = [];
let alarm = null;
let sites = {};
let apps;
let orbiterUp;
let onRequest;
let onPost;
let granted;

function changed(key, newValue) {
  const change = { [key]: { oldValue: store[key], newValue } };
  if (newValue === undefined) delete store[key];
  else store[key] = newValue;
  browser.storage.onChanged.fire(change, 'local');
}

const browser = globalThis.chrome = {
  storage: {
    local: {
      get: async keys => structuredClone(Object.fromEntries([keys].flat().map(key => [key, store[key]]))),
      set: async patch => { for (const [key, value] of Object.entries(patch)) changed(key, structuredClone(value)); },
      remove: async key => { changed(key, undefined); },
    },
    onChanged: event(),
  },
  permissions: { contains: async ({ origins }) => origins.every(granted) },
  tabs: {
    onUpdated: event(),
    query: async ({ url }) => tabs.filter(tab => tab.url.startsWith(url.replace('*', ''))),
    create: async ({ url }) => { opened.push(url); return { id: 99 }; },
    get: async id => ({ id, status: 'complete', url: opened.at(-1) }),
    remove: async () => {},
  },
  scripting: {
    executeScript: async ({ target, args: [first, headers, body] }) => {
      if (!/^(https|wss):/.test(first)) { cookies.push(first); return [{ result: { previous: '', now: first } }]; }
      const url = new URL(first);
      assert.equal(new URL(tabs.find(tab => tab.id === target.tabId).url).hostname, url.hostname, 'a tab can only ask its own site');
      requests.push(first);
      await onRequest(first);
      const { status = 200, data = {} } = (sites[url.hostname] ?? (() => ({ status: 500 })))(url, body, headers);
      if (url.protocol === 'wss:') return [{ result: { status, data } }];
      return [{ result: { status, url: first, text: typeof data === 'string' ? data : JSON.stringify(data) } }];
    },
  },
  alarms: {
    onAlarm: event(),
    create: async (name, { when }) => { alarm = { name, when }; },
    clear: async () => { alarm = null; },
  },
  runtime: { onInstalled: event(), onStartup: event(), onMessage: event() },
};
globalThis.fetch = async (address, init = {}) => {
  const url = String(address);
  if (!url.startsWith('http://127.0.0.1')) { requests.push(url); return new Response('{}', { status: 500 }); }
  if (!orbiterUp) throw Error('refused');
  if (url.includes('/health')) return Response.json({ orbit: true });
  if (url.includes('/apps')) return Response.json({ apps });
  const body = JSON.parse(init.body);
  posts.push(body);
  await onPost();
  let added = 0;
  // `merge_chats`: a row that is already there keeps its account.
  for (const item of body.items) if (!index.has(item.id)) { index.set(item.id, item); added += 1; }
  return Response.json({ added, skipped: body.items.length - added, linked: 0, renamed: 0, removed: 0 });
};

const { agreeToImport, turnImportOff } = await import('../browser-extension/background/disclosure.js');
const { AUTO_BACKOFF_MAX_MS, AUTO_WINDOW_MS, autoImportLines, dueAt, setAutoImport, waitAfter } = await import('../browser-extension/background/auto-import-state.js');
const { registerAutoImport } = await import('../browser-extension/background/auto-import.js');
const { registerImport } = await import('../browser-extension/background/import.js');
const { registerMessages } = await import('../browser-extension/background/messages.js');
registerImport();
registerAutoImport();
registerMessages();

/** Every stand-in answers at once, so a run is over once nothing has happened for a few turns. */
async function settle() {
  for (let quiet = 0, last = -1; quiet < 12;) {
    await new Promise(resolve => setTimeout(resolve, 1));
    const now = requests.length + posts.length + JSON.stringify(store).length;
    quiet = now === last ? quiet + 1 : 0;
    last = now;
  }
}

async function visit(...urls) {
  tabs = urls.map((url, id) => ({ id: id + 1, url }));
  for (const tab of tabs) browser.tabs.onUpdated.fire(tab.id, { status: 'complete' }, tab);
  await settle();
}

/** Moves the clock, and fires the alarm each time it comes due. */
async function pass(ms) {
  const end = Date.now() + ms;
  while (alarm && alarm.when <= end) {
    mock.timers.tick(Math.max(0, alarm.when - Date.now()));
    const { name } = alarm;
    alarm = null;
    browser.alarms.onAlarm.fire({ name });
    await settle();
  }
  mock.timers.tick(end - Date.now());
}

const GPT = 'https://chatgpt.com/c/one';
const CLAUDE = 'https://claude.ai/chat/one';
const ORG = '11111111-1111-1111-1111-111111111111';
const TEAM = '33333333-3333-3333-3333-333333333333';
const chats = (count, from = 0) => Array.from({ length: count }, (_, at) => ({ id: `chat-${from + at}`, uuid: `chat-${from + at}`, title: `Chat ${from + at}`, name: `Chat ${from + at}` }));

/** Newest first, a hundred to a page. */
function chatgpt(list, account = 'account-a') {
  return url => {
    if (url.pathname === '/api/auth/session') return { data: { accessToken: 'token', account: { id: account } } };
    if (url.pathname.includes('/snorlax/sidebar')) return { data: { items: [{ gizmo: { gizmo: { id: 'g-p-1', display: { name: 'Project' } } } }] } };
    if (url.pathname !== '/backend-api/conversations') return { status: 500 };
    const offset = Number(url.searchParams.get('offset'));
    return { data: { items: list.slice(offset, offset + 100) } };
  };
}
function claude(list) {
  return url => {
    if (url.pathname === '/api/organizations') return { data: [{ uuid: ORG, name: 'Me', capabilities: ['chat'] }] };
    return { data: url.pathname.endsWith('/chat_conversations') ? list : [] };
  };
}
const pagesRead = () => requests.filter(url => url.includes('/backend-api/conversations')).map(url => new URL(url).searchParams.get('offset'));
const throttled = () => ({ status: 429 });
const sweeps = () => posts.filter(post => post.sweep);

beforeEach(async () => {
  for (const key of ['autoImport', 'importConsent']) changed(key, undefined);
  await settle();
  for (const key of Object.keys(store)) delete store[key];
  Object.assign(store, { token: 'paired', port: 41479 });
  index.clear();
  requests.length = posts.length = opened.length = cookies.length = 0;
  tabs = [];
  alarm = null;
  sites = {};
  orbiterUp = true;
  apps = { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true };
  onRequest = onPost = async () => {};
  granted = () => true;
});

async function turnedOn() {
  await agreeToImport();
  await setAutoImport(true);
  await settle();
}

test('it is off until the person turns it on', async () => {
  sites['chatgpt.com'] = chatgpt(chats(1));
  await agreeToImport();
  await visit(GPT);
  await pass(60 * MINUTE);
  assert.deepEqual([requests, posts, alarm], [[], [], null]);

  await setAutoImport(true);
  await settle();
  assert.ok(index.has('chatgpt-chat-0'), 'turning it on reads the tab that is already open');

  await setAutoImport(false);
  await settle();
  const before = requests.length;
  await pass(60 * MINUTE);
  await visit(GPT);
  assert.equal(requests.length, before);
  assert.equal(alarm, null);
});

test('nothing is read before the person agreed to import, and the switch does not answer for them', async () => {
  sites['chatgpt.com'] = chatgpt(chats(1));
  await setAutoImport(true);
  await visit(GPT);
  await pass(60 * MINUTE);
  assert.deepEqual([requests, posts, alarm], [[], [], null]);
  assert.equal(store.importConsent, undefined);
  assert.equal(store.import, undefined, 'and no refusal is written over the last report');

  store.importConsent = { version: 0 };
  await visit(GPT);
  assert.deepEqual(requests, [], 'an answer to an older disclosure is not one to this');

  await agreeToImport();
  await settle();
  assert.ok(index.has('chatgpt-chat-0'));
});

test('a new chat is in Orbiter within one window while its tab is open, and not read more often', async () => {
  const list = chats(3);
  sites['chatgpt.com'] = chatgpt(list);
  await turnedOn();
  await visit(GPT);
  assert.deepEqual([...index.keys()], ['chatgpt-g-p-1', 'chatgpt-chat-0', 'chatgpt-chat-1', 'chatgpt-chat-2']);
  assert.equal(alarm.when, store.autoImportRuns.chatgpt.at + AUTO_WINDOW_MS);

  await pass(MINUTE);
  list.unshift(...chats(1, 50));
  const before = requests.length;
  await visit('https://chatgpt.com/c/chat-50');
  await pass(13 * MINUTE);
  await visit(GPT);
  assert.equal(requests.length, before, 'every navigation is not a read');
  await pass(MINUTE);
  assert.ok(index.has('chatgpt-chat-50'), 'nobody touched the tab or pressed Import');
  assert.ok(requests.length > before);
});

test('nothing is read once the tab is closed, signed out, private or not allowed', async () => {
  sites['chatgpt.com'] = chatgpt(chats(1));
  await turnedOn();
  await visit(GPT);
  const before = requests.length;
  await visit();
  await pass(60 * MINUTE);
  assert.equal(alarm, null, 'and the timer stops');
  await visit('https://chatgpt.com/auth/login');
  tabs = [{ id: 1, url: GPT, incognito: true }];
  browser.tabs.onUpdated.fire(1, { status: 'complete' }, tabs[0]);
  await settle();
  granted = origin => !origin.includes('chatgpt.com');
  await visit(GPT);
  assert.equal(requests.length, before);
  assert.deepEqual(opened, [], 'it never opens a tab of its own');
});

test('a first page with only known ids is the only page, on every list', async () => {
  const list = chats(250);
  sites['chatgpt.com'] = chatgpt(list);
  await turnedOn();
  await visit(GPT);
  assert.deepEqual(pagesRead(), ['0', '100', '200'], 'an empty index is read to the end');
  requests.length = 0;
  await pass(AUTO_WINDOW_MS);
  assert.deepEqual(requests.map(url => new URL(url).pathname), [
    '/api/auth/session', '/backend-api/gizmos/snorlax/sidebar',
    '/api/auth/session', '/backend-api/conversations',
  ]);

  requests.length = 0;
  list.unshift(...chats(1, 900));
  await pass(AUTO_WINDOW_MS);
  assert.deepEqual(pagesRead(), ['0', '100'], 'one new chat, then the first page with nothing new');
});

test('every provider stops at a first page Orbiter already has, and stamps the account on it', async () => {
  const conversations = Array.from({ length: 60 }, (_, at) => ({ conversationId: `g${at}`, title: `G${at}` }));
  sites['claude.ai'] = url => {
    if (url.pathname === '/api/organizations') return { data: [ORG, TEAM].map(uuid => ({ uuid, name: uuid[0], capabilities: ['chat'] })) };
    const org = url.pathname.split('/')[3];
    const id = `${org[0]}-${url.pathname.endsWith('projects') ? 'p' : 'c'}`;
    return { data: Array.from({ length: 100 }, (_, at) => ({ uuid: `${id}${at}`, name: `${id}${at}` })) };
  };
  sites['grok.com'] = url => {
    if (url.protocol === 'wss:') return { data: { agents: [{ agentId: 'b1', name: 'Bot' }] } };
    if (url.pathname === '/rest/auth/get-user') return { data: { userId: 'grok-user' } };
    if (url.pathname === '/rest/workspaces') return { data: { workspaces: [{ workspaceId: 'w1', name: 'One' }], nextPageToken: 'more' } };
    return { data: { conversations, nextPageToken: 'more' } };
  };
  const frame = (rpc, inner) => `)]}'\n${JSON.stringify([['wrb.fr', rpc, JSON.stringify(inner)]])}`;
  sites['gemini.google.com'] = url => {
    if (url.pathname === '/app') return { data: '<script>{"SNlM0e":"at","cfb2h":"bl","FdrFJe":"1","S06Grb":"gaia"}</script>' };
    const rpc = url.searchParams.get('rpcids');
    return { data: frame(rpc, rpc === 'CNgdBe' ? [null, 'more', [['gem1', ['Gem']]]] : [null, 'more', [['c_1', 'Chat']]]) };
  };
  const copilot = url => {
    if (url.pathname === '/c/api/user') return { data: { id: `user-${url.hostname.split('.')[0]}` } };
    if (url.pathname === '/c/api/agents') return { data: { agents: [{ id: 'agent', name: 'Agent' }], next: `${url.pathname}?cursor=more` } };
    return { data: { store: { conversationPageHistoryList: { chats: [{ conversationId: `${url.hostname[0]}1`, chatName: 'Chat' }], syncState: 'more' } } } };
  };
  sites['copilot.com'] = sites['m365.cloud.microsoft'] = copilot;
  const providers = {
    claude: { tabs: [CLAUDE], again: ['/api/organizations', `/api/organizations/${ORG}/projects`, `/api/organizations/${TEAM}/projects`, '/api/organizations', `/api/organizations/${ORG}/chat_conversations`, `/api/organizations/${TEAM}/chat_conversations`], accounts: [ORG, TEAM] },
    grok: { tabs: ['https://grok.com/'], again: ['/rest/workspaces', '/rest/auth/get-user', '/ws/bot/', '/rest/app-chat/conversations'], accounts: ['grok-user'] },
    gemini: { tabs: ['https://gemini.google.com/app'], again: ['/app', '/_/BardChatUi/data/batchexecute', '/_/BardChatUi/data/batchexecute'], accounts: ['gaia'] },
    copilot: {
      tabs: ['https://copilot.com/', 'https://m365.cloud.microsoft/chat/'],
      again: ['/c/api/agents', '/c/api/user', '/c/api/agents', '/c/api/user', '/resources/app-shell-action', '/chat'],
      accounts: ['user-copilot', 'user-m365'],
    },
  };
  await turnedOn();
  for (const [name, { tabs: urls, again, accounts }] of Object.entries(providers)) {
    index.clear();
    await visit(...urls);
    assert.ok(index.size > 1, name);
    for (const item of index.values()) assert.ok(accounts.includes(item.accountId), `${name}: ${item.id} has account ${item.accountId}`);
    assert.deepEqual([...new Set([...index.values()].map(item => item.type))].sort(), ['chat', 'project'], name);
    requests.length = 0;
    await pass(AUTO_WINDOW_MS);
    assert.deepEqual(requests.map(url => new URL(url).pathname), again, name);
    assert.ok(autoImportLines(store.autoImportRuns).some(line => /failed 0\. Read finished\.$/.test(line)), name);
  }
  assert.deepEqual(sweeps(), []);
});

test('a 429 stops that provider, waits longer each time and says so, while the others are read', async () => {
  sites['chatgpt.com'] = url => (url.pathname === '/backend-api/conversations' ? throttled() : chatgpt([])(url));
  sites['claude.ai'] = claude(chats(1));
  await turnedOn();
  await visit(CLAUDE, GPT);
  assert.ok(index.has('claude-chat-0'));
  const run = () => store.autoImportRuns.chatgpt;
  assert.equal(pagesRead().length, 1, 'the request that was refused is not repeated');
  assert.equal(run().nextAt - run().at, 2 * AUTO_WINDOW_MS);
  assert.equal(store.autoImportRuns.claude.nextAt - store.autoImportRuns.claude.at, AUTO_WINDOW_MS);
  const lines = autoImportLines(store.autoImportRuns);
  assert.ok(lines.some(line => line.includes('ChatGPT') && line.includes('ChatGPT asked to slow down, so the rest was not read.')), lines.join('\n'));
  const clock = new Date(run().nextAt).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
  assert.ok(lines.includes(`ChatGPT is read again after ${clock}.`), lines.join('\n'));

  await pass(AUTO_WINDOW_MS);
  await visit(CLAUDE, GPT);
  assert.equal(pagesRead().length, 1, 'a new page load does not cut the wait short');
  await pass(AUTO_WINDOW_MS);
  assert.equal(pagesRead().length, 2);
  assert.equal(run().nextAt - run().at, 4 * AUTO_WINDOW_MS);

  sites['chatgpt.com'] = chatgpt(chats(1));
  await pass(4 * AUTO_WINDOW_MS);
  assert.ok(index.has('chatgpt-chat-0'));
  assert.equal(run().nextAt - run().at, AUTO_WINDOW_MS, 'an answer starts the wait over');
});

test('a 429 on the first list means the next list of that provider is not asked for', async () => {
  sites['chatgpt.com'] = url => (url.pathname.includes('/snorlax/') ? throttled() : chatgpt(chats(1))(url));
  await turnedOn();
  await visit(GPT);
  assert.deepEqual(requests.map(url => new URL(url).pathname), ['/api/auth/session', '/backend-api/gizmos/snorlax/sidebar']);
});

test('a page read before a 429 is kept', async () => {
  const site = chatgpt(chats(250));
  sites['chatgpt.com'] = url => (url.searchParams.get('offset') === '100' ? throttled() : site(url));
  await turnedOn();
  await visit(GPT);
  assert.equal([...index.values()].filter(item => item.type === 'chat').length, 100);
  assert.match(autoImportLines(store.autoImportRuns)[0], /added 101, .*asked to slow down/);
});

test('the wait doubles up to a limit, and a clock that was put back does not strand a provider', () => {
  assert.deepEqual([0, 1, 2, 3, 4, 40].map(waitAfter), [15, 30, 60, 120, 240, 240].map(minutes => minutes * MINUTE));
  assert.equal(dueAt({ nextAt: 1000 + AUTO_BACKOFF_MAX_MS }, 1000), 1000 + AUTO_BACKOFF_MAX_MS);
  assert.equal(dueAt({ nextAt: 1001 + AUTO_BACKOFF_MAX_MS }, 1000), 0);
  assert.equal(dueAt(undefined, 1000), 0);
});

test('turning import off part way stops there, whichever request it lands on, and turns the switch off', async () => {
  sites['chatgpt.com'] = chatgpt(chats(250));
  await turnedOn();
  await visit(GPT);
  const total = requests.length;
  assert.ok(total > 5);
  const off = {
    // Agreeing again before the run looks is still a no for that run.
    consent: async () => { await turnImportOff(); await agreeToImport(); },
    switch: async () => { await setAutoImport(false); await setAutoImport(true); },
  };
  for (const [name, turnOff] of Object.entries(off)) {
    for (let cut = 1; cut < total; cut += 1) {
      await setAutoImport(false);
      await settle();
      delete store.autoImportRuns;
      index.clear();
      tabs = [];
      await turnedOn();
      requests.length = posts.length = 0;
      let sent;
      onRequest = async () => { if (requests.length === cut) { sent = posts.length; await turnOff(); } };
      await visit(GPT);
      onRequest = async () => {};
      assert.equal(requests.length, cut, `${name}, request ${cut} of ${total}: asked for more`);
      assert.equal(posts.length, sent, `${name}, request ${cut}: sent a page`);
      if (name === 'consent') assert.equal(store.autoImport, undefined, 'agreeing to import again is not turning this on again');
    }
  }
});

test('turning import off while a page is being saved asks for no other', async () => {
  sites['chatgpt.com'] = chatgpt(chats(250));
  await turnedOn();
  onPost = async () => { if (posts.at(-1).items[0].type === 'chat') await turnImportOff(); };
  await visit(GPT);
  assert.deepEqual(pagesRead(), ['0']);
  const before = requests.length;
  await pass(60 * MINUTE);
  assert.equal(requests.length, before);
});

test('it never asks Orbiter to remove a row, and another account keeps its own', async () => {
  index.set('chatgpt-other', { id: 'chatgpt-other', type: 'chat', provider: 'chatgpt', accountId: 'account-b' });
  index.set('chatgpt-chat-0', { id: 'chatgpt-chat-0', type: 'chat', provider: 'chatgpt', accountId: 'account-b' });
  const list = chats(3);
  sites['chatgpt.com'] = chatgpt(list, 'account-a');
  await turnedOn();
  await visit(GPT);
  list.splice(1, 1); // Deleted in ChatGPT.
  await pass(3 * AUTO_WINDOW_MS);
  assert.ok(posts.length > 4);
  assert.deepEqual(sweeps(), []);
  assert.equal(index.get('chatgpt-other').accountId, 'account-b');
  assert.equal(index.get('chatgpt-chat-0').accountId, 'account-b');
  assert.equal(index.get('chatgpt-chat-1').accountId, 'account-a');
  for (const item of posts.flatMap(post => post.items)) assert.equal(item.accountId, 'account-a', 'the account is sent, as a pressed import does');
});

test('a Claude organization that refuses is not switched to under the person using the page', async () => {
  sites['claude.ai'] = url => {
    if (url.pathname === '/api/organizations') return { data: [ORG, TEAM].map(uuid => ({ uuid, name: uuid[0], capabilities: ['chat'] })) };
    if (url.pathname.includes(TEAM)) return { status: 403 };
    return { data: url.pathname.endsWith('/chat_conversations') ? chats(1) : [] };
  };
  await turnedOn();
  await visit(CLAUDE);
  assert.ok(index.has('claude-chat-0'));
  assert.deepEqual(cookies, []);
});

test('pressing Import takes over from an automatic read', async () => {
  sites['chatgpt.com'] = chatgpt(chats(250));
  apps = { ...Object.fromEntries(Object.keys(apps).map(id => [id, false])), chatgpt: true };
  await turnedOn();
  onRequest = async () => {
    if (requests.length === 2) browser.runtime.onMessage.fire({ type: 'import' }, {}, () => {});
  };
  await visit(GPT);
  for (let i = 0; i < 400 && store.import?.running !== false; i += 1) await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(store.import.running, false);
  assert.equal(store.import.error, undefined);
  assert.equal(store.import.report.rows.find(row => row.provider === 'chatgpt').added, 251);
  assert.deepEqual(store.autoImportRuns.chatgpt.rows.map(row => row.added), [0], 'the automatic read stopped at the request it was on');
});

test('an app that is off is not read, and a closed Orbiter is tried again without a full wait', async () => {
  sites['chatgpt.com'] = chatgpt(chats(1));
  apps.chatgpt = false;
  await turnedOn();
  await visit(GPT);
  assert.deepEqual(requests, []);

  apps.chatgpt = true;
  orbiterUp = false;
  await pass(AUTO_WINDOW_MS);
  assert.deepEqual(requests, []);
  orbiterUp = true;
  await pass(5 * MINUTE);
  assert.ok(index.has('chatgpt-chat-0'));
});

test('a browser start looks at the open tabs again', async () => {
  sites['chatgpt.com'] = chatgpt(chats(1));
  await turnedOn();
  tabs = [{ id: 1, url: GPT }];
  browser.runtime.onStartup.fire();
  await pass(MINUTE);
  assert.ok(index.has('chatgpt-chat-0'));
});
