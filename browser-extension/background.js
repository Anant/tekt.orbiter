// Runs the history import. It lives here rather than in the popup because a popup is torn down the
// moment it loses focus, and a full scan takes longer than that.
//
// Each provider is read twice at most. The first attempt fetches from this page, which carries the
// host permission's cookies and is enough for most endpoints. If that finds nothing, the same scan
// runs again inside a tab on the provider, where the requests are same-origin with the signed-in
// session exactly as the site makes them. Whichever attempt finds something wins, every request is
// recorded, and one provider failing never costs another one's history.
import { api, findOrbit, readApps, sendInBatches, stored } from './orbit.js';
import { GROK_ROSTER_HELLO, IMPORT_EPOCH, NEW_CHATS, SCANNERS, agreedChatSweep, asker, coverImport, grokRosterStep, isClaudeOrgId, isIncomplete, isThrottled, isThrottleError, newContext, notesOf, projectSweep, restoreContext, scannersFor, snapshotContext, upgradeImportStamp } from './providers.js';

const BATCH = 100;
const REQUEST_MS = 20000;
const TAB_READY_MS = 20000;
let running = false;
let pendingFullImport = false;

async function report(state) {
  await api.storage.local.set({ import: { ...state, at: Date.now() } });
}

function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

/**
 * The sidebar's bot roster. The service worker holds the grok.com cookies once that host
 * permission is granted. Frames are the page's hello, then `bot.roster`.
 */
function readGrokRoster(url) {
  const timeoutMs = 15000;
  return new Promise((resolve, reject) => {
    let socket;
    let sent = false;
    let settled = false;
    const finish = (error, data) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try { socket?.close(); } catch { /* The socket may already be closed. */ }
      if (error) reject(error);
      else resolve({ status: 200, data });
    };
    const noResponseError = message => Object.assign(Error(message), { noResponse: true });
    const timer = setTimeout(() => finish(noResponseError('grok.com did not answer the bot list.')), timeoutMs);
    try {
      socket = new WebSocket(url);
    } catch (failure) {
      const error = failure instanceof Error ? failure : Error('Open grok.com, sign in, and try again.');
      error.noResponse = true;
      finish(error);
      return;
    }
    socket.onopen = () => {
      socket.send(JSON.stringify(GROK_ROSTER_HELLO));
    };
    socket.onmessage = event => {
      if (typeof event.data !== 'string') return;
      let frame;
      try { frame = JSON.parse(event.data); } catch { return; }
      const step = grokRosterStep(frame, sent);
      sent = step.sent;
      if (step.send) socket.send(JSON.stringify(step.send));
      if (step.error) finish(Object.assign(Error(step.error), { noResponse: false }));
      else if (step.done) finish(null, step.done);
    };
    socket.onerror = () => finish(noResponseError('Open grok.com, sign in, and try again.'));
    socket.onclose = () => { if (!settled) finish(noResponseError('Open grok.com, sign in, and try again.')); };
  });
}

/** A request from this page: the extension's own origin, with the granted host permission's cookies. */
async function direct(url, headers, body) {
  if (url.startsWith('wss://')) return readGrokRoster(url);
  const response = await fetch(url, {
    method: body ? 'POST' : 'GET',
    credentials: 'include',
    headers: { Accept: body ? '*/*' : 'application/json', ...headers },
    body: body || undefined,
    signal: AbortSignal.timeout(REQUEST_MS),
  });
  const text = await response.text();
  return { status: response.status, data: parse(text), text };
}

/**
 * claude.ai answers chat and project lists for the organization in `lastActiveOrg`.
 * A second organization, including a team one the account can open, otherwise 403s while the
 * active one reads to the end. The cookie is set from a claude.ai page — the extension fetch
 * cannot write it — and put back when the Claude lists are done. The value is an organization
 * uuid and nothing else, so it cannot become a second cookie attribute.
 */
let claudeOrgRestore;

