import type { Item, PillPlace, Settings } from './types';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { appSettings, chatSort, keptTags, validateChatUrl } from './providers.mjs';
import { pillPlace } from './placement.mjs';
import { keptDefaultBrowser, keptProviderBrowsers } from './default-browser.mjs';
import { keptConsent } from './voice-ui.mjs';
import { keptReleaseChannel } from './updates.mjs';
import { PORTS, canonical, previewCaption, sourceCaption, stickBackend, watchChanges } from './workspace.mjs';
export type Data = { items: Item[]; settings: Settings };
const fresh = appSettings(undefined);
export const emptyData: Data = { items: [], settings: { grok: fresh.grok, compact: false, robot: true, insertDraft: false, microphoneConsent: 'unset', apps: fresh.apps, defaultApp: '', pillPlace: 'cursor', chatSort: 'recent', defaultBrowser: '', providerBrowsers: {} } };
export function sanitizeData(raw: unknown): Data {
  if (!raw || typeof raw !== 'object') return emptyData;
  const data = raw as Partial<Data>;
  const items = (Array.isArray(data.items) ? data.items : []).filter((item): item is Item => !!item && typeof item.id === 'string' && typeof item.title === 'string' && ['chat','project'].includes(item.type) && typeof item.provider === 'string' && typeof item.url === 'string' && (item.type === 'project' || !!validateChatUrl(item.url,item.provider)))
    .map(item => {
      const tags = keptTags(item.tags);
      const next = {...item, folder: typeof item.folder === 'string' ? item.folder : '', note: typeof item.note === 'string' ? item.note : '', pinned: !!item.pinned, updated: Number.isFinite(item.updated) ? item.updated : 0};
      if (tags.length) next.tags = tags;
      else delete next.tags;
      return next;
    });
  // The robot is on unless it was turned off, so an older workspace keeps the look it had.
  const windowX = data.settings?.windowX, windowY = data.settings?.windowY;
  const windowPhysicalX = data.settings?.windowPhysicalX, windowPhysicalY = data.settings?.windowPhysicalY;
  const choice = appSettings(data.settings);
  const place = pillPlace(data.settings?.pillPlace) as PillPlace;
  const updateChannel = keptReleaseChannel(data.settings?.updateChannel);
  return { items, settings: { grok: choice.grok, compact: data.settings?.compact === true, robot: data.settings?.robot !== false, insertDraft: data.settings?.insertDraft === true, microphoneConsent: keptConsent(data.settings?.microphoneConsent), apps: choice.apps, defaultApp: choice.defaultApp, pillPlace: place, chatSort: chatSort(data.settings?.chatSort), defaultBrowser: keptDefaultBrowser(data.settings?.defaultBrowser), providerBrowsers: keptProviderBrowsers(data.settings?.providerBrowsers), ...(updateChannel ? { updateChannel } : {}), ...(Number.isFinite(windowX) && Number.isFinite(windowY) ? { windowX, windowY } : {}), ...(Number.isFinite(windowPhysicalX) && Number.isFinite(windowPhysicalY) ? { windowPhysicalX, windowPhysicalY } : {}) } };
}

/** Where this page reads and writes. Chosen once; a later save does not switch stores. */
export type WorkspaceSource = 'http' | 'ipc' | 'browser';
export let workspaceSource: WorkspaceSource = 'browser';
type Backend = { kind: 'http'; port: number } | { kind: 'ipc' } | { kind: 'browser' };
type WorkspaceChange = { items: Item[]; removed: string[]; settings?: Settings };

let backend: Backend | null = null;
let baseline: Data | null = null;
let seen: Data | null = null;
const ownWrites = new Set<string>();

async function discoverPort(): Promise<number | null> {
  if (isTauri()) {
    try {
      const known = await invoke<number | null>('workspace_port');
      if (typeof known === 'number' && PORTS.includes(known)) return known;
    } catch { /* The workspace service did not start. The desktop connection is still there. */ }
  }
  for (const port of PORTS) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/health`, { cache: 'no-store', signal: AbortSignal.timeout(400) });
      if (!response.ok) continue;
      const body = await response.json();
      if (body && body.workspace === true && Object.keys(body).length === 1) return port;
    } catch { /* Nothing is listening on this port. */ }
  }
  return null;
}

async function bind(): Promise<Backend> {
  if (backend) return backend;
  const port = await discoverPort();
  if (typeof port === 'number') {
    try {
      await readHttp(port);
      backend = stickBackend(null, port, isTauri());
      return backend;
    } catch (error) {
      if (!isTauri()) throw error;
    }
  }
  backend = stickBackend(null, null, isTauri());
  return backend;
}

async function readHttp(port: number): Promise<Data> {
  const response = await fetch(`http://127.0.0.1:${port}/workspace`, { cache: 'no-store' });
  if (!response.ok) throw Error('Orbiter could not read the workspace.');
  const raw = await response.text();
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}

