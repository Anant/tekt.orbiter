// Saves the current conversation into Orbiter's loopback companion service, and starts a one-off
// import of everything already in your history. Works unchanged in Chrome, Edge and Firefox.
// panel.html, the docked rail, loads this file too: `rail` is null in the popup.
import { api, ORBIT_ORIGINS, findOrbit, linkUrl, readApps, searchChats, sendChats, stored } from './orbit.js';
import { DISCLOSURE, PRIVACY_POLICY_URL, agreeToImport, agreedTo, importAgreed, turnImportOff } from './background/disclosure.js';
import { AUTO_IMPORT_KEY, AUTO_RUNS_KEY, autoImportLines, autoImportOn, setAutoImport } from './background/auto-import-state.js';
import { visibleImportLines, formatImportReport } from './background/import-report.js';
import { importIsLive, staleImportState } from './background/import-lock.js';
import { linkSurfaceState, signedOutProvider } from './background/link-state.js';
import { SURFACE_KEY, openPanel, panelKind } from './background/surface.js';
import { NEW_CHATS, NOT_INDEXED, copilotChatUrl, findProviders, importSummary, providerMark, scanOrigins, scannerOrigins, scannersFor } from './providers.js';
import { splitFindPrompt, withoutHandoff } from './prime.js';
import { contextKey, pickedContext, previewContext, previewLines, releaseContext, togglePicked } from './index-context.js';
import { drainSaves, holdSave } from './queue.js';
import { bodyOf, queuedRenameCount, renameSummary } from './renames.js';
import { DEFAULT_PROVIDER_KEY, launchList, grantProvidersLabel, isRecentList, missingHostOrigins, openPopup, refreshBridge, sameQuery, selectionAfterApps, sendVoiceRequest, withDefaultProvider } from './open.js';
import { PANEL_REFRESH_MS, SETUP_KEY, createRail, draftKey, fieldForTab, isDraftKey, tellSliver, watchBrowser } from './panel.js';
import { wireSliver } from './sliver-settings.js';
import { chatsOfShelf, groupProjectMatches } from './virtual-projects.js';

const el = id => document.querySelector(`#${id}`);
const [title, message, statusText, dot, queueHint, progress, diagnostics] =
  ['title', 'message', 'status-text', 'dot', 'queue', 'progress', 'diagnostics'].map(el);
const [saveButton, pairButton, connectButton, grantProvidersButton, importButton, reportButton, retryButton, signInButton] =
  ['save', 'pair', 'connect', 'grant-providers', 'import', 'report', 'retry', 'sign-in'].map(el);

let current = null; // The saveable conversation in the active tab, if any.
let port = null;    // Where Orbiter answered.
let token = null;   // Pairing token, once this browser is paired.
let polling = null;
let autoLines = []; // What automatic import last did, for the report.
let missingOrigins = []; // Provider host permissions not yet granted (opt-in on Firefox MV3).
const rail = document.body?.dataset?.surface === 'panel' ? createRail(el, showTab) : null;

/**
 * Mirrors the provider rules in `src/providers.mjs`; Orbiter validates again before saving.
 * Web chats only: Claude Code and Codex are local coding tools, launched from Orbiter itself.
 */
function conversation(tab) {
  const url = new URL(tab.url);
  const provider =
    url.hostname === 'claude.ai' ? 'claude'
    : url.hostname === 'chatgpt.com' ? 'chatgpt'
    : url.hostname === 'grok.com' ? 'grok'
    : url.hostname === 'gemini.google.com' ? 'gemini'
    : ['copilot.com', 'm365.cloud.microsoft', 'copilot.microsoft.com'].includes(url.hostname) ? 'copilot'
    : null;
  if (url.protocol !== 'https:' || url.username || url.password || url.port || !provider) {
    throw Error('Open a conversation on Claude, ChatGPT, Grok, Gemini, or Copilot first.');
  }
  if (url.pathname.startsWith('/code') || url.pathname.startsWith('/codex')) {
    throw Error('Orbiter saves web chats. Claude Code and Codex are launched from Orbiter itself.');
  }
  if (provider === 'copilot') {
    const saved = copilotChatUrl(url.pathname, url.hostname);
    if (!saved) throw Error('Open a Copilot conversation first.');
    return { url: saved, provider, hostname: url.hostname };
  }
  return { url: withoutHandoff(url.href), provider, hostname: url.hostname };
}

function setStatus(text, state) {
  dot.title = statusText.textContent = text;
  dot.className = `dot ${state}`;
  paintSetup();
}

// The panel's Settings repeats every setup step. The toolbar opens the panel by default, so there
// is no popup to send a new person to, and a step that lived only in the popup was a dead end (#394).
const setup = Object.fromEntries(['state', 'connect', 'pair', 'pair-how', 'retry', 'grant', 'voice'].map(id => [id, el(`set-${id}`)]));
let setupOpened = false;
let setupDismissed = false;

function paintSetup() {
  if (!setup.state) return;
  setup.state.textContent = statusText.textContent;
  // `hidden` is only ever set to false to show one of these, so anything else is hidden.
  for (const [copy, source] of [[setup.connect, connectButton], [setup.pair, pairButton], [setup.retry, retryButton], [setup.grant, grantProvidersButton]]) {
    copy.hidden = source?.hidden !== false;
    copy.disabled = source?.disabled === true;
    if (source?.textContent) copy.textContent = source.textContent;
  }
  setup['pair-how'].hidden = setup.pair.hidden;
  const needed = !setup.connect.hidden || !setup.pair.hidden;
  // Opened for the person once, and closed again only if this is what opened it.
  if (needed && !setupOpened && !setupDismissed && el('options').hidden !== false) {
    setupOpened = true;
    showOptions(true);
  } else if (!needed && setupOpened && port && token) {
    setupOpened = false;
    showOptions(false);
  }
}

function showQueue(count) {
  queueHint.hidden = count === 0;
  queueHint.textContent = count === 1
    ? '1 chat is waiting for Orbiter. It will be sent when Orbiter is running.'
    : `${count} chats are waiting for Orbiter. They will be sent when Orbiter is running.`;
}

/** Sends anything that was saved while Orbiter was closed. */
async function flush() {
  if (!token || !port) return { sent: 0 };
  try {
    const { sent, waiting } = await drainSaves(items => sendChats(port, token, items));
    if (!sent) return { sent };
    showQueue(waiting);
    message.textContent = sent === 1
      ? 'Sent the chat that was waiting for Orbiter.'
      : `Sent ${sent} chats that were waiting for Orbiter.`;
    return { sent };
  } catch {
    // Left in the queue for the next attempt.
    return { sent: 0 };
  }
}

