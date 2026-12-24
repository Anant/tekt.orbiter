import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { PORTS } from '../src/workspace.mjs';

// The real storage.ts against a listener that asks for a token the way workspace_api.rs does.
const TOKEN = 'ab'.repeat(32);
const ROW = { id: 'c1', type: 'chat', title: 'From Orbiter', provider: 'claude', url: 'https://claude.ai/chat/c1', updated: 4 };

async function orbiter(t, accepted = TOKEN) {
  const seen = [];
  const server = http.createServer((request, response) => {
    seen.push({ method: request.method, url: request.url, authorization: request.headers.authorization });
    request.resume().on('end', () => {
      if (request.url === '/health') return response.end('{"workspace":true}');
      if (request.headers.authorization !== `Bearer ${accepted}`) return response.writeHead(401).end('{}');
      if (request.method === 'PUT') return response.writeHead(204).end();
      response.end(JSON.stringify({ items: [ROW], settings: {} }));
    });
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  t.after(() => { server.closeAllConnections(); server.close(); });
  // Orbiter may really be running on these ports, so the page's requests go to this one instead.
  const real = globalThis.fetch;
  t.after(() => { globalThis.fetch = real; });
  globalThis.fetch = (url, options) => real(String(url).replace(`:${PORTS[0]}/`, `:${server.address().port}/`), options);
  return seen;
}

let copies = 0;
/** A fresh page: storage.ts picks its store once per load. */
async function page(t, { hash = '', kept = {}, ipc } = {}) {
  const store = initial => {
    const values = new Map(Object.entries(initial));
    return { getItem: key => values.get(key) ?? null, setItem: (key, value) => void values.set(key, value), removeItem: key => void values.delete(key) };
  };
  const globals = {
    location: { hash, pathname: '/', search: '' },
    history: { state: null, replaceState(_, __, url) { this.url = url; globals.location.hash = ''; } },
    sessionStorage: store(kept),
    localStorage: store({}),
    isTauri: !!ipc,
    window: { __TAURI_INTERNALS__: { invoke: async (command, args) => ipc[command](args) } },
  };
  for (const [name, value] of Object.entries(globals)) {
    const before = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    t.after(() => { if (before) Object.defineProperty(globalThis, name, before); else delete globalThis[name]; });
  }
  return { ...globals, storage: await import(`../src/storage.ts?page=${copies += 1}`) };
}

test('the window gets its token over IPC and sends it on every read and write', async t => {
  const seen = await orbiter(t);
  const { storage } = await page(t, { ipc: { workspace_access: () => ({ port: PORTS[0], token: TOKEN }) } });
  const data = await storage.loadData();
  assert.equal(data.items[0].title, 'From Orbiter');
  assert.equal(storage.workspaceSource, 'http');
  await storage.saveData({ ...data, items: [{ ...data.items[0], pinned: true }] });
  assert.ok(seen.some(request => request.method === 'PUT'));
  assert.ok(seen.every(request => request.authorization === `Bearer ${TOKEN}`));
});

test('a window whose token is refused, or that has none, uses its direct connection', async t => {
  const seen = await orbiter(t, 'cd'.repeat(32));
  const load_data = () => JSON.stringify({ items: [{ ...ROW, title: 'Direct' }], settings: {} });
  for (const access of [{ port: PORTS[0], token: TOKEN }, { port: PORTS[0] }, null]) {
    const { storage } = await page(t, { ipc: { workspace_access: () => access, load_data } });
    assert.equal((await storage.loadData()).items[0].title, 'Direct');
    assert.equal(storage.workspaceSource, 'ipc');
  }
  assert.equal(seen.length, 1, 'a window without a token has nothing to ask the service');
});

test('the preview keeps the token from its address and takes it out of the address', async t => {
  const seen = await orbiter(t);
  const { storage, history, location, sessionStorage } = await page(t, { hash: `#token=${TOKEN}` });
  assert.equal((await storage.loadData()).items[0].title, 'From Orbiter');
  assert.equal(location.hash, '');
  assert.equal(history.url, '/');
  assert.equal(sessionStorage.getItem('orbit-token'), TOKEN);
  assert.equal(seen.find(request => request.url === '/health').authorization, undefined, 'the port is found before the token is sent');
  const reloaded = await page(t, { kept: { 'orbit-token': TOKEN } });
  assert.equal((await reloaded.storage.loadData()).items[0].title, 'From Orbiter');
});

test('a preview without a token reads and saves in this browser, and says why', async t => {
  const seen = await orbiter(t);
  const { storage, localStorage } = await page(t);
  const data = await storage.loadData();
  assert.deepEqual(data.items, []);
  assert.match(storage.workspaceCaption(), /no valid token/);
  await storage.saveData({ ...data, items: [ROW] });
  assert.ok(localStorage.getItem('orbit-v1').includes('From Orbiter'));
  assert.deepEqual(seen.map(request => request.url), ['/health']);
});

test('a token Forget pairing replaced is dropped, and the preview says why', async t => {
  await orbiter(t, 'cd'.repeat(32));
  const { storage, sessionStorage } = await page(t, { kept: { 'orbit-token': TOKEN } });
  assert.deepEqual((await storage.loadData()).items, []);
  assert.equal(storage.workspaceSource, 'browser');
  assert.match(storage.workspaceCaption(), /no valid token/);
  assert.equal(sessionStorage.getItem('orbit-token'), null);
});