async function writeClaudeOrg(uuid) {
  if (uuid !== '' && !isClaudeOrgId(uuid)) return null;
  const tab = await providerTab({ origin: 'https://claude.ai/*', home: 'https://claude.ai/new' });
  if (!tab) return null;
  try {
    const [injected] = await api.scripting.executeScript({
      target: { tabId: tab.id },
      args: [uuid],
      func: id => {
        const read = () => {
          const match = document.cookie.match(/(?:^|;\s*)lastActiveOrg=([^;]*)/);
          if (!match) return '';
          try {
            return decodeURIComponent(match[1]);
          } catch {
            return match[1];
          }
        };
        const previous = read();
        // Host-only. A domain cookie written beside it would still be there after the value
        // is put back, and the browser can send both.
        const row = id
          ? `lastActiveOrg=${encodeURIComponent(id)}; path=/; max-age=31536000; Secure; SameSite=Lax`
          : 'lastActiveOrg=; path=/; max-age=0';
        if (id && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id)) {
          return { previous, now: previous };
        }
        document.cookie = row;
        return { previous, now: read() };
      },
    });
    return injected?.result ?? null;
  } catch {
    return null;
  } finally {
    if (tab.opened) await api.tabs.remove(tab.id).catch(() => {});
  }
}

async function activateClaudeOrg(uuid) {
  if (!isClaudeOrgId(uuid)) return false;
  const result = await writeClaudeOrg(uuid);
  if (!result || result.now !== uuid) return false;
  if (claudeOrgRestore === undefined) claudeOrgRestore = result.previous;
  return true;
}

async function finishClaudeOrg() {
  if (claudeOrgRestore === undefined) return;
  const previous = claudeOrgRestore;
  if (previous !== '' && !isClaudeOrgId(previous)) {
    claudeOrgRestore = undefined;
    return;
  }
  const result = await writeClaudeOrg(previous);
  const restored = previous === '' ? result?.now === '' : result?.now === previous;
  // Keep the saved value when the write does not stick, so the next Claude list can try again.
  if (restored) claudeOrgRestore = undefined;
}

direct.activateOrg = activateClaudeOrg;
direct.finishOrg = finishClaudeOrg;