function fillLines(node, lines) {
  node.replaceChildren();
  lines.forEach((line, index) => {
    if (index) node.append(document.createElement('br'));
    node.append(document.createTextNode(line));
  });
}

/** The report a person can paste back when an import does not do what they expected. */
function reportText(state) {
  const lines = [
    `Orbiter import ${new Date(state.at ?? Date.now()).toISOString()}`,
    ...formatImportReport(state.report),
    `added ${state.added ?? 0}, already saved ${state.skipped ?? 0}, filed ${state.linked ?? 0}`,
  ];
  const listed = importSummary(state.counts);
  if (listed) lines.push(`listed ${listed}`);
  if (state.error) lines.push(`stopped: ${state.error}`);
  lines.push(`renamed ${state.renamed ?? 0}, removed ${state.removed ?? 0}`);
  for (const problem of state.problems ?? []) lines.push(`problem: ${problem}`);
  for (const { scanner, requests } of state.trace ?? []) {
    lines.push(`[${scanner}]`);
    for (const request of requests) {
      lines.push(`  ${request.status} ${request.url} -> ${request.held}`);
    }
  }
  lines.push(NOT_INDEXED);
  return lines.join('\n');
}

function liveImport(state) {
  if (!state?.running) return state;
  if (importIsLive(state)) return state;
  const recovered = staleImportState(state);
  void api.storage.local.set({ import: recovered });
  return recovered;
}

function renderImport(state) {
  state = liveImport(state);
  if (!state) return;
  progress.hidden = false;
  if (state.running) {
    const sent = state.sent ? `, ${state.sent} sent` : '';
    progress.textContent = `Reading ${state.provider}: ${state.found} found${sent}…`;
    importButton.disabled = true;
    reportButton.hidden = true;
    return;
  }
  importButton.disabled = false;
  if (polling) { clearInterval(polling); polling = null; }
  const lines = visibleImportLines(state);
  if (lines.length) {
    fillLines(progress, lines);
  } else if (state.error) {
    progress.textContent = `Import stopped: ${state.error}`;
  } else {
    const listed = importSummary(state.counts);
    const problems = state.problems?.length ? ` ${state.problems.join(' ')}` : '';
    const filed = state.linked ? ` Filed ${state.linked} under their projects.` : '';
    // Orbiter shows what is there now, so a rename and a removal are results, not footnotes.
    const renamed = state.renamed ? ` Renamed ${state.renamed}.` : '';
    const removed = state.removed ? ` Removed ${state.removed} no longer on the service.` : '';
    progress.textContent =
      `Imported ${state.added} chats and projects, ${state.skipped} already saved.`
      + `${listed ? ` Listed ${listed}.` : ''}${filed}${renamed}${removed}${problems}`;
  }
  // The counts are how a person tells a finished import from one that should be run again.
  reportButton.hidden = !(autoLines.length || state.error || state.problems?.length || state.report?.rows?.length);
  reportButton.dataset.report = reportText(state);
}

function watchImport() {
  if (polling) clearInterval(polling);
  polling = setInterval(async () => renderImport((await stored('import')).import), 600);
}

let signedOut = null;
let bridgeSettled = false;

function paintLinkState() {
  if (!bridgeSettled) return { kind: 'looking' };
  if (connectButton && connectButton.hidden === false) {
    if (retryButton) retryButton.hidden = true;
    if (signInButton) signInButton.hidden = true;
    // The rail's status line is one short row, and this is the first thing a new person has to read.
    if (rail) findHint.textContent = statusText.textContent;
    paintSetup();
    return { kind: 'permission' };
  }
  const state = linkSurfaceState({ port, token, signedOut: port && token ? signedOut : null });
  if (retryButton) retryButton.hidden = state.kind !== 'offline';
  if (signInButton) {
    signInButton.hidden = state.kind !== 'signed-out';
    if (state.kind === 'signed-out') {
      signInButton.textContent = state.actionLabel;
      signInButton.dataset.url = state.provider?.url ?? '';
    }
  }
  if (state.kind === 'offline' || state.kind === 'unpaired' || state.kind === 'signed-out') {
    findHint.textContent = state.message;
    setStatus(state.message, 'warn');
  }
  if (state.kind === 'unpaired') pairButton.hidden = false;
  if (state.kind === 'offline') pairButton.hidden = true;
  paintSetup();
  return state;
}

function applyShell(partial) {
  if (partial.trayOpen != null && !barePrompt && !rail) setTray(partial.trayOpen);
  if (partial.token !== undefined) token = partial.token;
  if ('port' in partial) port = partial.port || null;
  if (partial.queue) showQueue(partial.queue.length);
  if (partial.statusText) setStatus(partial.statusText, partial.statusState || '');
  else if (partial.statusState) dot.className = `dot ${partial.statusState}`;
  if (partial.showConnect != null) connectButton.hidden = !partial.showConnect;
  if (partial.showPair != null) pairButton.hidden = !partial.showPair;
  paintSetup();
  if (partial.showImport != null) {
    importButton.hidden = !partial.showImport;
    if (partial.showImport) void refreshProviderPermissions();
    else if (grantProvidersButton) grantProvidersButton.hidden = true;
  }
  if (partial.importState) renderImport(partial.importState);
  // The cached rows are recent chats, so they are not what an open Projects tab asked for.
  if (partial.matches && (!partial.refreshing || (!splitFindPrompt(findInput.value).query && findType() === 'all'))) drawMatches(partial.matches);
  if (partial.hint != null) findHint.textContent = partial.hint;
  if (partial.message) message.textContent = partial.message;
  if (partial.appState !== undefined) {
    appState = partial.appState;
    if (!partial.probesPending) savedProviders = partial.savedProviders ?? savedProviders;
    const next = selectionAfterApps(
      findProvider,
      findProviders(appState?.apps, savedProviders).map(provider => provider.id),
      partial.probesPending,
    );
    const dropped = next !== findProvider;
    findProvider = next;
    drawTools();
    if (dropped) void runFind();
  }
  if (partial.refreshing === true) bridgeSettled = false;
  if (partial.refreshing === false) bridgeSettled = true;
  paintLinkState();
  const renamesHint = el('renames');
  if (partial.renamesSummary != null && renamesHint) {
    renamesHint.hidden = partial.renamesSummary.length === 0;
    renamesHint.textContent = partial.renamesSummary;
  }
  if (partial.renamesError && renamesHint) {
    renamesHint.hidden = false;
    renamesHint.textContent = partial.renamesError;
  }
}

