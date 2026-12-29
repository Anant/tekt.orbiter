// Talking to the Orbiter companion service. Shared by the popup and the background scan.
import { loadLinkBrowser, withLinkBrowser } from './background/browser.js';
import { HOME_MESSAGE, MAIN_GECKO_ID, isCompanionManifest } from './search-home.js';

export const api = globalThis.browser ?? globalThis.chrome;

function companionPage() {
  try {
    return isCompanionManifest(api?.runtime?.getManifest?.());
  } catch {
    return false;
  }
}

async function mainExtensionId() {
  if (api.runtime?.id === MAIN_GECKO_ID || api.runtime?.getManifest?.()?.browser_specific_settings?.gecko?.id) {
    return MAIN_GECKO_ID;
  }
  const installed = await api.management?.getAll?.() ?? [];
  const main = installed.find(entry => entry.enabled !== false && entry.name === 'Orbiter Link');
  if (!main?.id) throw Error('Orbiter Link is not installed. The new tab add-on reads the index through it.');
  return main.id;
}

async function askMain(payload) {
  const reply = await api.runtime.sendMessage(await mainExtensionId(), { type: HOME_MESSAGE, ...payload });
  if (!reply) throw Error('Orbiter Link did not answer the new tab add-on.');
  if (reply.error) throw Error(reply.error);
  return reply;
}

// Orbiter binds the first free port in this list, so the extension probes the same range.
const PORTS = [41479, 41480, 41481, 41482, 41483];
// A match pattern's host cannot carry a port, and a port-less one covers every port on the host.
export const ORBIT_ORIGINS = ['http://127.0.0.1/*'];
const PROBE_MS = 600;

export async function stored(keys) {
  if (companionPage()) return (await askMain({ op: 'stored', keys })).value ?? {};
  return api.storage.local.get(keys);
}

/** Authenticated Link calls carry the browser report. `/health` does not: it is how the
 *  extension finds the port, and it is not a paired browser. */
export async function linkUrl(port, path) {
  const report = await loadLinkBrowser();
  return `http://127.0.0.1:${port}${withLinkBrowser(path, report)}`;
}

