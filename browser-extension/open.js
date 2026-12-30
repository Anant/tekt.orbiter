// Opening the popup. The shell and the last results paint before any bridge call.
//
// popup.js is a module. A top-level await does not finish until it resolves, and Chromium does
// not show an extension popup until that module has finished. Awaiting the bridge there is why
// every click sat on a blank window for as long as the index took to answer.

export const PAINT_BUDGET_MS = 200;

/**
 * Returns the provider origins not yet granted. Checked one by one so a single
 * already-granted host (such as grok.com on Firefox) does not hide missing ones.
 */
export async function missingHostOrigins(origins, hasOrigin) {
  const missing = [];
  for (const origin of origins ?? []) {
    try {
      if (!(await hasOrigin(origin))) missing.push(origin);
    } catch {
      missing.push(origin);
    }
  }
  return missing;
}

const ORIGIN_NAMES = [
  ['claude.ai', 'Claude'],
  ['chatgpt.com', 'ChatGPT'],
  ['grok.com', 'Grok'],
  ['gemini.google.com', 'Gemini'],
  ['copilot.microsoft.com', 'Copilot'],
  ['copilot.com', 'Copilot'],
  ['m365.cloud.microsoft', 'M365 Copilot'],
];

/** Concise one-click label for granting missing provider host permissions. */
export function grantProvidersLabel(missing) {
  if (!Array.isArray(missing) || !missing.length) return '';
  const names = [];
  for (const [host, label] of ORIGIN_NAMES) {
    if (missing.some(origin => origin.includes(host)) && !names.includes(label)) {
      names.push(label);
    }
  }
  if (!names.length || names.length >= 4) return 'Allow access to all chat sites';
  return `Allow access to ${names.join(', ')}`;
}

/** "Loading 1,240 chats…" — the count is the whole index, not the thirty rows on screen. */
export function loadingLabel(total) {
  const count = Number(total) || 0;
  if (count <= 0) return 'Loading saved chats…';
  const grouped = String(count).replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  return `Loading ${grouped} chat${count === 1 ? '' : 's'}…`;
}

/** The response belongs on screen only when the controls still ask for what was sent. */
export function sameQuery(asked, live) {
  return (asked?.q ?? '') === (live?.q ?? '')
    && (asked?.provider ?? 'all') === (live?.provider ?? 'all')
    && (asked?.type ?? 'all') === (live?.type ?? 'all');
}

/**
 * The filter to keep once app settings arrive. Pending probes are not an empty saved-provider
 * list: resetting then would drop a search that those probes may still justify.
 */
export function selectionAfterApps(selected, ids, probesPending) {
  if (probesPending || !selected || selected === 'all') return selected || 'all';
  return ids.includes(selected) ? selected : 'all';
}

/** The unfiltered recent list. A filtered response must not be stored as that cache. */
export function isRecentList(query) {
  return !(query?.q ?? '') && (query?.provider ?? 'all') === 'all' && (query?.type ?? 'all') === 'all';
}

export function bridgeError(failure, hadCache) {
  const timedOut = failure?.name === 'TimeoutError'
    || /timed out|timeout/i.test(failure?.message ?? '');
  if (timedOut) {
    return hadCache
      ? 'Orbiter did not answer in time. Showing the list from the last time this popup opened.'
      : 'Orbiter did not answer in time.';
  }
  return failure?.message || 'Orbiter could not be reached.';
}

/** What can be drawn from extension storage alone. `findCache` is the previous empty search. */
export function shellFromCache(saved) {
  const cache = saved?.findCache && typeof saved.findCache === 'object' ? saved.findCache : {};
  const matches = Array.isArray(cache.matches) ? cache.matches : [];
  const total = Number(cache.total) || 0;
  return {
    trayOpen: saved?.trayOpen === true,
    token: saved?.token ?? null,
    // The stored port is only a hint for the probe. Something else may be listening there now,
    // and Save would send the pairing token to it.
    port: null,
    queue: Array.isArray(saved?.queue) ? saved.queue : [],
    importState: saved?.import ?? null,
    matches,
    total,
    hint: loadingLabel(total),
    refreshing: true,
    statusText: 'Looking for Orbiter…',
    statusState: '',
    showConnect: false,
    showPair: false,
    showImport: false,
  };
}

/**
 * Paints, then starts `bridge` without waiting for it. `paintMs` is the time until that paint,
 * which is the time the popup window is allowed to spend before it appears.
 */
export async function openPopup(env) {
  const started = env.now();
  const saved = await env.stored(['token', 'queue', 'port', 'findCache', 'import', 'trayOpen']);
  const shell = shellFromCache(saved);
  env.paint(shell);
  const timings = { paintMs: Math.round((env.now() - started) * 10) / 10 };
  const refresh = Promise.resolve()
    .then(() => env.bridge(shell, env.paint, timings))
    .then(steps => {
      if (steps && typeof steps === 'object') Object.assign(timings, steps);
      timings.totalMs = Math.round((env.now() - started) * 10) / 10;
      env.timings?.(timings);
      return timings;
    })
    .catch(failure => {
      timings.totalMs = Math.round((env.now() - started) * 10) / 10;
      timings.error = failure?.message || String(failure);
      env.paint({
        refreshing: false,
        hint: bridgeError(failure, shell.matches.length > 0),
        statusState: 'warn',
      });
      env.timings?.(timings);
      return timings;
    });
  return { shell, timings, refresh };
}