let opening = 0;
let refreshed = 0;

/** Draws cached rows, then talks to Orbiter. Not awaited at top level: that await hid the popup. */
function beginOpen() {
  const mine = ++opening;
  refreshed = Date.now();
  appState = undefined;
  drawTools();
  return openPopup({
    now: () => performance.now(),
    stored,
    paint: partial => { if (mine === opening) applyShell(partial); },
    timings: value => { globalThis.__orbiterOpenTimings = value; },
    bridge: (shell, paint) => refreshBridge({
      now: () => performance.now(),
      permissions: () => api.permissions.contains({ origins: ORBIT_ORIGINS }),
      findOrbit,
      query: findQuery,
      search: searchChats,
      apps: async (nextPort, nextToken, ready) => {
        port = nextPort;
        token = nextToken;
        const next = await readApps(nextPort, nextToken);
        if (mine !== opening) return {};
        // The button can show before the probes. Those only decide which off app stays in Find.
        ready?.({ appState: next, probesPending: true });
        return { appState: next, savedProviders: await providersWithSavedChats() };
      },
      renames: async (nextPort, nextToken) => ({ summary: renameSummary(await queuedRenameCount(nextPort, nextToken)) }),
      flush: () => flush(),
      remember: async patch => { if (mine === opening) await api.storage.local.set(patch); },
    }, shell, partial => { if (mine === opening) paint(partial); }).finally(() => {
      if (mine === opening && appState === undefined) {
        appState = null;
        drawTools();
      }
    }),
  });
}

/** An app that is off still stays in Find when Orbiter already has one of its chats. */
async function providersWithSavedChats() {
  const apps = appState?.apps;
  if (!apps || !port || !token) return [];
  const saved = [];
  for (const provider of NEW_CHATS) {
    if (apps[provider.id] !== false) continue;
    try {
      const found = await searchChats(port, token, { q: '', provider: provider.id, limit: 1 });
      if (found.matches.length) saved.push(provider.id);
    } catch { /* A failed probe leaves the filter off; All still searches that provider. */ }
  }
  return saved;
}

retryButton?.addEventListener('click', async () => {
  retryButton.disabled = true;
  try {
    await beginOpen();
  } finally {
    retryButton.disabled = false;
  }
});

signInButton?.addEventListener('click', () => {
  const url = signInButton.dataset.url;
  if (typeof url === 'string' && url.startsWith('https://')) void api.tabs.create({ url });
});

connectButton.addEventListener('click', async () => {
  try {
    if (!(await api.permissions.request({ origins: ORBIT_ORIGINS }))) {
      message.textContent = 'Without that permission the extension cannot reach Orbiter.';
      return;
    }
    message.textContent = '';
    await beginOpen();
  } catch (failure) {
    message.textContent = `Could not ask for that permission: ${failure.message}`;
  }
});

pairButton.addEventListener('click', async () => {
  pairButton.disabled = true;
  try {
    const response = await fetch(await linkUrl(port, '/pair'), { signal: AbortSignal.timeout(8000) });
    const body = await bodyOf(response);
    if (!response.ok) throw Error(body.error || 'Orbiter refused to pair.');
    if (typeof body.token !== 'string' || !body.token) throw Error('Orbiter did not return a pairing token.');
    token = body.token;
    await api.storage.local.set({ token });
    pairButton.hidden = true;
    message.textContent = 'Paired with Orbiter.';
    setStatus('Connected to Orbiter.', 'ok');
    await beginOpen();
  } catch (failure) {
    message.textContent = failure?.name === 'TimeoutError' || failure?.name === 'AbortError'
      ? 'Orbiter did not answer the pairing request in time.'
      : (failure.message || 'Could not pair with Orbiter.');
  } finally {
    pairButton.disabled = false;
    paintSetup();
  }
});

async function refreshProviderPermissions() {
  if (!grantProvidersButton) return;
  const needed = scanOrigins(appState?.apps);
  missingOrigins = await missingHostOrigins(
    needed,
    origin => api.permissions.contains({ origins: [origin] }),
  );
  grantProvidersButton.hidden = missingOrigins.length === 0;
  if (missingOrigins.length) {
    grantProvidersButton.textContent = grantProvidersLabel(missingOrigins);
  }
  paintSetup();
}

grantProvidersButton?.addEventListener('click', async () => {
  // Call permissions.request synchronously in the click handler so Firefox preserves the user gesture.
  const origins = missingOrigins.length ? [...missingOrigins] : scanOrigins(appState?.apps);
  try {
    if (!(await api.permissions.request({ origins }))) {
      message.textContent = 'Orbiter needs access to your chat sites to import them.';
      return;
    }
    await refreshProviderPermissions();
    if (rail) void readTab();
    message.textContent = missingOrigins.length
      ? 'Some chat site permissions are still missing.'
      : 'Access granted for all chat sites.';
  } catch (failure) {
    message.textContent = `Could not ask for chat site permissions: ${failure.message}`;
  }
});

let importAllowed = false; // The person agreed to the disclosure as it reads now.
let closeDisclosure = null;
const [autoChoice, autoSwitch] = ['auto-import-choice', 'auto-import'].map(el);

function setImportAllowed(allowed) {
  importAllowed = allowed;
  const review = el('import-privacy');
  if (review) review.hidden = !allowed;
  // Nothing is read automatically before the first import has been agreed to, so there is no switch yet.
  if (autoChoice) autoChoice.hidden = !allowed;
}

/** What the automatic reads came to, including one a site refused. Each has its own line in the report. */
function renderAutoImport(runs) {
  autoLines = autoImportLines(runs);
  const status = el('auto-import-status');
  if (!status) return;
  status.hidden = !autoLines.length;
  fillLines(status, autoLines);
  if (autoLines.length && !importButton.disabled) reportButton.hidden = false;
}

autoSwitch?.addEventListener('change', async () => {
  const on = autoSwitch.checked;
  try {
    await setAutoImport(on);
  } catch (failure) {
    autoSwitch.checked = !on;
    message.textContent = `Could not change automatic import: ${failure.message}`;
  }
});
if (autoSwitch) {
  void autoImportOn().then(on => { autoSwitch.checked = on; });
  void stored(AUTO_RUNS_KEY).then(saved => renderAutoImport(saved[AUTO_RUNS_KEY]));
}

/**
 * Takes over the window, because Chrome wants the disclosure seen before the answer. Built here
 * from the shared text, so the page cannot say something the policy does not.
 */
