// Runs the history import. It lives here rather than in the popup because a popup is torn down the
// moment it loses focus, and a full scan takes longer than that.
//
// Each provider is read twice at most. The first attempt fetches from this page, which carries the
// host permission's cookies and is enough for most endpoints. If that finds nothing, the same scan
// runs again inside a tab on the provider, where the requests are same-origin with the signed-in
// session exactly as the site makes them. Whichever attempt finds something wins, every request is
// recorded, and one provider failing never costs another one's history.
import { api, findOrbit, readApps, sendInBatches, stored } from '../orbit.js';
import { NOT_AGREED, TURNED_OFF, importAgreed, watchAgreement } from './disclosure.js';
import { buildImportReport } from './import-report.js';
import { IMPORT_HEARTBEAT_MS, createImportWriter, staleImportState } from './import-lock.js';
import { IMPORT_EPOCH, NEW_CHATS, SCANNERS, agreedChatSweep, annotate, asker, coverImport, isIncomplete, isThrottled, isThrottleError, markIncomplete, markThrottled, newContext, notesOf, projectSweep, restoreContext, rethrowCancel, scannerOrigins, scannersFor, snapshotContext, throttleError, upgradeImportStamp } from '../providers.js';
import { onMessage } from './messages.js';
import { direct, inPage, providerTab } from './page.js';

const BATCH = 100;
let running = false;
let pendingFullImport = false;
let heartbeat = null;
const writer = createImportWriter({
  get: key => api.storage.local.get(key),
  set: data => api.storage.local.set(data),
});

async function report(state) {
  await writer.write(state);
}

function startHeartbeat() {
  stopHeartbeat();
  writer.begin();
  heartbeat = setInterval(() => {
    if (running) void writer.heartbeat().catch(() => {});
  }, IMPORT_HEARTBEAT_MS);
}

function stopHeartbeat() {
  writer.end();
  if (heartbeat) clearInterval(heartbeat);
  heartbeat = null;
}

/** A worker that has just started is not mid-import. A leftover `running: true` is abandoned. */
export async function recoverAbandonedImport() {
  if (running) return null;
  const { import: state } = await stored('import');
  if (running || state?.running !== true) return state ?? null;
  const recovered = staleImportState({ ...state, at: 0 });
  await report(recovered);
  return recovered;
}

/** The place a tab really ended up on. These sites redirect to each other, so the one asked for can be wrong. */
function landedHost(url, places, asked) {
  try {
    const { hostname } = new URL(url);
    return places.some(place => place.host === hostname) ? hostname : asked;
  } catch {
    return asked;
  }
}

/**
 * Each of `places` is retried in a tab on that host, because a page on copilot.com is not signed in
 * to Microsoft 365. That is every place when the worker found nothing, and only the sign-ins it could
 * not read when it found some. Other scanners have one place. `hosts` is every site a tab read, so
 * what the worker said about one of them can be dropped. `failures` is what the others said, by host.
 */
