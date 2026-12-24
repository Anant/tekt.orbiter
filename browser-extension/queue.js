// Saves waiting for Orbiter. Every open panel and popup shares this one list, so two of them must
// not send it at once, and one must not clear what another added while its send was under way.
import { api, stored } from './orbit.js';

const tails = new Map();

/** One at a time by name, across every page of the extension where the browser has Web Locks. */
function exclusive(name, task) {
  const locks = globalThis.navigator?.locks;
  if (typeof locks?.request === 'function') return locks.request(name, task);
  const run = (tails.get(name) ?? Promise.resolve()).then(task);
  tails.set(name, run.catch(() => {}));
  return run;
}

function edit(change) {
  return exclusive('orbiter-queue-edit', async () => {
    const { queue } = await stored('queue');
    const next = change(Array.isArray(queue) ? queue : []);
    await api.storage.local.set({ queue: next });
    return next;
  });
}

/** Keeps a save for later. Returns how many are waiting. */
export async function holdSave(item) {
  const next = await edit(queue => queue.some(entry => entry.url === item.url) ? queue : [...queue, item]);
  return next.length;
}

/**
 * Sends what is waiting with `send`, then takes off only what was sent: a chat can be saved during
 * the send. A failed send throws and leaves the list alone. A second caller waits, then finds it empty.
 */
export function drainSaves(send) {
  return exclusive('orbiter-queue-drain', async () => {
    const { queue } = await stored('queue');
    if (!Array.isArray(queue) || !queue.length) return { sent: 0, waiting: 0 };
    await send(queue);
    const sent = new Set(queue.map(item => item.id));
    const left = await edit(now => now.filter(item => !sent.has(item.id)));
    return { sent: queue.length, waiting: left.length };
  });
}