function showDisclosure() {
  if (closeDisclosure) return;
  const node = (tag, text) => Object.assign(document.createElement(tag), { textContent: text });
  const section = node('section', '');
  section.id = 'disclosure';
  section.setAttribute('role', 'dialog');
  section.setAttribute('aria-modal', 'true');
  section.setAttribute('aria-labelledby', 'disclosure-title');
  const heading = node('h1', DISCLOSURE.title);
  heading.id = 'disclosure-title';
  const list = node('dl', '');
  for (const { name, text } of DISCLOSURE.lines) list.append(node('dt', name), node('dd', text));
  const policy = node('a', 'Read the privacy policy');
  Object.assign(policy, { href: PRIVACY_POLICY_URL, target: '_blank', rel: 'noopener noreferrer' });
  const accept = node('button', 'Agree and import');
  const decline = node('button', importAllowed ? 'Close' : 'Not now');
  const stop = node('button', 'Turn import off');
  const answers = node('div', '');
  answers.className = 'answers';
  answers.append(...(importAllowed ? [decline, stop] : [accept, decline]));
  section.append(heading, list, policy, answers);

  closeDisclosure = () => {
    closeDisclosure = null;
    section.remove();
    document.body.classList.remove('disclosing');
    importButton.focus();
  };
  accept.addEventListener('click', () => {
    const saved = agreeToImport();
    setImportAllowed(true);
    closeDisclosure();
    // Not awaited first: the site permission has to be asked for inside this click.
    void startImport(saved);
  });
  decline.addEventListener('click', () => closeDisclosure());
  stop.addEventListener('click', async () => {
    try {
      await turnImportOff();
      setImportAllowed(false);
      if (autoSwitch) autoSwitch.checked = false;
      message.textContent = 'Import is off. What Orbiter already has stays in Orbiter.';
    } catch (failure) {
      message.textContent = `Could not turn import off: ${failure.message}`;
    }
    closeDisclosure();
  });
  document.body.append(section);
  document.body.classList.add('disclosing');
  // In a short panel, scrolling to the button would open this past its first lines.
  decline.focus({ preventScroll: true });
}

el('import-privacy')?.addEventListener('click', showDisclosure);
void importAgreed().then(setImportAllowed);

importButton.addEventListener('click', () => {
  if (importAllowed) void startImport();
  else showDisclosure();
});

async function startImport(agreement) {
  try {
    // Asked for only when it is used, so the permission prompt has an obvious reason.
    const origins = scanOrigins(appState?.apps);
    const granted = await api.permissions.request({ origins });
    if (!granted) {
      // If a user declines an optional host (such as m365.cloud.microsoft), still import any
      // provider whose host permission is already granted; ungranted ones log `skipped: no permission`.
      const requiredOrigins = [...new Set(scannersFor(appState?.apps).flatMap(scanner => scannerOrigins(scanner)))];
      const missing = await missingHostOrigins(
        requiredOrigins,
        origin => api.permissions.contains({ origins: [origin] }),
      );
      if (missing.length >= requiredOrigins.length) {
        message.textContent = 'Orbiter needs access to your chat lists to import them.';
        return;
      }
    }
    void refreshProviderPermissions();
    message.textContent = '';
    importButton.disabled = true;
    progress.hidden = false;
    progress.textContent = 'Starting…';
    await agreement; // The worker reads the record before it starts.
    await api.runtime.sendMessage({ type: 'import' });
    watchImport();
  } catch (failure) {
    importButton.disabled = false;
    message.textContent = `Could not start the import: ${failure.message}`;
  }
}

reportButton.addEventListener('click', async () => {
  const text = [reportButton.dataset.report, ...autoLines].filter(Boolean).join('\n');
  try {
    await navigator.clipboard.writeText(text);
    message.textContent = 'Import report copied.';
  } catch {
    // Clipboard access can be refused; showing the text is just as good.
    diagnostics.hidden = false;
    diagnostics.value = text;
    diagnostics.select();
    message.textContent = 'Copy the report below.';
  }
});

saveButton.addEventListener('click', async () => {
  if (!current || !title.value.trim()) return;
  saveButton.disabled = true;
  const item = {
    id: crypto.randomUUID(),
    type: 'chat',
    title: title.value.trim(),
    url: current.url,
    provider: current.provider,
    note: '',
    updated: Date.now(),
  };
  try {
    if (!port) throw Error('Orbiter is not running, so this chat is waiting here.');
    if (!token) throw Error('This browser is not paired with Orbiter yet, so this chat is waiting here.');
    const { added, skipped } = await sendChats(port, token, [item]);
    message.textContent = added ? 'Saved to Orbiter.'
      : skipped ? 'Orbiter already has this chat.'
      : 'Orbiter did not accept this chat.';
    if (rail && added) void refreshPanel(true);
  } catch (failure) {
    // Nothing is lost either way: the chat stays queued until a save succeeds.
    showQueue(await holdSave(item));
    message.textContent = failure.message;
  } finally {
    saveButton.disabled = false;
  }
});

let readingTab = 0;
let tabTitle = '';

async function readTab() {
  const mine = ++readingTab;
  let tab;
  let next = null;
  try {
    [tab] = await api.tabs.query({ active: true, currentWindow: true });
    next = conversation(tab);
  } catch {
    // Ordinary tabs have no save action.
  }
  if (mine !== readingTab) return;
  const wasSignedOut = signedOut;
  signedOut = signedOutProvider(tab?.url);
  // Only the panel sees a second tab, and what it said was about the first one.
  if (current && next?.url !== current.url) message.textContent = '';
  if (wasSignedOut && !signedOut && port && token) {
    findHint.textContent = '';
    setStatus('Connected to Orbiter.', 'ok');
  }
  if (next) {
    // The site renames its tab after loading. A title the person has edited is theirs.
    if (next.url !== current?.url || title.value === tabTitle) title.value = tab.title || 'Saved conversation';
    tabTitle = tab.title || 'Saved conversation';
    el('service').textContent = NEW_CHATS.find(app => app.id === next.provider)?.name || next.hostname;
  }
  current = next;
  el('current').hidden = !next;
  paintLinkState();
}

void readTab();

const findInput = el('find');
const findTools = el('find-tools');
const results = el('results');
const findHint = el('find-hint');
const launch = el('launch');
el('context-cancel')?.addEventListener('click', () => {
  hidePreview();
  findHint.textContent = 'Nothing was placed. Nothing was sent.';
});
el('context-approve')?.addEventListener('click', () => {
  const proceed = pendingContext;
  if (proceed) proceed();
});
let findProvider = 'all';
let findTimer = null;
let appState; // undefined while loading, null for offline defaults.
let savedProviders = [];
let linkDefault = ''; // This browser's New chat choice. Empty follows Orbiter.
let selected = -1;
let barePrompt = false;
let contextPicked = [];
let pendingContext = null;
let foundItems = [];
let query = '';

