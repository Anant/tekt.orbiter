// Saves the current conversation into Orbiter's loopback companion service, and starts a one-off
// import of everything already in your history. Works unchanged in Chrome, Edge and Firefox.
import { api, ORBIT_ORIGINS, findOrbit, linkUrl, readApps, searchChats, sendChats, stored } from './orbit.js';
import { DISCLOSURE, PRIVACY_POLICY_URL, agreeToImport, importAgreed, turnImportOff } from './background/disclosure.js';
import { visibleImportLines, formatImportReport } from './background/import-report.js';
import { importIsLive, staleImportState } from './background/import-lock.js';
import { linkSurfaceState, signedOutProvider } from './background/link-state.js';
import { NEW_CHATS, NOT_INDEXED, copilotChatUrl, findProviders, importSummary, providerMark, scanOrigins, scannerOrigins, scannersFor } from './providers.js';
import { splitFindPrompt, withoutHandoff } from './prime.js';
import { bodyOf, queuedRenameCount, renameSummary } from './renames.js';
import { launchList, grantProvidersLabel, isRecentList, missingHostOrigins, openPopup, refreshBridge, sameQuery, selectionAfterApps, sendVoiceRequest } from './open.js';

const el = id => document.querySelector(`#${id}`);
const [title, message, statusText, dot, queueHint, progress, diagnostics] =
  ['title', 'message', 'status-text', 'dot', 'queue', 'progress', 'diagnostics'].map(el);
const [saveButton, pairButton, connectButton, grantProvidersButton, importButton, reportButton, retryButton, signInButton] =
  ['save', 'pair', 'connect', 'grant-providers', 'import', 'report', 'retry', 'sign-in'].map(el);

let current = null; // The saveable conversation in the active tab, if any.
let port = null;    // Where Orbiter answered.
let token = null;   // Pairing token, once this browser is paired.
let polling = null;
let missingOrigins = []; // Provider host permissions not yet granted (opt-in on Firefox MV3).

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
}

async function queued() {
  const { queue = [] } = await stored('queue');
  return queue;
}

async function setQueue(queue) {
  await api.storage.local.set({ queue });
  showQueue(queue.length);
}

function showQueue(count) {
  queueHint.hidden = count === 0;
  queueHint.textContent = count === 1
    ? '1 chat is waiting for Orbiter. It will be sent when Orbiter is running.'
    : `${count} chats are waiting for Orbiter. They will be sent when Orbiter is running.`;
}

/** Sends anything that was saved while Orbiter was closed. */
async function flush() {
  const waiting = await queued();
  if (!waiting.length || !token || !port) return { sent: 0 };
  try {
    await sendChats(port, token, waiting);
    await setQueue([]);
    message.textContent = waiting.length === 1
      ? 'Sent the chat that was waiting for Orbiter.'
      : `Sent ${waiting.length} chats that were waiting for Orbiter.`;
    return { sent: waiting.length };
  } catch {
    // Left in the queue for the next attempt.
    return { sent: 0 };
  }
}

async function hold(item) {
  const waiting = await queued();
  if (!waiting.some(entry => entry.url === item.url)) waiting.push(item);
  await setQueue(waiting);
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
  reportButton.hidden = !(state.error || state.problems?.length || state.report?.rows?.length);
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
  return state;
}

function applyShell(partial) {
  if (partial.trayOpen != null && !barePrompt) setTray(partial.trayOpen);
  if (partial.token !== undefined) token = partial.token;
  if ('port' in partial) port = partial.port || null;
  if (partial.queue) showQueue(partial.queue.length);
  if (partial.statusText) setStatus(partial.statusText, partial.statusState || '');
  else if (partial.statusState) dot.className = `dot ${partial.statusState}`;
  if (partial.showConnect != null) connectButton.hidden = !partial.showConnect;
  if (partial.showPair != null) pairButton.hidden = !partial.showPair;
  if (partial.showImport != null) {
    importButton.hidden = !partial.showImport;
    if (partial.showImport) void refreshProviderPermissions();
    else if (grantProvidersButton) grantProvidersButton.hidden = true;
  }
  if (partial.importState) renderImport(partial.importState);
  if (partial.matches && (!partial.refreshing || !splitFindPrompt(findInput.value).query)) drawMatches(partial.matches);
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

/** Draws cached rows, then talks to Orbiter. Not awaited at top level: that await hid the popup. */
function beginOpen() {
  const mine = ++opening;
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
      query: () => ({ q: splitFindPrompt(findInput.value).query, provider: findProvider, type: 'all' }),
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
    message.textContent = missingOrigins.length
      ? 'Some chat site permissions are still missing.'
      : 'Access granted for all chat sites.';
  } catch (failure) {
    message.textContent = `Could not ask for chat site permissions: ${failure.message}`;
  }
});

