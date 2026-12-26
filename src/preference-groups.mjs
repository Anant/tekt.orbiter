/** Preference groups. The headings and the enabled rule live here so a test can hold them
 *  without rendering the panel.
 *
 *  Sync is not a control. It was labelled Coming soon and had no handler. A provider import
 *  runs in Orbiter Link, because those lists are read in the signed-in browser. Re-sync
 *  re-reads the index on this computer. It does not pretend to scan a provider. */

export const groups = [
  {
    id: 'pairing',
    title: 'Connect / Pair Browser',
    controls: [
      { id: 'install-link', label: 'Install Orbiter Link' },
      { id: 'pair', label: 'Pair a browser' },
      { id: 'forget-pairing', label: 'Forget pairing' },
    ],
  },
  {
    id: 'connection',
    title: 'Connect with Agent / MCP',
    controls: [
      { id: 'connect-claude', label: 'Check and repair' },
      { id: 'copy-connection', label: 'Copy connection JSON' },
      { id: 'copy-url', label: 'Copy MCP URL' },
    ],
  },
  {
    id: 'ai-models',
    title: 'AI Models',
    controls: [],
  },
  {
    id: 'providers',
    title: 'Providers',
    controls: [
      { id: 'claude', label: 'Claude' },
      { id: 'chatgpt', label: 'ChatGPT' },
      { id: 'grok', label: 'Grok' },
      { id: 'gemini', label: 'Gemini' },
      { id: 'copilot', label: 'Copilot' },
    ],
  },
  {
    id: 'sync',
    title: 'Sync',
    controls: [
      { id: 'resync', label: 'Re-sync now' },
      { id: 'export-markdown', label: 'Export Markdown' },
      { id: 'export-csv', label: 'Export CSV' },
      { id: 'export-json', label: 'Export JSON' },
      { id: 'restore', label: 'Restore' },
    ],
  },
  {
    id: 'appearance',
    title: 'Window & Robot',
    controls: [
      { id: 'dock-side', label: 'Docked side' },
      { id: 'floating-robot', label: 'Floating robot' },
      { id: 'robot', label: '3D robot' },
      { id: 'pill-place', label: 'Move Orbiter' },
    ],
  },
  {
    id: 'voice',
    title: 'Voice',
    controls: [
      { id: 'microphone', label: 'Microphone' },
      { id: 'push-to-talk', label: 'Push to talk' },
    ],
  },
  {
    id: 'behavior',
    title: 'Opening Chats',
    controls: [
      { id: 'default-browser', label: 'Default browser' },
      { id: 'provider-browser', label: 'Provider browser' },
      { id: 'insert-draft', label: 'Type into an open chat' },
    ],
  },
  {
    id: 'advanced',
    title: 'Updates & About',
    controls: [
      { id: 'release-channel', label: 'Release channel' },
      { id: 'check-updates', label: 'Check now' },
    ],
  },
];

// Keep the full connection names for consumers outside the tabbed view.
export function sectionTitle(id) {
  if (id === 'pairing') return 'Pair Browser';
  if (id === 'connection') return 'Agents / MCP';
  return groups.find(group => group.id === id)?.title ?? id;
}

export const settingsTabs = [
  { id: 'work', title: 'Work', sections: ['sync', 'providers'], initial: 'providers' },
  { id: 'preferences', title: 'Preferences', sections: ['appearance', 'voice', 'behavior', 'advanced'], initial: 'appearance' },
  { id: 'connect', title: 'Connect', sections: ['pairing', 'connection', 'ai-models'], initial: 'pairing' },
];

export function settingsSectionOrder() {
  return settingsTabs.flatMap(tab => tab.sections.map(sectionTitle));
}

export function focusSettings(target) {
  const id = typeof target === 'string' ? target : target?.section;
  const section = id === 'about' ? 'advanced' : id;
  const owner = settingsTabs.find(tab => tab.sections.includes(section));
  if (owner) return { tab: owner.id, section };
  const saved = target?.tab;
  const tab = saved === 'setup' ? 'connect' : saved === 'more' ? 'preferences' : saved;
  const match = settingsTabs.find(item => item.id === tab);
  return match ? { tab, section: match.initial } : null;
}

export function defaultSettingsFocus(steps = []) {
  return requiredOpenIds(steps).length
    ? { tab: 'connect', section: 'pairing' }
    : { tab: 'work', section: 'providers' };
}