// What the shared list holds. Voice hides that list without changing it, so a refresh there has to
// ask for the same thing again.
let shownType = 'all';

// What the desktop's Find offers (#396). A bot is a project the provider calls a bot, so Projects
// here still lists them, as the search route always has.
const SCOPES = [['all', 'All'], ['chat', 'Chats'], ['project', 'Projects'], ['bot', 'Bots']];
let findScope = 'all';

function findType() {
  if (rail?.tab === 'voice') return shownType;
  return rail?.tab === 'projects' ? 'project' : findScope;
}

function drawScope() {
  const row = el('find-scope');
  if (!row) return;
  row.replaceChildren(...SCOPES.map(([id, label]) => toolButton(label, findType() === id, () => chooseScope(id))));
}

function chooseScope(id) {
  // The rail already has a Projects tab, so that scope is the tab and the others leave it.
  findScope = rail && id === 'project' ? 'all' : id;
  if (rail && id === 'project') return rail.select('projects', true);
  if (rail?.tab === 'projects') return rail.select('find', true);
  drawScope();
  shownType = findType();
  clearTimeout(findTimer);
  void runFind();
}

function findQuery() {
  return { q: splitFindPrompt(findInput.value).query, provider: findProvider, type: findType() };
}

function setTray(open) {
  if (rail) {
    if (open) rail.select('new');
    return;
  }
  launch.hidden = !open;
  el('toggle').setAttribute('aria-expanded', String(open));
}

el('toggle')?.addEventListener('click', () => {
  setTray(launch.hidden);
  void api.storage.local.set({ trayOpen: !launch.hidden });
});
function showOptions(open) {
  el('options').hidden = !open;
  el('settings').setAttribute('aria-expanded', String(open));
}

el('settings').addEventListener('click', () => {
  // The person has taken it from here: pairing no longer closes what they opened or reopens what they shut.
  setupOpened = false;
  setupDismissed = true;
  showOptions(el('options').hidden);
});

el('default-provider')?.addEventListener('change', () => {
  const next = el('default-provider').value;
  linkDefault = typeof next === 'string' ? next : '';
  void api.storage.local.set({ [DEFAULT_PROVIDER_KEY]: linkDefault });
  drawTools();
});
void stored(DEFAULT_PROVIDER_KEY).then(saved => {
  linkDefault = typeof saved[DEFAULT_PROVIDER_KEY] === 'string' ? saved[DEFAULT_PROVIDER_KEY] : '';
  if (appState !== undefined) drawTools();
});

void wireSliver(el, api, text => { message.textContent = text; });

const surfaceChoice = el('toolbar-surface');
const openPanelButton = el('open-panel');
if (panelKind()) {
  el('surface-choice').hidden = false;
  void stored(SURFACE_KEY).then(saved => { surfaceChoice.value = saved[SURFACE_KEY] === 'popup' ? 'popup' : 'panel'; });
  surfaceChoice.addEventListener('change', () => {
    void api.storage.local.set({ [SURFACE_KEY]: surfaceChoice.value });
  });
  if (openPanelButton) {
    // Asked for now: a click that waits for the window id has lost the gesture the panel needs.
    let windowId;
    void api.windows.getCurrent().then(here => {
      windowId = here.id;
      openPanelButton.hidden = false;
    });
    openPanelButton.addEventListener('click', async () => {
      try {
        const opened = openPanel(windowId);
        if (findInput.value) await api.storage.session.set({ [draftKey(windowId)]: findInput.value });
        await opened;
        window.close();
      } catch (failure) {
        // No panel to take it. Left there, it would turn up in one opened later.
        void api.storage.session.remove(draftKey(windowId));
        message.textContent = `Could not open the side panel: ${failure.message}`;
      }
    });
  }
}

el('full').addEventListener('click', async () => {
  const url = new URL(api.runtime.getURL('search.html'));
  url.searchParams.set('full', '1');
  try {
    // Raw extension pages have no Vite environment.
    const available = import.meta.env?.HAS_SEARCH_PAGE ?? (await fetch(url)).ok;
    if (!available) {
      findHint.textContent = 'Full search is unavailable in this version.';
      return;
    }
    await api.storage.local.set({ pendingSearch: findInput.value });
    await api.tabs.create({ url: url.href });
  } catch {
    findHint.textContent = 'Could not open full search.';
  }
});

function primeSettings() {
  return {
    insertEnabled: appState?.insertDraft === true,
    settingsKnown: !!appState && typeof appState.insertDraft === 'boolean',
  };
}

function recipientName(provider) {
  return NEW_CHATS.find(entry => entry.id === provider)?.name || provider || 'the destination';
}

function drawContext() {
  const bar = el('context-bar');
  if (!bar) return;
  bar.hidden = !contextPicked.length;
  bar.replaceChildren();
  if (!contextPicked.length) return;
  bar.append(`Context: ${contextPicked.map(item => item.title || item.url).filter(Boolean).join(', ')}. Shift-click a row to add or remove. Nothing leaves until you approve.`);
}

function hidePreview() {
  pendingContext = null;
  const box = el('context-preview');
  if (box) box.hidden = true;
}

function showPreview(preview, proceed) {
  const box = el('context-preview');
  const body = el('context-preview-body');
  if (!box || !body) {
    findHint.textContent = 'The context preview is missing, so nothing was placed. Nothing was sent.';
    return;
  }
  pendingContext = proceed;
  body.replaceChildren(...previewLines(preview).map(text => {
    const line = document.createElement('div');
    line.textContent = text;
    return line;
  }));
  box.hidden = false;
}

function gateContext(prompt, recipient, destination, exceptId, proceed) {
  const items = pickedContext(contextPicked, exceptId);
  if (!items.length) {
    void proceed(prompt);
    return;
  }
  showPreview(previewContext({ items, recipient, destination, prompt }), composed => {
    const released = releaseContext({ approved: true, prompt, items });
    hidePreview();
    if (!released.ok) {
      findHint.textContent = released.report;
      return;
    }
    void proceed(released.prompt);
  });
}

async function placePrompt(url, provider, prompt) {
  findHint.textContent = 'Placing the prompt…';
  try {
    const result = await api.runtime.sendMessage({ type: 'prime', url, provider, prompt, ...primeSettings() });
    findHint.textContent = result?.report || 'Orbiter Link could not place that prompt. Nothing was sent.';
  } catch {
    findHint.textContent = 'Orbiter Link could not place that prompt. Nothing was sent.';
  }
}