let importAllowed = false; // The person agreed to the disclosure as it reads now.
let closeDisclosure = null;

function setImportAllowed(allowed) {
  importAllowed = allowed;
  const review = el('import-privacy');
  if (review) review.hidden = !allowed;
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
      message.textContent = 'Import is off. What Orbiter already has stays in Orbiter.';
    } catch (failure) {
      message.textContent = `Could not turn import off: ${failure.message}`;
    }
    closeDisclosure();
  });
  document.body.append(section);
  document.body.classList.add('disclosing');
  decline.focus();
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
  const text = reportButton.dataset.report ?? '';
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
  } catch (failure) {
    // Nothing is lost either way: the chat stays queued until a save succeeds.
    await hold(item);
    message.textContent = failure.message;
  } finally {
    saveButton.disabled = false;
  }
});

void (async () => {
  try {
    const [tab] = await api.tabs.query({ active: true, currentWindow: true });
    signedOut = signedOutProvider(tab?.url);
    current = conversation(tab);
    title.value = tab.title || 'Saved conversation';
    el('service').textContent = NEW_CHATS.find(app => app.id === current.provider)?.name || current.hostname;
    el('current').hidden = false;
  } catch {
    // Ordinary tabs have no save action.
  }
  paintLinkState();
})();

const findInput = el('find');
const findTools = el('find-tools');
const results = el('results');
const findHint = el('find-hint');
const launch = el('launch');
let findProvider = 'all';
let findTimer = null;
let appState; // undefined while loading, null for offline defaults.
let savedProviders = [];
let selected = -1;
let barePrompt = false;
let query = '';

function setTray(open) {
  launch.hidden = !open;
  el('toggle').setAttribute('aria-expanded', String(open));
}

el('toggle').addEventListener('click', () => {
  setTray(launch.hidden);
  void api.storage.local.set({ trayOpen: !launch.hidden });
});
el('settings').addEventListener('click', event => {
  const options = el('options');
  options.hidden = !options.hidden;
  event.currentTarget.setAttribute('aria-expanded', String(!options.hidden));
});