async function timed(env, timings, name, fn) {
  const started = env.now();
  try {
    return await fn();
  } finally {
    timings[name] = Math.round((env.now() - started) * 10) / 10;
  }
}

/**
 * The bridge work. Search paints on its own; apps, renames and the flush queue must not hold
 * the list. Each of those calls has its own deadline inside the extension.
 */
export async function refreshBridge(env, shell, paint) {
  const timings = {};
  if (!(await timed(env, timings, 'permission', () => env.permissions()))) {
    paint({
      statusText: 'Orbiter needs your permission to reach this computer.',
      statusState: 'warn',
      showConnect: true,
      refreshing: false,
      hint: '',
    });
    return timings;
  }
  paint({ showConnect: false });

  const port = await timed(env, timings, 'findOrbit', () => env.findOrbit());
  if (!port) {
    paint({
      port: null,
      statusText: 'Orbiter is not running. Saves wait here until it is.',
      statusState: 'warn',
      refreshing: false,
      hint: shell.matches.length ? '' : 'Orbiter is not running. Saves wait here until it is.',
    });
    return timings;
  }
  if (!shell.token) {
    paint({
      port,
      statusText: 'Orbiter is running, but this browser is not paired yet.',
      statusState: 'warn',
      showPair: true,
      refreshing: false,
      hint: 'Pair this browser to search what Orbiter has saved.',
    });
    return timings;
  }
  paint({
    port,
    showPair: false,
    statusText: 'Connected to Orbiter.',
    statusState: 'ok',
    hint: loadingLabel(shell.total),
  });

  const query = env.query();
  const showFound = async (found, asked, cache) => {
    // A response for a filter the person has already left must not replace the list or the cache.
    if (!sameQuery(asked, env.query())) return;
    const matches = Array.isArray(found?.matches) ? found.matches : [];
    const total = Number(found?.total) || shell.total || 0;
    paint({
      matches,
      total,
      refreshing: false,
      hint: matches.length ? '' : 'Nothing matches yet.',
    });
    if (cache && isRecentList(asked)) await env.remember({ findCache: { matches, total, at: Date.now() } });
  };
  // Started first so the single-threaded bridge answers the list before the other calls.
  const searchPromise = timed(env, timings, 'search', () => env.search(port, shell.token, query));
  // Import stays hidden until this names the apps that are on. A missing list means every
  // provider, and declining that wider permission prompt cancels the import.
  // Painted as soon as it returns: a rename list or a flush must not keep a disabled app on screen.
  const appsPromise = timed(env, timings, 'apps', () => env.apps(port, shell.token, partial => {
    if (partial?.appState?.apps) paint({ ...partial, showImport: true });
  })).then(apps => {
    if (apps && !apps.error && apps.appState?.apps) {
      paint({ appState: apps.appState, savedProviders: apps.savedProviders ?? [], showImport: true });
    }
    return apps;
  });
  const renamesPromise = timed(env, timings, 'renames', () => env.renames(port, shell.token))
    .then(renames => {
      paint({ renamesSummary: renames?.summary ?? '' });
      return renames;
    })
    .catch(error => {
      paint({ renamesError: bridgeError(error, false) });
      return { error };
    });
  // Queued saves can land after the opening search. Search again once they have, and do not
  // cache the earlier list as if those chats were already there.
  const waiting = shell.queue?.length ?? 0;
  const flushPromise = timed(env, timings, 'flush', () => env.flush(port, shell.token, shell.queue))
    .then(async result => {
      if (!result?.sent) return result;
      // The queue is already cleared. A failed re-read must say so and leave the rows that are up.
      try {
        await showFound(await env.search(port, shell.token, query), query, true);
      } catch (failure) {
        paint({
          hint: bridgeError(failure, true),
          statusState: 'warn',
          refreshing: false,
        });
      }
      return result;
    });

  try {
    await showFound(await searchPromise, query, waiting === 0);
  } catch (failure) {
    paint({
      refreshing: false,
      hint: bridgeError(failure, shell.matches.length > 0),
      statusState: 'warn',
    });
  }

  await Promise.all([
    appsPromise.catch(() => null),
    renamesPromise.catch(() => null),
    flushPromise.catch(() => null),
  ]);
  return timings;
}

/** This browser's New chat default. Empty means follow Orbiter's own defaultApp. */
export const DEFAULT_PROVIDER_KEY = 'linkDefaultProvider';

/** Put the configured default first, falling back to the first enabled provider. */
export function launchList(providers, appState) {
  const apps = appState?.apps;
  const list = providers.filter(provider => !apps || apps[provider.id] !== false);
  const index = list.findIndex(app => app.id === appState?.defaultApp);
  if (index > 0) list.unshift(...list.splice(index, 1));
  return list;
}

/** A Link choice wins when that app is still on. Otherwise Orbiter's defaultApp stays. */
export function withDefaultProvider(appState, stored) {
  // Offline still has a New chat list. The saved browser choice has to apply there too.
  if (appState === undefined || typeof stored !== 'string' || !stored) return appState;
  if (appState?.apps?.[stored] === false) return appState;
  return { ...(appState ?? {}), defaultApp: stored };
}

// Only a confirmed insertion consumes the submitted draft. The user can keep
// typing while the worker waits for the companion and the target tab.
export async function sendVoiceRequest(runtime, type, port, field) {
  const text = type === 'voice-insert' ? field.value : undefined;
  const ok = await runtime.sendMessage({ type, port, text }).catch(() => false);
  if (ok && type === 'voice-insert' && field.value === text) field.value = '';
  return ok;
}