/** Finds the port Orbiter is listening on, preferring the one that answered last time. */
export async function findOrbit() {
  if (companionPage()) return (await askMain({ op: 'findOrbit' })).port ?? null;
  const { port: last } = await stored('port');
  const order = last ? [last, ...PORTS.filter(port => port !== last)] : PORTS;
  for (const port of order) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/health`, { signal: AbortSignal.timeout(PROBE_MS) });
      if (response.ok && (await response.json())?.orbit === true) {
        await api.storage.local.set({ port });
        return port;
      }
    } catch { /* Nothing listening on this port. */ }
  }
  return null;
}

/** A query string for the read route. The extension asks for matches; it does not take the workspace. */
export function searchPath(query) {
  const params = new URLSearchParams({
    q: query.q ?? '',
    provider: query.provider ?? 'all',
    type: query.type ?? 'all',
  });
  if (query.limit) params.set('limit', String(query.limit));
  if (query.facets) params.set('facets', '1');
  return `/search?${params}`;
}

/** Which launcher apps are on. The desktop is the source of truth. */
export async function readApps(port, token) {
  if (companionPage()) return (await askMain({ op: 'apps' })).apps;
  const response = await fetch(await linkUrl(port, '/apps'), {
    headers: { Authorization: `Bearer ${token}` },
    signal: AbortSignal.timeout(8000),
  });
  if (response.status === 401) {
    await api.storage.local.remove('token');
    throw Error('Orbiter no longer recognises this browser. Pair it again.');
  }
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw Error(body.error || `which apps are on came back as ${response.status}`);
  }
  const body = await response.json();
  if (!body?.apps || typeof body.apps !== 'object') throw Error('which apps are on did not name them');
  return body;
}

export async function searchChats(port, token, query) {
  if (companionPage()) return (await askMain({ op: 'search', query })).found;
  const response = await fetch(await linkUrl(port, searchPath(query)), {
    headers: { Authorization: `Bearer ${token}` },
    signal: AbortSignal.timeout(8000),
  });
  if (response.status === 401) {
    await api.storage.local.remove('token');
    throw Error('Orbiter no longer recognises this browser. Pair it again.');
  }
  if (response.status === 403) throw Error('Orbiter refused this read.');
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw Error(body.error || 'Orbiter could not search.');
  }
  const body = await response.json();
  return {
    matches: Array.isArray(body.matches) ? body.matches : [],
    total: Number(body.total) || 0,
    // Absent from an Orbiter older than the full page's filters (#395).
    facets: body.facets && typeof body.facets === 'object' ? body.facets : null,
  };
}

/**
 * The import body. `sourceBrowser` is the name Link already reports for itself, and nothing else.
 * No profile: Link cannot see one, and an empty profile would look like the current one.
 * A report with no name omits the field. The desktop does not guess.
 * @param {unknown[]} items
 * @param {object | undefined} sweep
 * @param {{ name?: string } | null | undefined} report
 */
export function chatBody(items, sweep, report) {
  const body = sweep ? { items, sweep } : { items };
  const name = typeof report?.name === 'string' ? report.name.trim() : '';
  if (!name) return body;
  return { ...body, sourceBrowser: { name } };
}

/**
 * Posts conversations to Orbiter. Throws with a readable reason; a 401 also clears the stored token
 * so the popup asks to pair again.
 */
export async function sendChats(port, token, items, sweep) {
  const report = await loadLinkBrowser();
  const response = await fetch(await linkUrl(port, '/chats'), {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
    body: JSON.stringify(chatBody(items, sweep, report)),
    signal: AbortSignal.timeout(30000),
  });
  if (response.status === 401) {
    await api.storage.local.remove('token');
    throw Error('Orbiter no longer recognises this browser. Pair it again.');
  }
  if (!response.ok) {
    const body = await response.json().catch(() => ({}));
    throw Error(body.error || 'Orbiter could not save those chats.');
  }
  return response.json();
}

/**
 * One request is capped, so a long history goes over in batches.
 *
 * `sweep` names the provider and kind this whole list covers. It is sent once, after the last
 * batch, and tells Orbiter it may drop its other entries of that kind — which is the only way a
 * project deleted or archived upstream stops showing in Orbiter. Orbiter refuses a sweep that would
 * take too much, and says so in `refused`.
 *
 * `check` throws once the import is cancelled. It runs before every request, so nothing is posted or
 * swept after that. `onBatch` has already reported the batches that were saved.
 */
export async function sendInBatches(port, token, items, size, onBatch, sweep, check) {
  let added = 0;
  let skipped = 0;
  // Entries Orbiter already had, which this pass filed under a project for the first time.
  let linked = 0;
  // Entries whose title the provider has changed since they were saved.
  let renamed = 0;
  for (let at = 0; at < items.length; at += size) {
    await check?.();
    const result = await sendChats(port, token, items.slice(at, at + size));
    added += result.added ?? 0;
    skipped += result.skipped ?? 0;
    linked += result.linked ?? 0;
    renamed += result.renamed ?? 0;
    onBatch?.({ added, skipped, linked, renamed, sent: Math.min(at + size, items.length) });
  }
  if (!sweep) return { added, skipped, linked, renamed, removed: 0, refused: null };
  // Outside the try, which reports a failed sweep as a refusal.
  await check?.();
  try {
    const accountIds = [...new Set(items.map(item => item?.accountId).filter(id => typeof id === 'string' && id))];
    const swept = await sendChats(port, token, [], {
      ...sweep,
      ids: items.map(item => item.id),
      urls: items.map(item => item.url).filter(url => typeof url === 'string' && url),
      accountIds,
    });
    return {
      added,
      skipped,
      linked,
      renamed,
      removed: swept.removed ?? 0,
      refused: swept.refused ?? null,
    };
  } catch (failure) {
    // The batches above are already saved. A sweep the companion rejects must not throw those
    // totals away, or the report hides a finished import behind the refusal.
    return {
      added,
      skipped,
      linked,
      renamed,
      removed: 0,
      refused: failure?.message || 'Orbiter could not reconcile that list.',
    };
  }
}
