// A popup is torn down when it loses focus, and an MV3 worker can be killed mid-import.
// `running: true` in storage is therefore a claim with a heartbeat, not a lock that lasts forever.

export const IMPORT_TTL_MS = 90_000;
export const IMPORT_HEARTBEAT_MS = 20_000;
export const STALE_IMPORT_ERROR =
  'The import stopped when the browser closed the background worker. Try again.';

/** True only while a heartbeat is still inside the TTL. A missing `at` is already stale. */
export function importIsLive(state, now = Date.now(), ttl = IMPORT_TTL_MS) {
  if (state?.running !== true) return false;
  const at = Number(state.at);
  if (!Number.isFinite(at) || at <= 0) return false;
  return now - at < ttl;
}

/** Clears a `running: true` claim whose heartbeat has expired, so Import can be pressed again. */
export function staleImportState(state, now = Date.now(), ttl = IMPORT_TTL_MS) {
  if (!state || importIsLive(state, now, ttl) || state.running !== true) return state;
  return {
    ...state,
    running: false,
    error: state.error || STALE_IMPORT_ERROR,
    at: now,
  };
}

/**
 * Serializes import storage writes. A heartbeat that started before the terminal report
 * must not land after it and put `running: true` back.
 */
export function createImportWriter(storage, now = Date.now) {
  let chain = Promise.resolve();
  let accepting = false;
  let generation = 0;

  function enqueue(task) {
    const run = chain.then(task, task);
    chain = run.then(() => {}, () => {});
    return run;
  }

  return {
    begin() {
      generation += 1;
      accepting = true;
      return generation;
    },
    end() {
      accepting = false;
    },
    write(state) {
      return enqueue(() => storage.set({ import: { ...state, at: now() } }));
    },
    heartbeat() {
      const mine = generation;
      return enqueue(async () => {
        if (!accepting || mine !== generation) return;
        const saved = await storage.get('import');
        const state = saved?.import;
        if (!accepting || mine !== generation || state?.running !== true) return;
        await storage.set({ import: { ...state, running: true, at: now() } });
      });
    },
  };
}