/** The same request, run inside a tab on the provider, so it is same-origin with the live session. */
function inPage(tabId) {
  const request = async (url, headers, body) => {
    if (url.startsWith('wss://')) {
      const results = await api.scripting.executeScript({
        target: { tabId },
        args: [url],
        // Isolated world (no world: MAIN, which Firefox MV3 does not support).
        // Prefer Firefox's content.WebSocket when available so the page's cookie jar is used.
        func: async target => {
          const timeoutMs = 15000;
          const Socket = typeof content !== 'undefined' && typeof content.WebSocket === 'function'
            ? content.WebSocket
            : WebSocket;
          const step = (frame, sent) => {
            if (!frame || typeof frame !== 'object') return { send: null, done: null, sent, error: null };
            if (frame.method === 'ping') {
              const ts = typeof frame.ts_ms === 'number' ? frame.ts_ms : Date.now();
              return { send: { method: 'pong', ts_ms: ts }, done: null, sent, error: null };
            }
            if (Object.prototype.hasOwnProperty.call(frame, 'connection_id') && !sent) {
              return {
                send: { jsonrpc: '2.0', id: '1', method: 'bot.roster', params: {} },
                done: null,
                sent: true,
                error: null,
              };
            }
            if (String(frame.id ?? '') === '1' && ('result' in frame || 'error' in frame)) {
              if (frame.error) return { send: null, done: null, sent, error: 'grok.com refused the bot list.' };
              return { send: null, done: frame.result, sent, error: null };
            }
            return { send: null, done: null, sent, error: null };
          };
          return await new Promise(resolve => {
            let socket;
            let sent = false;
            let settled = false;
            const finish = (error, data, refused = false) => {
              if (settled) return;
              settled = true;
              clearTimeout(timer);
              try { socket?.close(); } catch { /* already closed */ }
              if (error) resolve({ status: 0, failure: String(error?.message ?? error), refused });
              else resolve({ status: 200, data });
            };
            const timer = setTimeout(() => finish(Error('grok.com did not answer the bot list.')), timeoutMs);
            try {
              socket = new Socket(target);
            } catch (failure) {
              finish(failure instanceof Error ? failure : Error('Open grok.com, sign in, and try again.'));
              return;
            }
            socket.onopen = () => {
              socket.send(JSON.stringify({ protocol_version: '1.0.0', kind: 'bot_client' }));
            };
            socket.onmessage = event => {
              if (typeof event.data !== 'string') return;
              let frame;
              try { frame = JSON.parse(event.data); } catch { return; }
              const next = step(frame, sent);
              sent = next.sent;
              if (next.send) socket.send(JSON.stringify(next.send));
              if (next.error) finish(Error(next.error), null, true);
              else if (next.done) finish(null, next.done);
            };
            socket.onerror = () => finish(Error('Open grok.com, sign in, and try again.'));
            socket.onclose = () => { if (!settled) finish(Error('Open grok.com, sign in, and try again.')); };
          });
        },
      });
      const injected = Array.isArray(results) ? results[0] : null;
      const result = injected?.result;
      if (!result || result.status === 0) {
        const error = Error(result?.failure || 'Open grok.com, sign in, and try again.');
        error.noResponse = !result?.refused;
        throw error;
      }
      return result;
    }
    const results = await api.scripting.executeScript({
      target: { tabId },
      args: [url, headers ?? {}, body ?? null],
      // Isolated world (no world: MAIN). On Firefox, content.fetch sends the page's
      // same-origin cookies and Total Cookie Protection jar; Chrome uses fetch directly.
      func: async (target, extra, posted) => {
        const init = {
          method: posted ? 'POST' : 'GET',
          credentials: 'include',
          headers: { Accept: posted ? '*/*' : 'application/json', ...extra },
          body: posted || undefined,
        };
        const run = async fn => {
          const response = await fn(target, init);
          return { status: response.status, text: await response.text() };
        };
        try {
          if (typeof content !== 'undefined' && typeof content.fetch === 'function') {
            try {
              return await run(content.fetch.bind(content));
            } catch {
              // Fall back to the isolated-world fetch if content.fetch rejects.
            }
          }
          return await run(fetch);
        } catch (failure) {
          return { status: 0, text: '', failure: String(failure?.message ?? failure) };
        }
      },
    });
    const injected = Array.isArray(results) ? results[0] : null;
    const result = injected?.result;
    if (!result || result.status === 0) {
      throw Error(result?.failure || 'that page could not be reached.');
    }
    return { status: result.status, data: parse(result.text), text: result.text };
  };
  request.activateOrg = activateClaudeOrg;
  request.finishOrg = finishClaudeOrg;
  return request;
}

function sleep(ms) {
  return new Promise(resolve => setTimeout(resolve, ms));
}

/** A tab already on the provider, or a background one opened for the attempt and closed after. */
async function providerTab(scanner) {
  let open = [];
  try {
    open = await api.tabs.query({ url: scanner.origin });
  } catch {
    open = [];
  }
  const usable = open.find(tab => typeof tab.id === 'number' && !tab.discarded);
  if (usable) return { id: usable.id, opened: false };
  let created;
  try {
    created = await api.tabs.create({ url: scanner.home, active: false });
  } catch {
    return null;
  }
  if (typeof created?.id !== 'number') return null;
  for (let waited = 0; waited < TAB_READY_MS; waited += 400) {
    await sleep(400);
    const tab = await api.tabs.get(created.id).catch(() => null);
    if (!tab) return null;
    if (tab.status === 'complete') break;
  }
  return { id: created.id, opened: true };
}