async function scanPlaces(scanner, places, onProgress, context, trace, check) {
  const found = [];
  let failure = null;
  const hosts = new Set();
  const failures = new Map();
  // A tab can land on a site the worker already read.
  const tried = new Set(scanner.places.filter(place => !places.includes(place)).map(place => place.host));
  for (const place of places) {
    // Any one grant runs the import, so this site may not be one of them. Its tab could not be read.
    if (!(await api.permissions.contains({ origins: [place.origin] }))) {
      trace.push({ status: 'skipped', url: 'in-page', held: `skipped: no permission for ${place.host}` });
      continue;
    }
    await check();
    const tab = await providerTab({ origin: place.origin, home: place.home });
    if (!tab) {
      trace.push({ status: 'skipped', url: 'in-page', held: `skipped: no open tab for ${place.host}` });
      continue;
    }
    const host = landedHost(tab.url, scanner.places, place.host);
    if (tried.has(host)) {
      trace.push({ status: 'skipped', url: 'in-page', held: `skipped: ${place.host} opens ${host}, which was already tried` });
      if (tab.opened) await api.tabs.remove(tab.id).catch(() => {});
      continue;
    }
    tried.add(host);
    const saved = snapshotContext(context);
    // The worker may have cached a miss for an account only the tab can name.
    context.copilotAccounts = Object.fromEntries(Object.entries(context.copilotAccounts ?? {}).filter(([, id]) => id));
    let adopted = false;
    let pageSlow = null;
    const beforePage = trace.length;
    try {
      const pageAsk = asker(inPage(tab.id), trace, `Open ${host}, sign in, and try again.`, check);
      pageAsk.host = host;
      const pageFound = await scanner.scan(pageAsk, onProgress, context);
      const seen = new Set(found.map(item => item?.id).filter(Boolean));
      for (const item of pageFound) {
        if (item?.id && seen.has(item.id)) continue;
        if (item?.id) seen.add(item.id);
        found.push(item);
      }
      for (const note of notesOf(pageFound)) annotate(found, note);
      if (isIncomplete(pageFound)) markIncomplete(found);
      if (isThrottled(pageFound)) markThrottled(found);
      adopted = true;
      hosts.add(host);
      failure = null;
    } catch (error) {
      rethrowCancel(error);
      if (trace.length === beforePage) {
        trace.push({ status: 0, url: 'in-page', held: `in-page error: ${error?.message || String(error)}` });
      }
      failures.set(host, error);
      if (slowedMessage(error)) pageSlow = error;
      // The tab is the live session, so its "sign in" says more than whatever the worker ran into.
      else if (error?.signedOut) failure ??= error;
    } finally {
      if (!adopted) restoreContext(context, saved);
      if (pageSlow) {
        context.rateLimited = true;
        failure = pageSlow;
      }
      if (tab.opened) await api.tabs.remove(tab.id).catch(() => {});
    }
    if (pageSlow) break;
  }
  return { found, failure, hosts, failures };
}

/**
 * Runs `read` only while no import is running, so a provider is never asked by two at once. The
 * Import button wins: `read` is told when it was pressed, and that import starts as soon as `read` ends.
 */
export async function whileIdle(read) {
  if (running) return;
  running = true;
  try {
    await read(() => pendingFullImport);
  } finally {
    running = false;
    if (pendingFullImport) {
      pendingFullImport = false;
      if (await importAgreed()) void runImport();
    }
  }
}

/** Reads one provider list, falling back to the in-page attempt when this page finds nothing. */
async function scan(scanner, onProgress, context, check) {
  const trace = [];
  try {
    return { found: await readList(scanner, onProgress, context, trace, check), trace };
  } catch (failure) {
    throw Object.assign(failure, { trace });
  }
}