function saySource() {
  if (isTauri() || typeof document === 'undefined') return;
  const caption = document.querySelector('.preview-label small');
  if (!caption) return;
  caption.textContent = previewCaption(workspaceSource, caption.textContent ?? '');
}

export function workspaceCaption() {
  return sourceCaption(workspaceSource);
}

export async function loadData(): Promise<Data> {
  const chosen = await bind();
  const data = chosen.kind === 'http'
    ? await readHttp(chosen.port)
    : chosen.kind === 'ipc'
      ? await readIpc()
      : readBrowser();
  workspaceSource = chosen.kind;
  baseline = data;
  seen = data;
  saySource();
  return data;
}

async function readIpc(): Promise<Data> {
  const raw = await invoke<string>('load_data');
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}

function readBrowser(): Data {
  const raw = localStorage.getItem('orbit-v1');
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}

/**
 * Saves the workspace. `removed` names entries deleted here, so storage can tell a deletion
 * apart from an entry this window has simply not seen yet.
 * The backend is the one `loadData` chose. If that HTTP service is down, this fails instead of
 * writing the same snapshot somewhere else.
 */
export async function saveData(data: Data, removed: string[] = []) {
  const chosen = backend ?? await bind();
  if (chosen.kind === 'http') {
    await saveHttp(chosen.port, data, removed);
    return;
  }
  if (chosen.kind === 'ipc') {
    await invoke('save_data', { json: JSON.stringify(data), removed });
    baseline = data;
    return;
  }
  localStorage.setItem('orbit-v1', JSON.stringify(data));
  baseline = data;
}

async function saveHttp(port: number, data: Data, removed: string[]) {
  const base = baseline ?? data;
  // The service merges this over the row it holds, under its lock. Merging here would use a
  // workspace that can already be out of date by the time the write arrives.
  if (!removed.length && canonical(data) === canonical(base)) {
    baseline = data;
    return;
  }
  const write = crypto.randomUUID();
  ownWrites.add(write);
  try {
    const response = await fetch(`http://127.0.0.1:${port}/workspace`, {
      method: 'PUT',
      cache: 'no-store',
      headers: { 'Content-Type': 'application/json', 'X-Orbiter-Write': write },
      body: JSON.stringify({ baseline: base, local: data, removed }),
    });
    if (!response.ok) throw Error('Orbiter could not save the workspace.');
    try { seen = await readHttp(port); } catch { /* The next read will say if the save did not land. */ }
    baseline = data;
  } catch (error) {
    if (error instanceof Error && error.message === 'Orbiter could not save the workspace.') throw error;
    throw Error('Orbiter could not save the workspace.');
  } finally {
    setTimeout(() => ownWrites.delete(write), 5000);
  }
}

/**
 * Live updates from the other window. The desktop hears the in-process notice and ignores the
 * write it just sent. A browser compares the whole entry, including a pin, and hears deletions
 * and settings. A miss is not an empty workspace.
 */
export function watchWorkspace(onChange: (change: WorkspaceChange) => void): () => void {
  let stopped = false;
  const deliver = (previous: Data, next: Data) => {
    const change = watchChanges(previous, next) as WorkspaceChange;
    if (!change.items.length && !change.removed.length && !change.settings) return;
    onChange(change);
  };
  if (isTauri()) {
    const pending = listen<{ write?: string; document?: unknown }>('workspace-changed', event => {
      if (stopped) return;
      const write = event.payload?.write;
      if (write && ownWrites.has(write)) return;
      const next = sanitizeData(event.payload?.document);
      const previous = seen ?? baseline ?? emptyData;
      seen = next;
      deliver(previous, next);
    });
    return () => { stopped = true; void pending.then(unlisten => unlisten()); };
  }
  const timer = setInterval(() => { void tick(); }, 2000);
  const tick = async () => {
    if (stopped || backend?.kind !== 'http') return;
    try {
      const next = await readHttp(backend.port);
      const previous = seen;
      seen = next;
      if (previous) deliver(previous, next);
    } catch { /* The next tick tries again. */ }
  };
  void tick();
  return () => { stopped = true; clearInterval(timer); };
}

export async function openDestination(url: string, browser = '') {
  if(isTauri()){
    if(browser) return await invoke<{ browser: string; fallback: string | null; warning: string | null }>('open_in_browser',{url,browser});
    await invoke('open_url',{url});
    return { browser: 'system default', fallback: null, warning: null };
  }
  const link=document.createElement('a'); link.href=url; link.target='_blank'; link.rel='noopener noreferrer'; link.click();
  return { browser: '', fallback: null, warning: null };
}