/** Reads one provider list, falling back to the in-page attempt when this page finds nothing. */
async function scan(scanner, onProgress, context) {
  const trace = [];
  let found = [];
  let failure = null;
  try {
    found = await scanner.scan(asker(direct, trace, scanner.signIn), onProgress, context);
  } catch (error) {
    failure = error;
  }
  // A 429 is the service asking to stop. Retrying it in the page, or walking the next list, spends the same limit.
  if (!found.length && !slowedMessage(failure)) {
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
        const pageFound = await scanner.scan(asker(inPage(tab.id), trace, scanner.signIn), onProgress, context);
        // The page is the signed-in session. An empty list from it is an answer, including when
        // the worker failed first (the bot socket needs wss, which an older grant may not have)
        // or when the tab discovered hidden Grok bots that aren't saved as bot rows themselves.
        // A page that throws must not replace a worker read that already finished empty.
        const discoveredHidden = (context.grokHiddenBots?.length ?? 0) > (saved.grokHiddenBots?.length ?? 0);
        if (pageFound.length || failure || discoveredHidden) {
          found = pageFound;
          failure = null;
          adopted = true;
        }
      } catch (error) {
        if (trace.length === beforePage) {
          trace.push({ status: 0, url: 'in-page', held: `in-page error: ${error?.message || String(error)}` });
        }
        // A throttle from the tab is the result. Restoring the worker's context must not clear it.
        if (slowedMessage(error)) pageSlow = error;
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
  if (!found.length && failure) throw Object.assign(failure, { trace });
  return { found, trace };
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

async function readScanner(scanner, onProgress, context) {
  const first = await scan(scanner, onProgress, context);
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
    second = await scan(scanner, onProgress, context);
  } catch (failure) {
    return {
      found: first.found,
      notes: scanNotes(first.found),
      trace: [...first.trace, ...(failure.trace ?? [])],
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
  await report(state);
  if (upgradeImportStamp(state)) await api.storage.local.set({ importEpoch: IMPORT_EPOCH });
  return state;
}

/**
 * `providers` limits the run. The upgrade catch-up passes `['grok']` so an already-paired
 * browser picks up Grok projects and bots without pairing again and without re-reading the others.
 */
async function runImport(providers, options = {}) {
  if (running) return { running: true, skipped: true };
  running = true;
  try {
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
      if (await api.permissions.contains({ origins: [scanner.origin] })) runnable.push(scanner);
      else problems.push(`${scanner.label}: permission to read that list was not granted.`);
    }
    const runnableIds = new Set(runnable.map(scanner => scanner.id));
    let halted = '';
    // Always cover every scanner in SCANNERS so [chatgpt-*], [gemini-*], [copilot-*] are never silently absent.
    const reportedTrace = () => coverImport(SCANNERS, trace, scanner => {
      if (providers && !providers.includes(scanner.provider)) {
        return 'skipped: not in this catch-up run';
      }
      if (appChoice?.apps?.[scanner.provider] === false) {
        const name = NEW_CHATS.find(provider => provider.id === scanner.provider)?.name ?? scanner.label;
        return `skipped: ${name} is off`;
      }
      if (!runnableIds.has(scanner.id)) return 'skipped: no permission';
      if (halted) return `skipped: ${halted}`;
      return 'skipped: this list was not read.';
    });
    const grokWanted = !providers || providers.includes('grok');
    const grokOff = appChoice?.apps?.grok === false;
    const grokRan = new Map();
    if (!runnable.length) {
      if (problems.length) {
        const grok = !grokWanted ? undefined : grokOff ? 'off' : 'blocked';
        return await rememberImport({
          running: false, added, skipped, linked, renamed, removed, counts, problems, trace: reportedTrace(), grok,
        });
      }
      throw Error('Permission to read your chat lists was not granted.');
    }
    // Shared across the lists of one import: a project list often knows which chats belong to it.
    const context = newContext();
    for (const scanner of runnable) {
      const progress = extra =>
        report({ running: true, provider: scanner.label, added, skipped, linked, renamed, removed, ...extra });
      await progress({ found: 0 });
      try {
        const result = await readScanner(scanner, count => void progress({ found: count }), context);
        trace.push({ scanner: scanner.id, requests: result.trace });
        counts.push({ label: scanner.label, found: result.found.length });
        if (result.reason) problems.push(`${scanner.label}: ${result.reason}`);
        for (const note of result.notes ?? []) problems.push(`${scanner.label}: ${note}`);
        if (scanner.provider === 'grok') {
          grokRan.set(scanner.id, { failed: false, incomplete: isIncomplete(result.found) });
        }
        if (!result.found.length) {
          // A zero is never silent: it is the one thing that cannot be told apart from a bug.
          // An empty list that finished is still a finished read.
          problems.push(`${scanner.label}: nothing came back to import.`);
          continue;
        }
        const sent = await sendInBatches(
          port,
          token,
          result.found,
          BATCH,
          batch =>
            void progress({
              found: result.found.length,
              sent: batch.sent,
              added: added + batch.added,
              skipped: skipped + batch.skipped,
              linked: linked + batch.linked,
              renamed: renamed + batch.renamed,
            }),
          result.sweep,
        );
        added += sent.added;
        skipped += sent.skipped;
        linked += sent.linked;
        renamed += sent.renamed;
        removed += sent.removed;
        // A refused sweep is the one thing here the user has to hear about: the list read short,
        // so Orbiter is still showing entries the provider may no longer have.
        if (sent.refused) problems.push(`${scanner.label}: ${sent.refused}`);
        if (context.rateLimited || isThrottled(result.found)) {
          context.rateLimited = true;
          problems.push('That service asked to slow down, so the rest of the import was not read.');
          halted = 'an earlier service asked to slow down, so this list was not read.';
          break;
        }
      } catch (failure) {
        if (scanner.provider === 'grok') grokRan.set(scanner.id, { failed: true, incomplete: true });
        trace.push({ scanner: scanner.id, requests: failure.trace ?? [] });
        problems.push(`${scanner.label}: ${failure.message}`);
        // The list may already have recorded a throttle, then the save of those rows failed.
        // That save error is still reported. It does not start the next list.
        if (context.rateLimited || slowedMessage(failure)) {
          context.rateLimited = true;
          problems.push('That service asked to slow down, so the rest of the import was not read.');
          halted = 'an earlier service asked to slow down, so this list was not read.';
          break;
        }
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
    return await rememberImport({
      running: false, added, skipped, linked, renamed, removed, counts, problems, trace: reportedTrace(), grok,
    });
  } catch (failure) {
    return await rememberImport({ running: false, error: failure.message });
  } finally {
    running = false;
    if (pendingFullImport) {
      pendingFullImport = false;
      void runImport();
    }
  }
}

/**
 * An upgrade from a build that only indexed Grok chats. The pairing token already in this
 * browser is what the import uses. Nothing here opens pairing or replaces the token.
 */
let catchUp = null;
function scheduleGrokCatchUp() {
  catchUp ??= (async () => {
    const saved = await stored(['token', 'importEpoch']);
    if (typeof saved.token !== 'string' || !saved.token || saved.importEpoch === IMPORT_EPOCH) return;
    await runImport(['grok'], { quiet: true });
  })().finally(() => { catchUp = null; });
  return catchUp;
}

api.runtime.onInstalled?.addListener(details => {
  if (details?.reason === 'update') void scheduleGrokCatchUp();
});
api.runtime.onStartup?.addListener(() => { void scheduleGrokCatchUp(); });

api.runtime.onMessage.addListener((message, _sender, respond) => {
  if (message?.type === 'import') {
    const already = running;
    if (already) pendingFullImport = true;
    else void runImport();
    respond({ started: true, queued: already });
  } else if (message?.type === 'import-if-due') {
    void scheduleGrokCatchUp();
    respond({ started: true });
  }
  return false;
});
