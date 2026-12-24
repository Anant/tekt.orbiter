import test from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { createHmac } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { PORTS, sessionKey } from '../src/workspace.mjs';

// The real storage.ts against listeners that answer the way workspace_api.rs does, or pretend to.
const TOKEN = 'ab'.repeat(32);
const LAUNCH = '12'.repeat(32);
const ROW = { id: 'c1', type: 'chat', title: 'From Orbiter', provider: 'claude', url: 'https://claude.ai/chat/c1', updated: 4 };
const keyed = (token, message) => createHmac('sha256', token).update(message).digest('hex');
const proofOf = (token, port, launch, nonce) => keyed(token, `orbiter-workspace-proof\n${port}\n${launch}\n${nonce}`);

/** Orbiter may really be running on these ports, so a request goes to the listener for its port, and
 *  to nobody when the test has none there. The last to listen has the port. */
const listening = new Map();
const network = globalThis.fetch;
globalThis.fetch = async (url, options) => {
  const { port } = new URL(url);
  const real = listening.get(Number(port))?.at(-1);
  if (!real) throw new TypeError(`Nothing is listening on ${port}.`);
  return network(String(url).replace(`:${port}/`, `:${real}/`), options);
};

async function listen(t, port, answer) {
  const seen = [];
  const server = http.createServer((request, response) => {
    let body = '';
    request.on('data', part => { body += part; }).on('end', () => {
      seen.push({ method: request.method, url: request.url, authorization: request.headers.authorization, raw: JSON.stringify([request.url, request.rawHeaders, body]) });
      if (request.url === '/health') return response.end('{"workspace":true}');
      answer(request, response);
    });
  });
  await new Promise(done => server.listen(0, '127.0.0.1', done));
  const real = server.address().port;
  listening.set(port, [...listening.get(port) ?? [], real]);
  t.after(() => {
    listening.set(port, listening.get(port).filter(other => other !== real));
    server.closeAllConnections();
    server.close();
  });
  return seen;
}

async function orbiter(t, { pairing = TOKEN, window = '', port = PORTS[0], launch = LAUNCH } = {}) {
  const run = { launch };
  run.seen = await listen(t, port, (request, response) => {
    const nonce = request.url.split('/proof?nonce=')[1];
    if (nonce) return response.end(JSON.stringify({ launch: run.launch, proof: proofOf(pairing, port, run.launch, nonce) }));
    const session = keyed(pairing, `orbiter-workspace-session\n${port}\n${run.launch}`);
    if (![pairing, session, window].filter(Boolean).some(token => request.headers.authorization === `Bearer ${token}`)) return response.writeHead(401).end('{}');
    if (request.method === 'PUT') return response.writeHead(204).end();
    response.end(JSON.stringify({ items: [ROW], settings: {} }));
  });
  return run;
}

/** Not in an address, a header or a body, whoever is listening. */
const neverSent = seen => assert.ok(!seen.some(request => request.raw.includes(TOKEN)), 'the pairing token was sent');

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

const WINDOW = 'ee'.repeat(32);

test('the window gets its token over IPC and sends it on every read and write', async t => {
  const { seen } = await orbiter(t, { window: WINDOW });
  const { storage } = await page(t, { ipc: { workspace_access: () => ({ port: PORTS[0], token: WINDOW }) } });
  const data = await storage.loadData();
  assert.equal(data.items[0].title, 'From Orbiter');
  assert.equal(storage.workspaceSource, 'http');
  await storage.saveData({ ...data, items: [{ ...data.items[0], pinned: true }] });
  assert.ok(seen.some(request => request.method === 'PUT'));
  assert.ok(seen.every(request => request.authorization === `Bearer ${WINDOW}`));
});

test('a window whose token is refused, or that has none, uses its direct connection', async t => {
  const { seen } = await orbiter(t);
  const load_data = () => JSON.stringify({ items: [{ ...ROW, title: 'Direct' }], settings: {} });
  for (const access of [{ port: PORTS[0], token: WINDOW }, { port: PORTS[0] }, null]) {
    const { storage } = await page(t, { ipc: { workspace_access: () => access, load_data } });
    assert.equal((await storage.loadData()).items[0].title, 'Direct');
    assert.equal(storage.workspaceSource, 'ipc');
  }
  assert.equal(seen.length, 1, 'a window without a token has nothing to ask the service');
});

test('the preview pairs with Orbiter without ever sending the pairing token', async t => {
  const { seen } = await orbiter(t);
  const { storage, history, location, sessionStorage } = await page(t, { hash: `#token=${TOKEN}` });
  const data = await storage.loadData();
  assert.equal(data.items[0].title, 'From Orbiter');
  assert.equal(location.hash, '');
  assert.equal(history.url, '/');
  assert.equal(sessionStorage.getItem('orbit-token'), TOKEN);
  await storage.saveData({ ...data, items: [{ ...data.items[0], pinned: true }] });
  assert.ok(seen.some(request => request.method === 'PUT'));
  assert.ok(seen.slice(0, 2).every(request => request.authorization === undefined), 'nothing is presented before the proof');
  neverSent(seen);
  const reloaded = await page(t, { kept: { 'orbit-token': TOKEN } });
  assert.equal((await reloaded.storage.loadData()).items[0].title, 'From Orbiter');
  const nonces = seen.map(request => request.url.split('nonce=')[1]).filter(Boolean);
  assert.equal(new Set(nonces).size, 2, 'each proof answers a new nonce');
});