async function openPrimed(url, provider, destination = 'New chat') {
  const { prompt } = splitFindPrompt(findInput.value);
  const carrying = pickedContext(contextPicked).length > 0;
  if (!prompt && !carrying) {
    if (typeof url === 'string' && url.startsWith('https://')) void api.tabs.create({ url });
    return;
  }
  gateContext(prompt, recipientName(provider), destination, '', composed => placePrompt(url, provider, composed));
}

async function openFound(item) {
  const { prompt } = splitFindPrompt(findInput.value);
  const url = typeof item?.url === 'string' && item.url.startsWith('https://') ? item.url : '';
  const carrying = pickedContext(contextPicked, contextKey(item)).length > 0;
  if (!prompt && !carrying) {
    if (url) void api.tabs.create({ url });
    return;
  }
  if (item?.type === 'project') {
    findHint.textContent = 'Projects do not have a composer, so the prompt was not placed. Nothing was sent.';
    if (url) void api.tabs.create({ url, active: false });
    return;
  }
  if (!url) {
    findHint.textContent = 'This chat has no link, so the prompt was not placed. Nothing was sent.';
    return;
  }
  gateContext(prompt, recipientName(item.provider), item.title || '', contextKey(item), composed => placePrompt(url, item.provider, composed));
}

function openDefaultChat() {
  if (appState === undefined) return;
  const provider = launchList(NEW_CHATS, withDefaultProvider(appState, linkDefault))[0];
  if (provider) void openPrimed(provider.url, provider.id, 'New chat');
}

el('new-chat')?.addEventListener('click', openDefaultChat);

function toolButton(label, selected, onClick, markId) {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'secondary';
  if (markId) button.append(providerMark(markId));
  button.append(document.createTextNode(label));
  if (selected != null) button.setAttribute('aria-pressed', selected ? 'true' : 'false');
  button.addEventListener('click', onClick);
  return button;
}

function drawDefaultProvider(list) {
  const select = el('default-provider');
  if (!select) return;
  const follow = document.createElement('option');
  follow.value = '';
  follow.textContent = 'Follow Orbiter';
  const options = [follow, ...list.map(provider => {
    const option = document.createElement('option');
    option.value = provider.id;
    option.textContent = provider.name;
    return option;
  })];
  // A saved choice Orbiter has turned off stays visible, so Follow Orbiter is still a choice
  // the person can commit. Picking the already-shown Follow Orbiter would not fire change.
  if (linkDefault && !list.some(provider => provider.id === linkDefault)) {
    const held = document.createElement('option');
    held.value = linkDefault;
    held.textContent = `${NEW_CHATS.find(provider => provider.id === linkDefault)?.name || linkDefault} (off in Orbiter)`;
    held.disabled = true;
    options.push(held);
  }
  select.replaceChildren(...options);
  select.value = linkDefault || '';
}

function drawTools() {
  drawScope();
  // The filter in use keeps its button while the probes decide whether it stays.
  const filters = findProviders(appState?.apps, [...savedProviders, findProvider]);
  const list = appState === undefined ? [] : launchList(NEW_CHATS, withDefaultProvider(appState, linkDefault));
  drawDefaultProvider(list);
  findTools.replaceChildren(
    toolButton('All', findProvider === 'all', () => { findProvider = 'all'; drawTools(); void runFind(); }),
    ...filters.map(provider => toolButton(provider.name, findProvider === provider.id, () => {
      findProvider = provider.id;
      drawTools();
      void runFind();
    }, provider.id)),
  );
  if (rail) {
    el('launch-hint').textContent = appState === undefined ? 'Loading providers…'
      : list.length ? 'Anything after > is pasted into the new chat. Orbiter never sends it.'
      : 'Every app is turned off in Orbiter.';
  } else {
    el('new-chat').disabled = el('toggle').disabled = !list.length;
    el('new-chat').title = appState === undefined ? 'Loading providers…' : list.length ? `New ${list[0].name}` : 'No enabled providers';
  }
  launch.replaceChildren(...list.map((provider, index) => {
    const label = index === 0 ? `New ${provider.name} · default` : `New ${provider.name}`;
    return toolButton(label, null, () => { void openPrimed(provider.url, provider.id); }, provider.id);
  }));
}

let drawn = '[]';
let viewingShelf = null;

function matchButton(item, index) {
  const button = document.createElement('button');
  button.type = 'button';
  button.id = 'result-' + index;
  button.setAttribute('role', 'option');
  button.setAttribute('aria-selected', 'false');
  const project = item.type === 'project';
  button.className = 'result ui-result-row' + (project ? '' : ' chat');
  const name = document.createElement('span');
  name.textContent = (project && findType() === 'all' ? 'Project · ' : '') + (item.title || 'Saved');
  const meta = document.createElement('small');
  const source = item.sourceBrowser?.name || item.sourceBrowser;
  const date = new Date(item.updated);
  const when = Number.isFinite(date.getTime()) ? date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' }) : '';
  meta.title = source || 'Unknown browser';
  meta.textContent = [source?.[0] || '?', when].filter(Boolean).join(' · ');
  const bot = item.provider === 'grok' && item.tags?.includes('bot');
  button.title = `${item.provider} · ${name.textContent}`;
  button.append(providerMark(bot ? 'grok-bot' : item.provider), name, meta);
  button.addEventListener('click', event => {
    if (event?.shiftKey) {
      contextPicked = togglePicked(contextPicked, item);
      hidePreview();
      drawContext();
      return;
    }
    void openFound(item);
  });
  return button;
}

function shelfButton(shelf, index) {
  const button = document.createElement('button');
  button.type = 'button';
  button.id = 'result-' + index;
  button.setAttribute('role', 'option');
  button.setAttribute('aria-selected', 'false');
  button.className = 'result ui-result-row';
  const marks = document.createElement('span');
  marks.className = 'stacked-marks';
  for (const id of shelf.providers) marks.append(providerMark(id));
  const name = document.createElement('span');
  name.textContent = shelf.title || 'Saved';
  const meta = document.createElement('small');
  meta.textContent = shelf.providers.join(' · ');
  button.title = `${shelf.title} · ${shelf.providers.join(', ')}`;
  button.append(marks, name, meta);
  button.addEventListener('click', () => { void openShelf(shelf); });
  return button;
}

function backToProjects() {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'result ui-result-row';
  button.textContent = 'All projects';
  button.addEventListener('click', () => { viewingShelf = null; void runFind(); });
  return button;
}