el('full').addEventListener('click', async () => {
  const url = new URL(api.runtime.getURL('search.html'));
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

async function openPrimed(url, provider) {
  const { prompt } = splitFindPrompt(findInput.value);
  if (!prompt) {
    if (typeof url === 'string' && url.startsWith('https://')) void api.tabs.create({ url });
    return;
  }
  findHint.textContent = 'Placing the prompt…';
  try {
    const result = await api.runtime.sendMessage({ type: 'prime', url, provider, prompt, ...primeSettings() });
    findHint.textContent = result?.report || 'Orbiter Link could not place that prompt. Nothing was sent.';
  } catch {
    findHint.textContent = 'Orbiter Link could not place that prompt. Nothing was sent.';
  }
}

async function openFound(item) {
  const { prompt } = splitFindPrompt(findInput.value);
  const url = typeof item?.url === 'string' && item.url.startsWith('https://') ? item.url : '';
  if (!prompt) {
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
  await openPrimed(url, item.provider);
}

el('new-chat').addEventListener('click', () => {
  if (appState === undefined) return;
  const provider = launchList(NEW_CHATS, appState)[0];
  if (provider) void openPrimed(provider.url, provider.id);
});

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

function drawTools() {
  const filters = findProviders(appState?.apps, savedProviders);
  const list = appState === undefined ? [] : launchList(NEW_CHATS, appState);
  findTools.replaceChildren(
    toolButton('All', findProvider === 'all', () => { findProvider = 'all'; drawTools(); void runFind(); }),
    ...filters.map(provider => toolButton(provider.name, findProvider === provider.id, () => {
      findProvider = provider.id;
      drawTools();
      void runFind();
    }, provider.id)),
  );
  el('new-chat').disabled = el('toggle').disabled = !list.length;
  el('new-chat').title = appState === undefined ? 'Loading providers…' : list.length ? `New ${list[0].name}` : 'No enabled providers';
  launch.replaceChildren(...list.map((provider, index) => {
    const label = index === 0 ? `New ${provider.name} · default` : `New ${provider.name}`;
    return toolButton(label, null, () => { void openPrimed(provider.url, provider.id); }, provider.id);
  }));
}

function drawMatches(matches) {
  selected = -1;
  findInput.removeAttribute('aria-activedescendant');
  results.replaceChildren(...matches.map((item, index) => {
    const button = document.createElement('button');
    button.type = 'button';
    button.id = 'result-' + index;
    button.setAttribute('role', 'option');
    button.setAttribute('aria-selected', 'false');
    const project = item.type === 'project';
    button.className = 'result ui-result-row' + (project ? '' : ' chat');
    const name = document.createElement('span');
    name.textContent = (project ? 'Project · ' : '') + (item.title || 'Saved');
    const meta = document.createElement('small');
    const source = item.sourceBrowser?.name || item.sourceBrowser;
    const date = new Date(item.updated);
    const when = Number.isFinite(date.getTime()) ? date.toLocaleDateString(undefined, { month: 'short', day: 'numeric' }) : '';
    meta.title = source || 'Unknown browser';
    meta.textContent = [source?.[0] || '?', when].filter(Boolean).join(' · ');
    const bot = item.provider === 'grok' && item.tags?.includes('bot');
    button.title = `${item.provider} · ${name.textContent}`;
    button.append(providerMark(bot ? 'grok-bot' : item.provider), name, meta);
    button.addEventListener('click', () => { void openFound(item); });
    return button;
  }));
}

async function runFind() {
  drawMatches([]);
  el('heading').textContent = query || findProvider !== 'all' ? 'Search results' : 'Recent chats';
  if (!port || !token) {
    paintLinkState();
    results.replaceChildren();
    return;
  }
  findHint.textContent = 'Searching…';
  const asked = { q: splitFindPrompt(findInput.value).query, provider: findProvider, type: 'all' };
  try {
    const found = await searchChats(port, token, asked);
    token = (await stored('token')).token ?? token;
    if (!sameQuery(asked, { q: splitFindPrompt(findInput.value).query, provider: findProvider, type: 'all' })) return;
    drawMatches(found.matches);
    findHint.textContent = found.matches.length ? '' : 'Nothing matches yet.';
    if (isRecentList(asked)) {
      await api.storage.local.set({ findCache: { matches: found.matches, total: found.total, at: Date.now() } });
    }
  } catch (failure) {
    findHint.textContent = failure.message;
    if (!(await stored('token')).token) token = null;
  }
}

const mirror = el('mirror');
findInput.addEventListener('scroll', () => { mirror.scrollTop = findInput.scrollTop; });

function updateInput() {
  const raw = findInput.value;
  const next = splitFindPrompt(raw);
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
  // Editing the prompt alone must preserve selection and never send prompt text to search.
  if (query === next.query) return;
  query = next.query;
  drawMatches([]);
  clearTimeout(findTimer);
  findTimer = setTimeout(() => void runFind(), 200);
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
  if (key === 'Escape') {
    event.preventDefault();
    if (!findInput.value) return window.close();
    findInput.value = findInput.value.includes('>') ? splitFindPrompt(findInput.value).query : '';
    findInput.focus();
    updateInput();
  } else if (key === 'Enter' && (ctrlKey || metaKey)) {
    event.preventDefault();
    el('new-chat').click();
  } else if (target === findInput && !shiftKey) {
    const rows = results.children;
    if (key === 'Enter') {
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
    button.disabled = false;
  });
}