test('a program that took the port is sent nothing, and Orbiter is found behind it', async t => {
  const old = 'cd'.repeat(32);
  const real = await orbiter(t, { port: PORTS[1] });
  const proofs = {
    'no proof': (_, response) => response.writeHead(404).end('{}'),
    'health for everything': (_, response) => response.end('{"workspace":true}'),
    'made up': (_, response) => response.end(JSON.stringify({ launch: LAUNCH, proof: 'ff'.repeat(32) })),
    'an old answer': (_, response) => response.end(JSON.stringify({ launch: LAUNCH, proof: proofOf(TOKEN, PORTS[0], LAUNCH, old) })),
    // The strongest one: it passes the nonce to the real Orbiter and returns that answer.
    relayed: async (request, response) => response.end(await (await fetch(`http://127.0.0.1:${PORTS[1]}${request.url}`)).text()),
  };
  for (const [name, answer] of Object.entries(proofs)) {
    await t.test(name, async t => {
      const fake = await listen(t, PORTS[0], answer);
      const { storage } = await page(t, { hash: `#token=${TOKEN}` });
      assert.equal((await storage.loadData()).items[0].title, 'From Orbiter');
      assert.deepEqual(fake.map(request => request.url.split('?')[0]), ['/health', '/proof']);
      assert.ok(fake.every(request => request.authorization === undefined));
      neverSent(fake);
    });
  }
  neverSent(real.seen);
});

test('with only such a program there, the preview uses this browser and keeps its token', async t => {
  const fake = await listen(t, PORTS[0], (_, response) => response.end(JSON.stringify({ items: [ROW], settings: {} })));
  const { storage, sessionStorage } = await page(t, { hash: `#token=${TOKEN}` });
  assert.deepEqual((await storage.loadData()).items, []);
  assert.equal(storage.workspaceSource, 'browser');
  assert.equal(sessionStorage.getItem('orbit-token'), TOKEN);
  assert.ok(fake.every(request => request.authorization === undefined));
  neverSent(fake);
});

test('two loads at once ask once and choose the same store', async t => {
  const { seen } = await orbiter(t);
  const { storage } = await page(t, { hash: `#token=${TOKEN}` });
  const loads = await Promise.all([storage.loadData(), storage.loadData()]);
  assert.deepEqual(loads.map(data => data.items[0].title), ['From Orbiter', 'From Orbiter']);
  assert.deepEqual(seen.filter(request => request.url !== '/workspace').map(request => request.url.split('?')[0]), ['/health', '/proof']);
});

test('the preview proves Orbiter again after a restart, and saves', async t => {
  const run = await orbiter(t);
  const { storage } = await page(t, { hash: `#token=${TOKEN}` });
  const data = await storage.loadData();
  run.launch = '56'.repeat(32);
  await storage.saveData({ ...data, items: [{ ...data.items[0], pinned: true }] });
  const [first, second] = run.seen.filter(request => request.method === 'PUT');
  assert.notEqual(first.authorization, second.authorization);
  neverSent(run.seen);
});

test('a program that takes the port after Orbiter quits gets only a key that no longer works', async t => {
  await orbiter(t);
  const { storage } = await page(t, { hash: `#token=${TOKEN}` });
  const data = await storage.loadData();
  const fake = await listen(t, PORTS[0], (_, response) => response.writeHead(401).end('{}'));
  await assert.rejects(storage.saveData({ ...data, items: [{ ...data.items[0], pinned: true }] }), /could not save/);
  assert.ok(fake.length > 0);
  neverSent(fake);
});

test('a preview without a token reads and saves in this browser, and says why', async t => {
  const { seen } = await orbiter(t);
  const { storage, localStorage } = await page(t);
  const data = await storage.loadData();
  assert.deepEqual(data.items, []);
  assert.match(storage.workspaceCaption(), /no valid token/);
  await storage.saveData({ ...data, items: [ROW] });
  assert.ok(localStorage.getItem('orbit-v1').includes('From Orbiter'));
  assert.ok(seen.length > 0 && seen.every(request => request.url === '/health'));
});

test('a token Forget pairing replaced opens nothing, and the preview says why', async t => {
  const { seen } = await orbiter(t, { pairing: 'cd'.repeat(32) });
  const { storage } = await page(t, { kept: { 'orbit-token': TOKEN } });
  assert.deepEqual((await storage.loadData()).items, []);
  assert.equal(storage.workspaceSource, 'browser');
  assert.match(storage.workspaceCaption(), /no valid token/);
  neverSent(seen);
});

test('the proof and the key are the ones workspace_api.rs computes', async () => {
  const { token, port, launch, nonce, proof, session } = JSON.parse(readFileSync(new URL('./fixtures/workspace-proof.json', import.meta.url)));
  assert.equal(await sessionKey(token, port, nonce, { launch, proof }), session);
  assert.equal(await sessionKey(token, port - 1, nonce, { launch, proof }), null);
  assert.equal(await sessionKey(token, port, 'ef'.repeat(32), { launch, proof }), null);
  for (const answer of [null, {}, { launch }, { proof }, { launch: 'x', proof }]) assert.equal(await sessionKey(token, port, nonce, answer), null);
});