export function setupSection(id) {
  if (id === 'assistant') return 'connection';
  if (id === 'import') return 'sync';
  return 'pairing';
}

// Two-argument callers use the original tab ids and order. The panel passes its visible order.
export function settingsTabKey(currentId, key, ids = ['setup', 'work', 'more']) {
  const index = ids.indexOf(currentId);
  if (index < 0) return null;
  if (key === 'ArrowRight' || key === 'ArrowDown') return ids[(index + 1) % ids.length];
  if (key === 'ArrowLeft' || key === 'ArrowUp') return ids[(index - 1 + ids.length) % ids.length];
  if (key === 'Home') return ids[0];
  if (key === 'End') return ids[ids.length - 1];
  return null;
}

export function controlEnabled(id, state = {}) {
  const native = !!state.native;
  const service = !!state.service;
  switch (id) {
    case 'install-link':
    case 'pair':
    case 'copy-connection':
    case 'copy-url':
      return native && service;
    case 'forget-pairing':
      // A copied MCP connection holds the same token and is not a paired browser. Forgetting
      // replaces the token, so the control is available whenever the service is up.
      return native && service;
    case 'connect-claude':
      return native;
    case 'backup':
    case 'export-markdown':
    case 'export-csv':
    case 'export-json':
      return true;
    case 'restore':
    case 'resync':
    case 'dock-side':
    case 'edge-sliver':
    case 'floating-robot':
    case 'robot':
    case 'pill-place':
    case 'default-browser':
    case 'provider-browser':
    case 'insert-draft':
      return !!state.ready;
    case 'push-to-talk':
      return !!state.native && !!state.ready;
    case 'check-updates':
    case 'release-channel':
      return native;
    case 'sync':
      // Kept so a leftover id cannot become a button. The panel does not render it.
      return false;
    default:
      return false;
  }
}

export function countIndex(items) {
  const list = Array.isArray(items) ? items : [];
  const chats = list.filter(item => item && item.type === 'chat').length;
  return { chats, projects: list.length - chats, last_import: null };
}

export function formatCount(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n < 0) return '0';
  return Math.trunc(n).toLocaleString('en-US');
}

/** "1,240 chats indexed", or a loud nothing. A silent zero is how a failed import hides. */
export function indexLine(status) {
  const chats = Math.max(0, Math.trunc(Number(status?.chats) || 0));
  const projects = Math.max(0, Math.trunc(Number(status?.projects) || 0));
  if (!chats && !projects) return 'Nothing indexed yet.';
  const chatsText = `${formatCount(chats)} chat${chats === 1 ? '' : 's'} indexed`;
  if (!projects) return chatsText;
  return `${chatsText} and ${formatCount(projects)} project${projects === 1 ? '' : 's'}`;
}

export function ago(then, now) {
  if (!Number.isFinite(then) || then <= 0 || !Number.isFinite(now)) return '';
  const seconds = Math.round((now - then) / 1000);
  if (seconds < 45) return 'just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return minutes === 1 ? '1 minute ago' : `${minutes} minutes ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return hours === 1 ? '1 hour ago' : `${hours} hours ago`;
  const days = Math.round(hours / 24);
  if (days < 14) return days === 1 ? '1 day ago' : `${days} days ago`;
  const date = new Date(then);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
}

function seenAt(client) {
  const last = Number(client?.last_seen);
  if (Number.isFinite(last) && last > 0) return last;
  const paired = Number(client?.paired_at);
  return Number.isFinite(paired) && paired > 0 ? paired : 0;
}