async function openShelf(shelf) {
  viewingShelf = shelf;
  el('heading').textContent = shelf.title || 'Saved';
  findHint.textContent = 'Loading chats…';
  if (!port || !token) {
    paintLinkState();
    results.replaceChildren();
    return;
  }
  try {
    const found = await searchChats(port, token, { q: shelf.title, provider: findProvider, type: 'chat', limit: 40 });
    token = (await stored('token')).token ?? token;
    if (viewingShelf !== shelf) return;
    const chats = chatsOfShelf(found.matches, shelf, findProvider);
    foundItems = [null, ...shelf.members, ...chats];
    const rows = [backToProjects(), ...shelf.members.map((item, index) => matchButton(item, index))];
    chats.forEach((item, index) => rows.push(matchButton(item, shelf.members.length + index)));
    results.replaceChildren(...rows);
    findHint.textContent = chats.length ? '' : 'No chats linked yet.';
  } catch (failure) {
    if (viewingShelf !== shelf) return;
    findHint.textContent = failure.message;
    if (!(await stored('token')).token) token = null;
  }
}

function drawMatches(matches) {
  drawn = JSON.stringify(matches);
  foundItems = matches;
  selected = -1;
  findInput.removeAttribute('aria-activedescendant');
  if (findType() === 'project') {
    const { shelves, rest } = groupProjectMatches(matches);
    const rows = [];
    const items = [];
    let index = 0;
    for (const shelf of shelves) {
      const single = shelf.members.length > 1 ? null : shelf.members[0];
      rows.push(single ? matchButton(single, index) : shelfButton(shelf, index));
      items.push(single);
      index += 1;
    }
    for (const item of rest) {
      rows.push(matchButton(item, index));
      items.push(item);
      index += 1;
    }
    foundItems = items;
    results.replaceChildren(...rows);
    return;
  }
  results.replaceChildren(...matches.map((item, index) => matchButton(item, index)));
}

/** `quiet` is the panel keeping up on its own: rows that have not changed stay put, and it throws. */
async function runFind(quiet = false) {
  if (viewingShelf && quiet) return;
  viewingShelf = null;
  if (!quiet) drawMatches([]);
  el('heading').textContent = findType() === 'project' ? 'Projects'
    : findType() === 'bot' ? 'Bots'
    : query || findProvider !== 'all' ? 'Search results' : 'Recent chats';
  if (!port || !token) {
    paintLinkState();
    results.replaceChildren();
    return;
  }
  if (!quiet) findHint.textContent = 'Searching…';
  const asked = findQuery();
  try {
    const found = await searchChats(port, token, asked);
    token = (await stored('token')).token ?? token;
    if (!sameQuery(asked, findQuery())) return;
    if (!quiet || JSON.stringify(found.matches) !== drawn) {
      drawMatches(found.matches);
      findHint.textContent = found.matches.length ? '' : 'Nothing matches yet.';
    }
    if (isRecentList(asked)) {
      await api.storage.local.set({ findCache: { matches: found.matches, total: found.total, at: Date.now() } });
    }
  } catch (failure) {
    if (quiet) throw failure;
    findHint.textContent = failure.message;
    if (!(await stored('token')).token) token = null;
  }
}

const mirror = el('mirror');
findInput.addEventListener('scroll', () => { mirror.scrollTop = findInput.scrollTop; });

function updateInput() {
  const raw = findInput.value;
  const next = splitFindPrompt(raw);
  if (pendingContext) hidePreview();
  const primed = Boolean(next.prompt);
  el('cue').hidden = !primed;
  el('search').classList.toggle('primed', primed);
  mirror.replaceChildren();
  if (primed) {
    const start = raw.indexOf('>') + 1;
    const prompt = document.createElement('span');
    prompt.textContent = raw.slice(start) + '\u200b';
    mirror.append(raw.slice(0, start), prompt);
    mirror.scrollTop = findInput.scrollTop;
  }
  if (primed && !next.query && !barePrompt) setTray(true);
  barePrompt = primed && !next.query;
  // Deleting the `>` turns a new chat's prompt back into a search.
  if (rail?.tab === 'new' && !raw.includes('>')) rail.select('find');
  // Editing the prompt alone must preserve selection and never send prompt text to search.
  if (query === next.query) return;
  query = next.query;
  viewingShelf = null;
  drawMatches([]);
  clearTimeout(findTimer);
  findTimer = setTimeout(() => void runFind(), 200);
}

/** Runs after the rail changes tab. The popup has no rail and never gets here. */
function showTab(tab, byHand) {
  showOptions(false);
  if (tab === 'voice') return;
  const kept = fieldForTab(tab, findInput.value);
  if (kept !== findInput.value) {
    findInput.value = kept;
    updateInput();
  }
  drawScope();
  if (findType() !== shownType) {
    shownType = findType();
    clearTimeout(findTimer);
    void runFind();
  }
  if (byHand) findInput.focus();
}

let refreshing = 0;
let probesOwed = false; // A refresh that was overtaken between its two stages leaves this for the next.

/** Reads Orbiter again without blanking the panel. Offline and unpaired go back through the opening. */
async function refreshPanel(now = false) {
  if (!bridgeSettled || (!now && Date.now() - refreshed < PANEL_REFRESH_MS)) return;
  refreshed = Date.now();
  if (!port || !token) return void beginOpen();
  const [mine, open] = [++refreshing, opening];
  const current = () => mine === refreshing && open === opening;
  try {
    const next = await readApps(port, token);
    if (!current()) return;
    // As at opening: the app list shows now, and the filter waits for the probes.
    if (JSON.stringify(next) !== JSON.stringify(appState)) {
      probesOwed = true;
      applyShell({ appState: next, probesPending: true });
    }
    // Sent before the probes and the search, so both can see what was waiting.
    await flush();
    const saved = await providersWithSavedChats();
    if (!current()) return;
    if (probesOwed || saved.join() !== savedProviders.join()) applyShell({ appState: next, savedProviders: saved });
    probesOwed = false;
    await runFind(true);
  } catch {
    if (current()) void beginOpen();
  }
}

let offered = ''; // Text from the popup that arrived while something else was typed here.

function offerDraft(text) {
  offered = text;
  el('draft-offer').hidden = !text;
  el('draft-text').textContent = text ? `From the popup: ${text}` : '';
}

function useDraft(text) {
  offerDraft('');
  // Where the popup would show it. updateInput moves a bare prompt on to New chat.
  rail.select('find');
  barePrompt = false;
  findInput.value = text;
  updateInput();
}

/** Only the panel docked in the popup's own window takes the text. The rail in a tab is not that panel. */
const draftWindow = rail ? Promise.all([api.windows.getCurrent(), api.tabs.getCurrent()])
  .then(([here, tab]) => tab ? null : here.id) : null;