async function readList(scanner, onProgress, context, trace, check) {
  let found = [];
  let failure = null;
  // The longest walk that failed part way, from the worker or the tab. Used only if neither finishes.
  let kept = [];
  const keep = error => {
    if (error?.kept?.length > kept.length) kept = error.kept;
  };
  try {
    found = await scanner.scan(asker(direct, trace, scanner.signIn, check), onProgress, context);
  } catch (error) {
    rethrowCancel(error);
    keep(error);
    failure = error;
  }
  // A 429 is the service asking to stop. Retrying it in the page, or walking the next list, spends the same limit.
  const slow = slowedMessage(failure) || isThrottled(found);
  const unread = found.unread ?? failure?.unread ?? [];
  const missed = new Set(unread.flatMap(site => site.hosts));
  const places = slow ? [] : (scanner.places ?? []).filter(place => !found.length || missed.has(place.host));
  let retried = { hosts: new Set(), failures: new Map() };
  if (places.length) {
    const read = found.length;
    retried = await scanPlaces(scanner, places, count => onProgress(read + count), context, trace, check);
    const workerNotes = notesOf(found);
    if (read) {
      const seen = new Set(found.map(item => item.id));
      for (const item of retried.found) if (!seen.has(item.id)) found.push(item);
      for (const note of notesOf(retried.found)) annotate(found, note);
      if (isIncomplete(retried.found)) markIncomplete(found);
      if (isThrottled(retried.found)) markThrottled(found);
    } else if (retried.hosts.size) {
      found = retried.found;
      // "Open copilot.com, sign in" is wrong once a tab on copilot.com has read the list.
      const stale = note => [...retried.hosts].some(host => note.includes(host));
      for (const note of workerNotes) if (!stale(note)) annotate(found, note);
    }
    if (retried.failure && slowedMessage(retried.failure)) failure = retried.failure;
    else if (retried.hosts.size) failure = null;
    else failure = retried.failure ?? failure;
  } else if (!found.length && !slow) {
    await check();
    const tab = await providerTab(scanner);
    if (!tab) {
      trace.push({ status: 'skipped', url: 'in-page', held: 'skipped: no open tab' });
    } else {
      // grokBots sets its incomplete flag before the socket answers. If this attempt throws,
      // that flag has to go back to whatever the worker left, or a finished empty roster
      // makes the chat import look unfinished.
      const saved = snapshotContext(context);
      // The worker's Gemini page token is not the tab's. A rejected RPC is tried again
      // with the token the signed-in tab reads.
      context.geminiSession = undefined;
      let adopted = false;
      let pageSlow = null;
      const beforePage = trace.length;
      try {
        const pageFound = await scanner.scan(asker(inPage(tab.id), trace, scanner.signIn, check), onProgress, context);
        // The page is the signed-in session. An empty list from it is an answer, including when
        // the worker failed first (the bot socket needs wss, which an older grant may not have)
        // or when the tab discovered hidden Grok bots that aren't saved as bot rows themselves.
        // A page that throws must not replace a worker read that already finished empty, and an
        // empty page must not replace rows the worker did list.
        const discoveredHidden = (context.grokHiddenBots?.length ?? 0) > (saved.grokHiddenBots?.length ?? 0);
        if (pageFound.length || (failure && !kept.length) || discoveredHidden) {
          found = pageFound;
          failure = null;
          adopted = true;
        } else if (isThrottled(pageFound)) pageSlow = throttleError();
      } catch (error) {
        rethrowCancel(error);
        keep(error);
        if (trace.length === beforePage) {
          trace.push({ status: 0, url: 'in-page', held: `in-page error: ${error?.message || String(error)}` });
        }
        // A throttle from the tab is the result. Restoring the worker's context must not clear it.
        if (slowedMessage(error)) pageSlow = error;
        // The tab is the live session, so whether it is signed in says more than whatever the worker ran into.
        else if (failure && (error?.signedOut || error?.signedIn)) failure = error;
      } finally {
        if (!adopted) restoreContext(context, saved);
        if (pageSlow) {
          context.rateLimited = true;
          failure = pageSlow;
        }
        if (tab.opened) await api.tabs.remove(tab.id).catch(() => {});
      }
    }
  }
  if (!found.length && failure) {
    if (!kept.length) throw failure;
    found = markIncomplete(annotate(
      kept,
      `listed ${kept.length} and stopped part way (${failure.message}), so later chats were not indexed`,
    ));
    if (slowedMessage(failure)) markThrottled(found);
  }
  scanner.settle?.(found, unread, retried, context);
  return found;
}

/**
 * A project list is swept only when that read reached the end. Chat lists are read twice, and
 * Orbiter is asked to remove what is missing only when both reads are complete and name the same
 * ids. The row store is what that removal edits.
 */
function slowedMessage(failure) {
  return isThrottleError(failure);
}

function scanNotes(...lists) {
  const seen = new Set();
  const notes = [];
  for (const list of lists) {
    for (const note of notesOf(list)) {
      if (seen.has(note)) continue;
      seen.add(note);
      notes.push(note);
    }
  }
  return notes;
}

