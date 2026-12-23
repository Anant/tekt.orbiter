import type { Item, PillPlace, Settings } from './types';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { appSettings, chatSort, keptTags, validateChatUrl } from './providers.mjs';
import { pillPlace } from './placement.mjs';
import { keptDefaultBrowser, keptProviderBrowsers } from './default-browser.mjs';
import { keptConsent } from './voice-ui.mjs';
import { keptReleaseChannel } from './updates.mjs';
import { PORTS, canonical, previewCaption, sourceCaption, stickBackend, watchChanges } from './workspace.mjs';
import { defaultVoiceSettings as defaultVoice, isKeyVendor, sanitizeSttSettings, type ModelSettings, type Selection, type VoiceSettings } from './settings/voice-contract.ts';
export type Data = { items: Item[]; settings: Settings };
const fresh = appSettings(undefined);
const defaultModels = (): ModelSettings => ({ intent: null, guide: null });
export const emptyData: Data = { items: [], settings: { grok: fresh.grok, compact: false, robot: true, insertDraft: false, microphoneConsent: 'unset', apps: fresh.apps, defaultApp: '', pillPlace: 'cursor', chatSort: 'recent', defaultBrowser: '', providerBrowsers: {}, voice: defaultVoice(), models: defaultModels() } };
function keptText(raw: unknown, max: number): string | null {
  if (typeof raw !== 'string') return null;
  const text = raw.trim();
  if (!text || text.length > max) return null;
  for (let i = 0; i < text.length; i++) if (text.charCodeAt(i) < 32) return null;
  return text;
}
function keptVoice(raw: unknown): VoiceSettings {
  const next = defaultVoice();
  if (!raw || typeof raw !== 'object') return next;
  const value = raw as Record<string, unknown>;
  next.enabled = value.enabled === true;
  next.dictation = value.dictation === true;
  next.guide = value.guide === true;
  const consent = value.consent && typeof value.consent === 'object' ? value.consent as Record<string, unknown> : null;
  if (consent && Number.isInteger(consent.version) && (consent.version as number) > 0 && (consent.version as number) <= 0xffff_ffff && Number.isInteger(consent.at) && (consent.at as number) > 0) next.consent = { version: consent.version as number, at: consent.at as number };
  next.stt = sanitizeSttSettings(value.stt);
  return next;
}
function keptSelection(raw: unknown): Selection | null {
  if (!raw || typeof raw !== 'object') return null;
  const value = raw as Record<string, unknown>;
  const path = value.path && typeof value.path === 'object' ? value.path as Record<string, unknown> : null;
  const billing = value.billing;
  if (!path || (billing !== 'subscription' && billing !== 'local' && billing !== 'own_api_key')) return null;
  if (path.kind === 'signed_in_cli' && billing === 'subscription' && typeof path.provider === 'string' && path.provider) {
    if (path.model != null && path.model !== '') {
      if (typeof path.model !== 'string' || !path.model.length || path.model.length > 100 || path.model.startsWith('-') || !/^[A-Za-z0-9._:/@-]+$/.test(path.model)) return null;
      return { path: { kind: 'signed_in_cli', provider: path.provider, model: path.model }, billing, confirmed_recipient: keptText(value.confirmed_recipient, 200) };
    }
    return { path: { kind: 'signed_in_cli', provider: path.provider }, billing, confirmed_recipient: keptText(value.confirmed_recipient, 200) };
  }
  if (path.kind === 'own_key' && billing === 'own_api_key' && isKeyVendor(path.vendor) && typeof path.model === 'string') {
    return { path: { kind: 'own_key', vendor: path.vendor, model: path.model }, billing, confirmed_recipient: keptText(value.confirmed_recipient, 200) };
  }
  if (path.kind === 'local_model' && billing === 'local' && (path.api === 'ollama' || path.api === 'openai_compatible') && typeof path.endpoint === 'string' && typeof path.model === 'string') {
    try {
      const url = new URL(path.endpoint);
      const host = url.hostname.replace(/^\[|\]$/g, '').toLowerCase();
      if ((url.protocol === 'http:' || url.protocol === 'https:') && !url.username && !url.password && (host === 'localhost' || host === '127.0.0.1' || host === '::1')) {
        return { path: { kind: 'local_model', endpoint: path.endpoint, api: path.api, model: path.model }, billing, confirmed_recipient: keptText(value.confirmed_recipient, 200) };
      }
    } catch { /* A local model that is not on this computer is dropped, never rewritten. */ }
  }
  return null;
}
function keptModels(raw: unknown): ModelSettings {
  if (!raw || typeof raw !== 'object') return defaultModels();
  const value = raw as Record<string, unknown>;
  return { intent: keptSelection(value.intent), guide: keptSelection(value.guide) };
}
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
  return { items, settings: { grok: choice.grok, compact: data.settings?.compact === true, robot: data.settings?.robot !== false, insertDraft: data.settings?.insertDraft === true, microphoneConsent: keptConsent(data.settings?.microphoneConsent), apps: choice.apps, defaultApp: choice.defaultApp, pillPlace: place, chatSort: chatSort(data.settings?.chatSort), defaultBrowser: keptDefaultBrowser(data.settings?.defaultBrowser), providerBrowsers: keptProviderBrowsers(data.settings?.providerBrowsers), voice: keptVoice(data.settings?.voice), models: keptModels(data.settings?.models), ...(updateChannel ? { updateChannel } : {}), ...(Number.isFinite(windowX) && Number.isFinite(windowY) ? { windowX, windowY } : {}), ...(Number.isFinite(windowPhysicalX) && Number.isFinite(windowPhysicalY) ? { windowPhysicalX, windowPhysicalY } : {}) } };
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

export type ProviderText = { provider: string; on: boolean; enabledAt: number | null; chats: number; chatsWithText: number; messages: number };
export type RecallSource = { item: Item; matchedIn: ('text' | 'title')[]; snippets: { role: 'user' | 'assistant'; text: string }[] };
export type Recall = { query: string; terms: string[]; sources: RecallSource[]; titlesOnly: boolean; note: string };

/** Message text never rides in the workspace document, so it has its own calls. A preview page
 *  with no desktop app behind it has nowhere to keep text, and says so. */
async function textCall<T>(path: string, body?: unknown): Promise<T> {
  const chosen = await bind();
  if (chosen.kind !== 'http') throw Error('Message text needs the Orbiter desktop app.');
  const response = await fetch(`http://127.0.0.1:${chosen.port}${path}`, body === undefined
    ? { cache: 'no-store' }
    : { method: 'PUT', cache: 'no-store', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
  const answer = await response.json();
  if (!response.ok) throw Error(answer.error);
  return answer;
}

export async function messageTextStatus(): Promise<ProviderText[]> {
  return isTauri() ? invoke('message_text_status') : textCall('/message-text');
}

export async function setMessageText(provider: string, on: boolean): Promise<ProviderText[]> {
  return isTauri() ? invoke('message_text_set', { provider, on }) : textCall('/message-text', { provider, on });
}

export async function recall(query: string): Promise<Recall> {
  return isTauri() ? invoke('recall', { query }) : textCall(`/recall?q=${encodeURIComponent(query)}`);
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
