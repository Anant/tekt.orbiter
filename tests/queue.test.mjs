import assert from 'node:assert/strict';
import test from 'node:test';

const store = {};
globalThis.chrome = {
  storage: { local: {
    get: async key => structuredClone({ [key]: store[key] }),
    set: async patch => { Object.assign(store, structuredClone(patch)); },
  } },
};
const { drainSaves, holdSave } = await import('../browser-extension/queue.js');
const chat = id => ({ id, url: `https://claude.ai/chat/${id}` });

test('a chat saved while the queue is being sent is not lost', async () => {
  store.queue = [chat('a')];
  let open;
  const sent = [];
  const drain = drainSaves(async items => {
    sent.push(items.map(item => item.id));
    await new Promise(resolve => { open = resolve; });
  });
  while (!open) await new Promise(resolve => setImmediate(resolve));
  assert.equal(await holdSave(chat('b')), 2);
  assert.equal(await holdSave(chat('b')), 2, 'the same chat waits once');
  const second = drainSaves(async items => { sent.push(items.map(item => item.id)); });
  open();
  assert.deepEqual(await drain, { sent: 1, waiting: 1 });
  assert.deepEqual(await second, { sent: 1, waiting: 0 });
  assert.deepEqual(sent, [['a'], ['b']]);
});

test('a failed send keeps the queue and does not block the next one', async () => {
  store.queue = [chat('a')];
  await assert.rejects(drainSaves(async () => { throw Error('closed'); }), /closed/);
  assert.equal(store.queue.length, 1);
  assert.deepEqual(await drainSaves(async () => {}), { sent: 1, waiting: 0 });
  assert.deepEqual(await drainSaves(() => assert.fail('nothing to send')), { sent: 0, waiting: 0 });
});

test('Web Locks hold across pages where the browser has them', async () => {
  const names = [];
  const before = Object.getOwnPropertyDescriptor(globalThis, 'navigator');
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {
    locks: { request: (name, task) => { names.push(name); return task(); } },
  } });
  try {
    store.queue = [chat('a')];
    await drainSaves(async () => {});
  } finally {
    Object.defineProperty(globalThis, 'navigator', before);
  }
  assert.deepEqual(names, ['orbiter-queue-drain', 'orbiter-queue-edit']);
});