async function readScanner(scanner, onProgress, context, check) {
  const first = await scan(scanner, onProgress, context, check);
  if (!scanner.confirm || isThrottled(first.found)) {
    // A 429 on the first read is the service asking to stop. The confirmation read would spend it again,
    // and a second list that came back clean would hide the throttle.
    return {
      ...first,
      notes: scanNotes(first.found),
      sweep: projectSweep(scanner.sweeps, first.found),
      reason: isIncomplete(first.found) ? 'the list stopped early, so nothing was removed.' : null,
    };
  }
  let second;
  try {
    second = await scan(scanner, onProgress, context, check);
  } catch (failure) {
    const trace = [...first.trace, ...(failure.trace ?? [])];
    rethrowCancel(Object.assign(failure, { trace }));
    return {
      found: first.found,
      notes: scanNotes(first.found),
      trace,
      sweep: null,
      reason: `a second read failed (${failure.message}), so nothing was removed.`,
    };
  }
  const decision = agreedChatSweep(scanner.confirm, first.found, second.found);
  return {
    found: decision.items,
    notes: scanNotes(first.found, decision.items),
    trace: [...first.trace, ...second.trace],
    sweep: decision.sweep,
    reason: decision.reason,
  };
}

async function rememberImport(state) {
  // Stop heartbeat writes before the terminal report is queued, so a late pulse cannot revive running: true.
  stopHeartbeat();
  await report(state);
  if (upgradeImportStamp(state)) await api.storage.local.set({ importEpoch: IMPORT_EPOCH });
  return state;
}

/**
 * `providers` limits the run. The upgrade catch-up passes `['grok']` so an already-paired
 * browser picks up Grok projects and bots without pairing again and without re-reading the others.
 */