function joinNames(names) {
  if (names.length <= 1) return names[0] || '';
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.slice(0, -1).join(', ')}, and ${names[names.length - 1]}`;
}

/** The extension id. The ` browser:` suffix is how two Chromium browsers that share
 *  an extension id stay two rows; it is not part of the id. */
export function shownPairOrigin(origin) {
  const text = String(origin || '');
  const at = text.indexOf(' browser:');
  return at === -1 ? text : text.slice(0, at);
}

/** Label, plus the browser Link reported when a rename has replaced that name. */
export function connectedBrowserName(client) {
  const label = client?.label ? String(client.label) : '';
  const kind = client?.kind ? String(client.kind) : '';
  if (label && kind && kind !== label) return `${label} (${kind})`;
  return label || kind;
}

/** "Paired with Chrome, last seen 2 minutes ago." */
export function pairingLine(clients, now) {
  const list = (Array.isArray(clients) ? clients : []).filter(client => connectedBrowserName(client));
  if (!list.length) return 'Not paired. Pair a browser once, then chats you save there appear here.';
  const who = joinNames(list.map(client => connectedBrowserName(client)));
  const latest = Math.max(0, ...list.map(seenAt));
  const when = ago(latest, now);
  if (!when) return `Paired with ${who}.`;
  if (list.length === 1) return `Paired with ${who}, last seen ${when}.`;
  return `Paired with ${who}. Last seen ${when}.`;
}

export function lastSyncLine(at, now) {
  const when = ago(Number(at), now);
  if (!when) return 'No import yet. Open Orbiter Link and import your chats.';
  return `Last sync ${when}.`;
}

/** Rows an import has just filed under a project. It also sends saved rows whose title or activity
 *  time moved, and those were not filed. */
export function newlyFiled(local, arriving) {
  const projects = new Map(local.map(item => [item.id, item.projectId ?? '']));
  return arriving.filter(item => item.projectId && projects.has(item.id) && projects.get(item.id) !== item.projectId);
}

/** The database is the list Re-sync shows. A local edit newer than the stored row stays.
 *  A row the database no longer has was removed. Pending deletions stay gone. */
export function itemsAfterResync(local, stored, pendingRemoved = []) {
  const removed = new Set(pendingRemoved);
  const localById = new Map();
  for (const item of Array.isArray(local) ? local : []) {
    if (item && item.id) localById.set(item.id, item);
  }
  const next = [];
  for (const item of Array.isArray(stored) ? stored : []) {
    if (!item || !item.id || removed.has(item.id)) continue;
    const here = localById.get(item.id);
    next.push(here && Number(here.updated) > Number(item.updated) ? here : item);
  }
  return next;
}

export function resyncNotice(status, now) {
  const counts = indexLine(status);
  const sync = lastSyncLine(status?.last_import, now);
  if (counts === 'Nothing indexed yet.') return `${counts} ${sync}`;
  return `${counts}. ${sync}`;
}

const LOOPBACK_MCP = /^http:\/\/127\.0\.0\.1:\d+\/mcp$/;

/** Which string a copy button may put on the clipboard. The URL never carries the token.
 *  The connection JSON does, and only that action may. */
export function copiedValue(link, action) {
  if (!link || typeof link.url !== 'string' || typeof link.connection !== 'string') return null;
  if (!LOOPBACK_MCP.test(link.url)) return null;
  let parsed;
  try { parsed = JSON.parse(link.connection); }
  catch { return null; }
  const entry = parsed?.mcpServers?.Orbiter;
  if (!entry || entry.url !== link.url) return null;
  const header = entry.headers?.Authorization;
  if (typeof header !== 'string' || !/^Bearer [0-9a-fA-F]{64}$/.test(header)) return null;
  const token = header.slice('Bearer '.length);
  if (link.url.includes(token)) return null;
  if (link.connection.split(token).length !== 2) return null;
  if (action === 'copy-url') return link.url;
  if (action === 'copy-connection') return link.connection;
  return null;
}

function setupCount(value) {
  const n = Math.trunc(Number(value));
  return Number.isFinite(n) && n > 0 ? n : 0;
}

function setupStep(id, done, label, detail, optional = false, status = undefined) {
  const step = { id, done, label, detail, optional };
  if (status !== undefined) step.status = status;
  return step;
}

/** Claude Desktop, as last read. `unchecked` means this screen has not heard back yet. */
export const ASSISTANT_STATUSES = ['unchecked', 'missing', 'valid', 'stale', 'malformed', 'repaired'];

export function assistantStatus(value) {
  return ASSISTANT_STATUSES.includes(value) ? value : 'unchecked';
}

export function assistantFromReport(report) {
  return assistantStatus(report && typeof report === 'object' ? report.status : '');
}

export function assistantMark(status) {
  switch (assistantStatus(status)) {
    case 'valid':
    case 'repaired':
      return 'Done.';
    case 'missing':
      return 'Not connected.';
    case 'stale':
      return 'Out of date.';
    case 'malformed':
      return 'Left unchanged.';
    default:
      return 'Optional.';
  }
}

export function assistantDetail(status) {
  switch (assistantStatus(status)) {
    case 'missing':
      return 'Claude Desktop has no Orbiter entry. Check and repair copies the config if it already exists, then writes the entry. The pairing token stays out of that file.';
    case 'valid':
      return 'Claude Desktop already starts Orbiter. Nothing was changed.';
    case 'stale':
      return 'The Orbiter entry in Claude Desktop is out of date. Check and repair copies the config, then rewrites that entry. The pairing token stays out of that file.';
    case 'malformed':
      return 'The Claude Desktop config is not JSON Orbiter can read, so the file was left unchanged and no backup was written.';
    case 'repaired':
      return 'Claude Desktop will use Orbiter. The previous config was copied beside it before the change. Restart Claude Desktop. The pairing token is not in that file.';
    default:
      return 'Optional. Check and repair looks at Claude Desktop and copies the config before any change. Other clients are copy-only.';
  }
}

export function assistantDone(status) {
  const name = assistantStatus(status);
  if (name === 'valid' || name === 'repaired') return true;
  if (name === 'unchecked') return null;
  return false;
}

function assistantStep(status) {
  const name = assistantStatus(status);
  return setupStep('assistant', assistantDone(name), 'Connect an assistant', assistantDetail(name), true, name);
}

/** Copy-only. Orbiter does not write these clients' files. The pairing token is only on the clipboard. */
export function otherClientGuidance() {
  return [
    { id: 'chatgpt', label: 'ChatGPT', detail: 'Copy the connection JSON into the ChatGPT desktop app on this computer. Orbiter does not write that config.' },
    { id: 'cursor', label: 'Cursor', detail: 'Copy the connection JSON into the home MCP file. Orbiter does not write it. A project file would share the pairing token.' },
    { id: 'grok', label: 'Grok', detail: 'Grok Build uses that same home file. Copy the connection JSON. Orbiter does not write it.' },
    { id: 'grok-bot', label: 'Grok Bot', detail: 'Grok Bot runs on another computer. This loopback URL cannot reach it. Orbiter does not write a connector and does not open the port.' },
    { id: 'claude-code', label: 'Claude Code', detail: 'Copy the connection JSON and set the transport to HTTP. Orbiter does not write the Claude Code config.' },
  ];
}

export const CHECKLIST_DISMISS_KEY = 'orbiter.connectChecklist';

export function requiredOpenIds(steps) {
  return (Array.isArray(steps) ? steps : [])
    .filter(step => step && !step.optional && step.done !== true)
    .map(step => step.id);
}

/** What a dismiss remembers. A later step flipping open does not match, so the checklist returns. */
export function checklistKey(steps) {
  const list = Array.isArray(steps) ? steps : [];
  const assistant = list.find(step => step && step.id === 'assistant');
  const status = assistantStatus(assistant?.status);
  const attention = status === 'malformed' || status === 'stale' ? `assistant:${status}` : '';
  return [...requiredOpenIds(list), attention].filter(Boolean).join(',');
}

/** A remembered dismiss names the steps that were open. Drop a step once a later reading
 *  shows it resolved, so Forget pairing (or a stale entry that comes back) is not still
 *  hidden by the old key. An assistant that is still unchecked is not a reading: the
 *  screen starts there, before Claude Desktop has been checked. */
export function settledDismissal(stored, steps) {
  const storedKey = String(stored ?? '');
  if (!storedKey) return '';
  const list = Array.isArray(steps) ? steps : [];
  const assistant = list.find(step => step && step.id === 'assistant');
  const unknown = assistantStatus(assistant?.status) === 'unchecked';
  const current = new Set(checklistKey(list).split(',').filter(Boolean));
  return storedKey.split(',').filter(Boolean).filter(part => {
    if (unknown && part.startsWith('assistant:')) return true;
    return current.has(part);
  }).join(',');
}

/** Dismiss hides the steps it still covers. Reveal forces it open. An empty key stays out of the way. */
export function checklistVisible(stored, steps, revealed) {
  if (revealed) return true;
  const key = checklistKey(steps);
  if (!key) return false;
  const remembered = settledDismissal(stored, steps);
  if (!remembered) return true;
  const kept = new Set(remembered.split(',').filter(Boolean));
  return key.split(',').filter(Boolean).some(part => !kept.has(part));
}

export function readDismissed(storage) {
  try {
    const value = storage?.getItem(CHECKLIST_DISMISS_KEY);
    return typeof value === 'string' ? value : '';
  } catch {
    return '';
  }
}

export function rememberDismissal(storage, value) {
  const key = String(value ?? '');
  if (storage && typeof storage.setItem === 'function') storage.setItem(CHECKLIST_DISMISS_KEY, key);
  return key;
}

export function writeDismissed(storage, steps) {
  return rememberDismissal(storage, checklistKey(steps));
}

/** What a first run still has to do. Pairing is the only sign Orbiter Link is installed:
 *  the app cannot see an extension that has not paired. The assistant step stays optional
 *  so a missing client does not block the rest. Its status is whatever the last check reported. */
export function setupSteps(state = {}) {
  const native = !!state.native;
  const service = !!state.service;
  const pairedList = Array.isArray(state.paired) ? state.paired : null;
  const paired = pairedList ? pairedList.length > 0 : !!state.paired;
  const pairedNames = pairedList ? pairedList.map(client => connectedBrowserName(client)).filter(Boolean) : [];
  const chats = setupCount(state.chats);
  const projects = setupCount(state.projects);
  const saved = chats + projects;
  const indexed = saved > 0 ? indexLine({ chats, projects }) : '';
  const assistant = assistantStep(state.assistant);
  const waiting = 'Nothing indexed yet. In Orbiter Link, choose Import existing chats and projects. The count updates here when they arrive.';
  if (!native) {
    return [
      setupStep('install', null, 'Install Orbiter Link', 'Load Orbiter Link from the desktop app.'),
      setupStep('pair', null, 'Pair this browser', 'Pairing runs in the desktop app.'),
      setupStep('import', saved > 0, 'Import existing chats', indexed || 'Nothing indexed yet. Import runs in Orbiter Link, in the desktop app.'),
      assistant,
    ];
  }
  if (!service) {
    return [
      setupStep('install', null, 'Install Orbiter Link', 'The companion service is not running, so Orbiter Link cannot be checked.'),
      setupStep('pair', null, 'Pair this browser', 'The companion service is not running, so pairing cannot be checked.'),
      setupStep('import', saved > 0 ? true : null, 'Import existing chats', indexed || 'The index cannot be checked until the companion service is running.'),
      assistant,
    ];
  }
  const pairDetail = paired
    ? (pairedNames.length ? `Paired with ${joinNames(pairedNames)}.` : 'This browser is paired.')
    : state.pairingOpen
      ? 'Pairing is open. In Orbiter Link, choose Pair with Orbiter. This step updates when the browser connects.'
      : 'Choose Pair a browser, then Pair with Orbiter in Orbiter Link.';
  return [
    setupStep('install', paired, 'Install Orbiter Link', paired
      ? 'Orbiter Link has paired, so it is installed.'
      : 'Open the install steps and load Orbiter Link in this browser.'),
    setupStep('pair', paired, 'Pair this browser', pairDetail),
    setupStep('import', saved > 0, 'Import existing chats', indexed || waiting),
    assistant,
  ];
}

export function setupLine(steps) {
  const open = (Array.isArray(steps) ? steps : []).find(step => step && !step.optional && step.done !== true);
  if (!open) return 'Orbiter Link is paired, and the index has saved chats.';
  if (open.done === null) return open.detail;
  return `${open.label}. ${open.detail}`;
}

export function setupMark(step) {
  if (step?.id === 'assistant') return assistantMark(step.status);
  if (step?.done === true) return 'Done.';
  if (step?.done == null) return 'Not checked.';
  return 'To do.';
}

/** Restore asks in the panel. The pinned Wry WKWebView does not implement
 *  window.confirm and always returns false, so a native confirm never opens the picker. */
export const RESTORE_WARNING = 'Restore adds missing rows and fills empty notes, tags, pins and accounts from the backup. Entries the backup does not mention stay.';

export function restoreConfirm(armed, action) {
  if (action === 'arm') return { armed: true, open: false };
  if (action === 'confirm' && armed === true) return { armed: false, open: true };
  return { armed: false, open: false };
}

export async function writeClipboard(text) {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return;
    }
  } catch { /* A webview often rejects the async clipboard. The selection below is the one that works. */ }
  const area = document.createElement('textarea');
  area.value = text;
  area.setAttribute('readonly', '');
  area.style.position = 'fixed';
  area.style.left = '-9999px';
  document.body.appendChild(area);
  area.select();
  const ok = document.execCommand('copy');
  area.remove();
  if (!ok) throw Error('the clipboard refused it');
}
