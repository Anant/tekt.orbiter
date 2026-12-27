// Reads the newest page of a provider's lists while a tab on it is open, so a new chat can be found
// without pressing Import. Off until the person turns it on, and nothing is read before they have
// agreed to the import disclosure. This never opens that question; it waits for the answer.
//
// It is a small read, not a small import. Each page goes to Orbiter as it arrives, and the answer
// says whether anything on it was new, so no list of ids is kept here. The first page with nothing
// new ends that list. It has not seen the whole list, so it never asks Orbiter to remove anything.
//
// It works through the tab that is already open: no tab is opened, and the active Claude organization
// is not switched under someone who is using the page.
import { api, findOrbit, readApps, sendInBatches, stored } from '../orbit.js';
import { NEW_CHATS, SCANNERS, asker, isIncomplete, isThrottled, isThrottleError, newContext, notesOf } from '../providers.js';
import { cancelError } from '../providers/shared.js';
import { AUTO_IMPORT_KEY, AUTO_RUNS_KEY, autoImportOn, dueAt, waitAfter } from './auto-import-state.js';
import { agreedTo, importAgreed, watchAgreement } from './disclosure.js';
import { buildImportReport } from './import-report.js';
import { whileIdle } from './import.js';
import { signedOutProvider } from './link-state.js';
import { inPage } from './page.js';

const ALARM = 'auto-import';
const BATCH = 100;
/** Orbiter was closed or another import was running. Nothing was read, so this is not a full wait. */
const RETRY_MS = 5 * 60_000;
const STARTUP_MS = 60_000;
const REQUEST_MS = 30_000;

let switchedOff = false;

const scannersOf = id => SCANNERS.filter(scanner => scanner.provider === id);

/** Copilot is one provider on three sites. Every other provider is one. */
function sitesOf(id) {
  const [scanner] = scannersOf(id);
  return scanner.places ?? [{ host: new URL(scanner.origin).hostname, origin: scanner.origin }];
}

const HOSTS = new Set(NEW_CHATS.flatMap(({ id }) => sitesOf(id).map(site => site.host)));

function onProviderSite(url) {
  try {
    return HOSTS.has(new URL(url).hostname);
  } catch {
    return false;
  }
}

/** The signed-in tabs by provider, one for each site. A private window is never read unasked. */
async function openProviders() {
  const open = new Map();
  for (const { id } of NEW_CHATS) {
    const tabs = [];
    for (const { host, origin } of sitesOf(id)) {
      if (!(await api.permissions.contains({ origins: [origin] }))) continue;
      const tab = (await api.tabs.query({ url: origin })).find(entry =>
        typeof entry.id === 'number' && !entry.discarded && !entry.incognito && !signedOutProvider(entry.url));
      if (tab) tabs.push({ host, id: tab.id });
    }
    if (tabs.length) open.set(id, tabs);
  }
  return open;
}

async function savedRuns() {
  return (await stored(AUTO_RUNS_KEY))[AUTO_RUNS_KEY] ?? {};
}

async function saveRuns(changes) {
  await api.storage.local.set({ [AUTO_RUNS_KEY]: { ...(await savedRuns()), ...changes } });
}

async function schedule(open) {
  const now = Date.now();
  const runs = await savedRuns();
  const next = Math.min(...[...open.keys()].map(id => dueAt(runs[id], now)));
  await api.alarms.create(ALARM, { when: next > now ? next : now + RETRY_MS });
}

/** A page that never answers would otherwise hold up the Import button as well. */
function inTime(request) {
  let timer;
  const late = new Promise((_, reject) => {
    timer = setTimeout(() => reject(Error('that page did not answer.')), REQUEST_MS);
  });
  return Promise.race([request, late]).finally(() => clearTimeout(timer));
}