export async function runImport(providers, options = {}) {
  if (running) return { running: true, skipped: true };
  running = true;
  startHeartbeat();
  const agreement = watchAgreement();
  let cancelled = false;
  try {
    if (!(await agreement.agreed())) {
      if (options.quiet) return { running: false, error: NOT_AGREED, skipped: true };
      throw Error(NOT_AGREED);
    }
    const port = await findOrbit();
    const { token } = await stored('token');
    if (!port || !token) {
      const message = !port ? 'Orbiter is not running.' : 'Pair this browser with Orbiter first.';
      // A catch-up must not wipe the last import report when Orbiter is closed.
      if (options.quiet) return { running: false, error: message, skipped: true };
      throw Error(message);
    }

    let added = 0;
    let skipped = 0;
    let linked = 0;
    let renamed = 0;
    let removed = 0;
    const problems = [];
    const counts = [];
    const trace = [];
    let appChoice;
    try {
      appChoice = await readApps(port, token);
    } catch (failure) {
      // A missing answer must not fall through to every scanner. An app that is off would be read.
      throw Error(`could not read which apps are on (${failure.message}). Nothing was imported.`);
    }
    if (appChoice?.apps) {
      for (const provider of NEW_CHATS) {
        if (providers && !providers.includes(provider.id)) continue;
        if (appChoice.apps[provider.id] === false) problems.push(`${provider.name} is off, so it was not read.`);
      }
    }
    let selected = scannersFor(appChoice?.apps);
    if (providers) selected = selected.filter(scanner => providers.includes(scanner.provider));
    const runnable = [];
    for (const scanner of selected) {
      const origins = scannerOrigins(scanner);
      let allowed = false;
      for (const origin of origins) {
        if (await api.permissions.contains({ origins: [origin] })) allowed = true;
      }
      if (allowed) runnable.push(scanner);
      else problems.push(`${scanner.label}: permission to read that list was not granted.`);
    }
    const runnableIds = new Set(runnable.map(scanner => scanner.id));
    const throttledProviders = new Set();
    const outcomes = [];
    // Always cover every scanner in SCANNERS so [chatgpt-*], [gemini-*], [copilot-*] are never silently absent.
    const skipReason = scanner => {
      if (providers && !providers.includes(scanner.provider)) {
        return 'skipped: not in this catch-up run';
      }
      if (appChoice?.apps?.[scanner.provider] === false) {
        const name = NEW_CHATS.find(provider => provider.id === scanner.provider)?.name ?? scanner.label;
        return `skipped: ${name} is off`;
      }
      if (!runnableIds.has(scanner.id)) return 'skipped: no permission';
      if (throttledProviders.has(scanner.provider)) {
        const name = NEW_CHATS.find(provider => provider.id === scanner.provider)?.name ?? scanner.label;
        return `skipped: ${name} asked to slow down`;
      }
      if (cancelled) return 'skipped: import was turned off';
      return 'skipped: this list was not read.';
    };
    const reportedTrace = () => coverImport(SCANNERS, trace, skipReason);
    const record = (scanner, result, counts = {}) => {
      const reasons = [];
      if (result?.reason) reasons.push(result.reason);
      if (counts.refused) reasons.push(counts.refused);
      if (counts.reason) reasons.push(counts.reason);
      outcomes.push({
        id: scanner.id,
        added: counts.added ?? 0,
        filed: counts.filed ?? 0,
        skipped: counts.skipped ?? 0,
        failed: counts.failed ?? 0,
        incomplete: Boolean(result && isIncomplete(result.found)),
        throttle: Boolean(counts.throttle || (result && isThrottled(result.found))),
        refused: Boolean(counts.refused),
        empty: Boolean(result && result.found.length === 0),
        reason: reasons.join(' ') || null,
        notes: result?.notes ?? [],
        accounts: Array.isArray(result?.found?.accounts) ? result.found.accounts : (counts.accounts ?? []),
      });
    };
    const seal = state => {
      const recorded = new Set(outcomes.map(outcome => outcome.id));
      return {
        ...state,
        report: buildImportReport({
          scanners: SCANNERS.map(scanner => ({ id: scanner.id, provider: scanner.provider, label: scanner.label })),
          providers: NEW_CHATS.map(provider => ({ id: provider.id, name: provider.name })),
          outcomes,
          skips: SCANNERS.filter(scanner => !recorded.has(scanner.id)).map(scanner => ({
            id: scanner.id,
            reason: skipReason(scanner),
          })),
        }),
      };
    };
    const grokWanted = !providers || providers.includes('grok');
    const grokOff = appChoice?.apps?.grok === false;
    const grokRan = new Map();
    if (!runnable.length) {
      if (problems.length) {
        const grok = !grokWanted ? undefined : grokOff ? 'off' : 'blocked';
        return await rememberImport(seal({
          running: false, added, skipped, linked, renamed, removed, counts, problems, trace: reportedTrace(), grok,
        }));
      }
      throw Error('Permission to read your chat lists was not granted.');
    }
    // Shared across the lists of one import: a project list often knows which chats belong to it.
    const context = newContext();
    const noteThrottle = scanner => {
      throttledProviders.add(scanner.provider);
      // The next provider has its own limit. Leaving this flag set would skip it as well.
      context.rateLimited = false;
      const name = NEW_CHATS.find(provider => provider.id === scanner.provider)?.name ?? scanner.label;
      problems.push(`${scanner.label}: ${name} asked to slow down. The other providers will still be imported.`);
    };
    for (const scanner of runnable) {
      if (throttledProviders.has(scanner.provider)) continue;
      const progress = extra =>
        report({ running: true, provider: scanner.label, added, skipped, linked, renamed, removed, ...extra });
      await progress({ found: 0 });
      // What Orbiter has saved from this list so far. It still counts when a later batch fails.
      let saved = null;
      try {
        const result = await readScanner(scanner, count => void progress({ found: count }), context, agreement.check);
        trace.push({ scanner: scanner.id, requests: result.trace });
        counts.push({ label: scanner.label, found: result.found.length });
        if (result.reason) problems.push(`${scanner.label}: ${result.reason}`);
        for (const note of result.notes ?? []) problems.push(`${scanner.label}: ${note}`);
        if (scanner.provider === 'grok') {
          grokRan.set(scanner.id, { failed: false, incomplete: isIncomplete(result.found) });
        }
        if (!result.found.length) {
          // A zero is never silent: it is the one thing that cannot be told apart from a bug.
          // An empty list that finished is still a finished read. One that stopped early already
          // has its own reason, and "nothing came back" would hide that.
          if (!isIncomplete(result.found) && !result.reason && !(result.notes?.length) && !isThrottled(result.found)) {
            problems.push(`${scanner.label}: nothing came back to import.`);
          }
          record(scanner, result);
          if (context.rateLimited || isThrottled(result.found)) noteThrottle(scanner);
          continue;
        }
        const sent = await sendInBatches(
          port,
          token,
          result.found,
          BATCH,
          batch => {
            saved = batch;
            void progress({
              found: result.found.length,
              sent: batch.sent,
              added: added + batch.added,
              skipped: skipped + batch.skipped,
              linked: linked + batch.linked,
              renamed: renamed + batch.renamed,
            });
          },
          result.sweep,
          agreement.check,
        );
        saved = null;
        added += sent.added;
        skipped += sent.skipped;
        linked += sent.linked;
        renamed += sent.renamed;
        removed += sent.removed;
        // A refused sweep is the one thing here the user has to hear about: the list read short,
        // so Orbiter is still showing entries the provider may no longer have.
        if (sent.refused) problems.push(`${scanner.label}: ${sent.refused}`);
        record(scanner, result, {
          added: sent.added,
          filed: sent.linked,
          skipped: sent.skipped,
          refused: sent.refused,
        });
        if (context.rateLimited || isThrottled(result.found)) noteThrottle(scanner);
      } catch (failure) {
        cancelled = failure.cancelled === true;
        added += saved?.added ?? 0;
        skipped += saved?.skipped ?? 0;
        linked += saved?.linked ?? 0;
        renamed += saved?.renamed ?? 0;
        if (scanner.provider === 'grok') grokRan.set(scanner.id, { failed: true, incomplete: true });
        trace.push({ scanner: scanner.id, requests: failure.trace ?? [] });
        problems.push(`${scanner.label}: ${failure.message}`);
        const noChats = /(?:has|have) no claude\.ai chats/.test(String(failure.message ?? ''));
        record(scanner, null, {
          added: saved?.added,
          filed: saved?.linked,
          skipped: saved?.skipped,
          failed: noChats || cancelled ? 0 : 1,
          reason: failure.message,
          throttle: slowedMessage(failure),
          accounts: failure.accounts,
        });
        if (cancelled) break;
        // A 429 or any other thrown error stays on this provider. Later providers still run.
        if (context.rateLimited || slowedMessage(failure)) noteThrottle(scanner);
      }
    }
    let grok;
    if (grokWanted) {
      const grokIds = SCANNERS.filter(scanner => scanner.provider === 'grok').map(scanner => scanner.id);
      const blocked = grokOff ? false : grokIds.some(id => !runnable.some(scanner => scanner.id === id));
      const unfinished = grokIds.some(id => {
        const outcome = grokRan.get(id);
        return !outcome || outcome.failed || outcome.incomplete;
      });
      grok = grokOff ? 'off' : blocked || unfinished ? 'failed' : 'done';
    }
    return await rememberImport(seal({
      running: false, added, skipped, linked, renamed, removed, counts, problems, trace: reportedTrace(), grok,
      ...(cancelled ? { error: TURNED_OFF } : {}),
    }));
  } catch (failure) {
    return await rememberImport({ running: false, error: failure.message });
  } finally {
    stopHeartbeat();
    agreement.close();
    running = false;
    if (pendingFullImport) {
      pendingFullImport = false;
      // One asked for before import was turned off would only replace this report with a refusal.
      if (!cancelled || await importAgreed()) void runImport();
    }
  }
}

export function registerImport() {
  void recoverAbandonedImport();
  onMessage('import', (_message, _sender, respond) => {
    const already = running;
    if (already) pendingFullImport = true;
    else void runImport();
    respond({ started: true, queued: already });
    return false;
  });
}