async function takeDraft() {
  const windowId = await draftWindow;
  if (windowId === null) return;
  const key = draftKey(windowId);
  const { [key]: draft } = await api.storage.session.get(key);
  if (typeof draft !== 'string' || !draft) return;
  await api.storage.session.remove(key);
  showOptions(false);
  const typed = splitFindPrompt(findInput.value);
  if (findInput.value === draft) return;
  // Two texts and one field. Neither is dropped without the person saying so.
  if (typed.query.trim() || typed.prompt) offerDraft(draft);
  else useDraft(draft);
}

/** A page asked for Settings, because pairing is here and it could not do it (#394). */
async function takeSetup() {
  if (!(await api.storage.session.get(SETUP_KEY))[SETUP_KEY]) return;
  await api.storage.session.remove(SETUP_KEY);
  // Opened to pair, so pairing closes it. Opened on a browser that is paired, it is left open.
  if (!(port && token)) setupOpened = true;
  showOptions(true);
}

if (rail) {
  void takeSetup();
  for (const [copy, source] of [[setup.connect, connectButton], [setup.pair, pairButton], [setup.retry, retryButton], [setup.grant, grantProvidersButton], [setup.voice, el('voice-pair')]]) {
    copy.addEventListener('click', () => source.click());
  }
  el('draft-use').addEventListener('click', () => useDraft(offered));
  el('draft-keep').addEventListener('click', () => offerDraft(''));
  void takeDraft();
  void tellSliver(api);
  watchBrowser(api, {
    tab: () => {
      void readTab();
      void refreshPanel();
    },
    stored: (changes, area) => {
      if (area === 'session' && Object.keys(changes).some(key => isDraftKey(key) && changes[key].newValue)) void takeDraft();
      if (area === 'session' && changes[SETUP_KEY]?.newValue) void takeSetup();
      if (area !== 'local') return;
      if (changes[SURFACE_KEY]) surfaceChoice.value = changes[SURFACE_KEY].newValue === 'popup' ? 'popup' : 'panel';
      if (changes[DEFAULT_PROVIDER_KEY]) {
        linkDefault = typeof changes[DEFAULT_PROVIDER_KEY].newValue === 'string' ? changes[DEFAULT_PROVIDER_KEY].newValue : '';
        drawTools();
      }
      if (changes.queue) showQueue(changes.queue.newValue?.length ?? 0);
      if (changes.import) {
        renderImport(changes.import.newValue);
        if (changes.import.oldValue?.running && !changes.import.newValue?.running) void refreshPanel(true);
      }
      if (changes[AUTO_IMPORT_KEY] && autoSwitch) autoSwitch.checked = changes[AUTO_IMPORT_KEY].newValue?.on === true;
      if (changes[AUTO_RUNS_KEY]) renderAutoImport(changes[AUTO_RUNS_KEY].newValue);
      if (changes.importConsent) setImportAllowed(agreedTo(changes.importConsent.newValue));
      // Paired from another page, or the token was refused and removed.
      if (changes.token && (changes.token.newValue ?? null) !== token) void beginOpen();
    },
  });
}

findInput.addEventListener('input', updateInput);
document.addEventListener('keydown', event => {
  if (event.isComposing) return;
  if (closeDisclosure) {
    // The search box behind it must not hear these. Escape is Not now.
    if (event.key === 'Escape') {
      event.preventDefault();
      closeDisclosure();
    }
    return;
  }
  const { key, ctrlKey, metaKey, shiftKey, target } = event;
  if (key === 'Escape' && el('options').hidden === false) {
    event.preventDefault();
    return showOptions(false);
  }
  // The dictation box has the focus on Voice, and the field these keys drive is not on screen.
  if (rail?.tab === 'voice') return;
  if (key === 'Escape') {
    event.preventDefault();
    if (pendingContext) {
      hidePreview();
      findHint.textContent = 'Nothing was placed. Nothing was sent.';
      return;
    }
    // A docked panel is closed by the thing that docked it.
    if (!findInput.value) return rail ? undefined : window.close();
    findInput.value = findInput.value.includes('>') ? splitFindPrompt(findInput.value).query : '';
    findInput.focus();
    updateInput();
  } else if (key === 'Enter' && (ctrlKey || metaKey)) {
    event.preventDefault();
    openDefaultChat();
  } else if (target === findInput && !shiftKey) {
    if (rail?.tab === 'new') {
      if (key !== 'Enter') return;
      event.preventDefault();
      return openDefaultChat();
    }
    const rows = results.children;
    if (key === 'Enter' && shiftKey) {
      event.preventDefault();
      const item = foundItems[Math.max(0, selected)];
      if (item) {
        contextPicked = togglePicked(contextPicked, item);
        hidePreview();
        drawContext();
      }
    } else if (key === 'Enter') {
      event.preventDefault();
      rows[Math.max(0, selected)]?.click();
    } else if (rows.length && (key === 'ArrowDown' || key === 'ArrowUp')) {
      event.preventDefault();
      rows[selected]?.setAttribute('aria-selected', 'false');
      rows[selected]?.classList.remove('selected');
      selected = key === 'ArrowDown' ? Math.min(selected + 1, rows.length - 1) : Math.max(selected - 1, 0);
      rows[selected].classList.add('selected');
      rows[selected].setAttribute('aria-selected', 'true');
      findInput.setAttribute('aria-activedescendant', rows[selected].id);
      rows[selected].scrollIntoView({ block: 'nearest' });
    }
  }
});

// No top-level await. The popup window stays hidden until this module finishes, so the bridge
// refresh has to run after the shell is allowed to paint.
void beginOpen().then(opened => {
  if (opened?.shell?.token) void api.runtime.sendMessage({ type: 'import-if-due' });
}).catch(failure => {
  findHint.textContent = failure?.message || 'Orbiter Link could not open.';
});

for (const type of ['voice-pair', 'voice-insert']) {
  const button = el(type);
  button.addEventListener('click', async () => {
    button.disabled = true;
    const insert = type === 'voice-insert';
    const ok = await sendVoiceRequest(api.runtime, type, port, el('voice-text'));
    el('voice-status').textContent = ok
      ? (insert ? 'Inserted. Review the chat before sending.' : 'Voice paired.')
      : 'Check desktop pairing, site access and the focused chat field.';
    // Settings covers the Voice view, and the same button is pressed from there.
    if (!insert && el('options').hidden === false) message.textContent = el('voice-status').textContent;
    button.disabled = false;
  });
}