async function readProvider(provider, tabs, port, token, check) {
  const scanners = scannersOf(provider.id);
  const context = newContext();
  const outcomes = [];
  let throttled = false;
  let stopped = false;
  let outcome;
  context.savePage = async items => {
    if (!items.length) return false;
    const before = { added: outcome.added, filed: outcome.filed, skipped: outcome.skipped };
    try {
      const sent = await sendInBatches(port, token, items, BATCH, saved => {
        outcome.added = before.added + saved.added;
        outcome.filed = before.filed + saved.linked;
        outcome.skipped = before.skipped + saved.skipped;
      }, undefined, check);
      return sent.added > 0;
    } catch (failure) {
      // A scanner works around a site that fails. Orbiter not saving is not that, so it ends the run.
      throw failure.cancelled ? failure : cancelError(failure.message);
    }
  };
  for (const scanner of scanners) {
    if (throttled || stopped) break;
    const reasons = [];
    outcome = { id: scanner.id, added: 0, filed: 0, skipped: 0, failed: 0, notes: [] };
    outcomes.push(outcome);
    for (const tab of tabs) {
      const page = inPage(tab.id);
      // Only the request. The hooks on it are the ones that switch the Claude organization.
      const ask = asker((...request) => inTime(page(...request)), [], scanner.signIn, check);
      if (scanner.places) ask.host = tab.host;
      try {
        const found = await scanner.scan(ask, () => {}, context);
        outcome.notes.push(...notesOf(found));
        if (isIncomplete(found)) outcome.incomplete = true;
        throttled = isThrottled(found);
      } catch (failure) {
        stopped = failure.cancelled === true;
        if (!stopped) outcome.failed = 1;
        throttled = isThrottleError(failure);
        if (!throttled) reasons.push(failure.message);
      }
      if (throttled) reasons.push(`${provider.name} asked to slow down, so the rest was not read.`);
      if (throttled || stopped) break;
    }
    outcome.throttle = throttled;
    outcome.reason = reasons.join(' ') || null;
  }
  const done = new Set(outcomes.map(entry => entry.id));
  const { rows } = buildImportReport({
    // A stop is not a list that failed, so the ones it left out are not in the report.
    scanners: stopped ? scanners.filter(scanner => done.has(scanner.id)) : scanners,
    providers: [provider],
    outcomes,
    skips: scanners.filter(scanner => !done.has(scanner.id)).map(scanner => ({
      id: scanner.id,
      reason: throttled ? `skipped: ${provider.name} asked to slow down` : 'skipped: this list was not read.',
    })),
  });
  return { rows: rows.filter(row => !row.unsupported), throttled, stopped };
}

async function readDue(due, open, importWaiting) {
  const agreement = watchAgreement();
  switchedOff = false;
  const check = async () => {
    await agreement.check();
    if (switchedOff || !(await autoImportOn())) throw cancelError('automatic import was turned off.');
    if (importWaiting()) throw cancelError('Import was pressed, and it reads everything.');
  };
  try {
    const port = await findOrbit();
    const { token } = await stored('token');
    if (!port || !token) return;
    const { apps } = await readApps(port, token);
    // Written before anything is read. A worker the browser ends part way must not start over at once.
    const runs = await savedRuns();
    const nextAt = Date.now() + waitAfter(0);
    await saveRuns(Object.fromEntries(due.map(id => [id, { ...runs[id], nextAt }])));
    await schedule(open);
    for (const id of due) {
      if (apps[id] === false) continue;
      const provider = NEW_CHATS.find(entry => entry.id === id);
      const { rows, throttled, stopped } = await readProvider(provider, open.get(id), port, token, check);
      const at = Date.now();
      const throttles = throttled ? (runs[id]?.throttles ?? 0) + 1 : 0;
      await saveRuns({ [id]: { at, nextAt: at + waitAfter(throttles), throttles, rows } });
      if (stopped) return;
    }
  } finally {
    agreement.close();
  }
}

async function importDue() {
  const allowed = (await importAgreed()) && (await autoImportOn());
  const open = allowed ? await openProviders() : new Map();
  if (!open.size) {
    await api.alarms.clear(ALARM);
    return;
  }
  const now = Date.now();
  const runs = await savedRuns();
  const due = [...open.keys()].filter(id => dueAt(runs[id], now) <= now);
  try {
    if (due.length) await whileIdle(importWaiting => readDue(due, open, importWaiting));
  } finally {
    await schedule(open);
  }
}

export function registerAutoImport() {
  // One at a time, so two tabs that finish loading together are one read.
  let last = Promise.resolve();
  const look = () => {
    last = last.then(importDue).catch(failure => {
      console.warn(`Orbiter Link: automatic import did not run. ${failure?.message ?? failure}`);
    });
  };
  api.tabs.onUpdated?.addListener((_id, change, tab) => {
    if ((change.status === 'complete' || change.url) && onProviderSite(tab?.url)) look();
  });
  api.alarms?.onAlarm.addListener(alarm => { if (alarm.name === ALARM) look(); });
  // Later, and not now: the catch-up after an update starts on these too, and only one import runs.
  const soon = () => { void api.alarms?.create(ALARM, { when: Date.now() + STARTUP_MS }); };
  api.runtime.onInstalled?.addListener(soon);
  api.runtime.onStartup?.addListener(soon);
  api.storage.onChanged?.addListener((changes, area) => {
    if (area !== 'local') return;
    if (changes[AUTO_IMPORT_KEY]) {
      if (changes[AUTO_IMPORT_KEY].newValue?.on !== true) switchedOff = true;
      look();
    }
    if (changes.importConsent && agreedTo(changes.importConsent.newValue)) look();
  });
}
