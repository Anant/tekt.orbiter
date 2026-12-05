import type { Item, Settings } from './types';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { validateChatUrl } from './providers.mjs';
export type Data = { items: Item[]; settings: Settings };
export const emptyData: Data = { items: [], settings: { grok: false, compact: false, robot: true } };
export function sanitizeData(raw: unknown): Data {
  if (!raw || typeof raw !== 'object') return emptyData;
  const data = raw as Partial<Data>;
  const items = (Array.isArray(data.items) ? data.items : []).filter((item): item is Item => !!item && typeof item.id === 'string' && typeof item.title === 'string' && ['chat','project'].includes(item.type) && typeof item.provider === 'string' && typeof item.url === 'string' && (item.type === 'project' || !!validateChatUrl(item.url,item.provider)))
    .map(item => ({...item, folder: typeof item.folder === 'string' ? item.folder : '', note: typeof item.note === 'string' ? item.note : '', pinned: !!item.pinned, updated: Number.isFinite(item.updated) ? item.updated : 0}));
  // The robot is on unless it was turned off, so an older workspace keeps the look it had.
  return { items, settings: { grok: data.settings?.grok === true, compact: data.settings?.compact === true, robot: data.settings?.robot !== false } };
}
/** Where the last successful read came from. The preview says so when Orbit is not running. */
export type WorkspaceSource = 'http' | 'ipc' | 'browser';
export let workspaceSource: WorkspaceSource = 'browser';

const PORTS = [41489, 41490, 41491, 41492, 41493];

async function probeWorkspace(): Promise<number | null> {
  for (const port of PORTS) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/health`, { signal: AbortSignal.timeout(400) });
      if (response.ok && (await response.json())?.workspace === true) return port;
    } catch { /* Nothing is listening on this port. */ }
  }
  return null;
}

async function workspacePort(): Promise<number | null> {
  if (isTauri()) {
    try {
      const known = await invoke<number | null>('workspace_port');
      if (typeof known === 'number') return known;
    } catch { /* The workspace service did not start; the desktop connection is still there. */ }
  }
  return probeWorkspace();
}

async function readHttp(port: number): Promise<Data> {
  const response = await fetch(`http://127.0.0.1:${port}/workspace`);
  if (!response.ok) throw Error('Orbit could not read the workspace.');
  const raw = await response.text();
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}

export async function loadData(): Promise<Data> {
  const port = await workspacePort();
  if (port) {
    try {
      const data = await readHttp(port);
      workspaceSource = 'http';
      return data;
    } catch (error) {
      if (!isTauri()) throw error;
    }
  }
  if (isTauri()) {
    workspaceSource = 'ipc';
    const raw = await invoke<string>('load_data');
    return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
  }
  workspaceSource = 'browser';
  const raw = localStorage.getItem('orbit-v1');
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}
/**
 * Saves the workspace. `removed` names entries deleted here, so the native side can tell a deletion
 * apart from an entry this window has simply not seen yet — the companion service writes to the
 * same storage while an import is running.
 */
export async function saveData(data: Data, removed: string[] = []) {
  const json=JSON.stringify(data);
  const port = await workspacePort();
  if (port) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/workspace`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ ...data, removed }),
      });
      if (response.ok) return;
      if (!isTauri()) throw Error('Orbit could not save the workspace.');
    } catch (error) {
      if (!isTauri()) throw error;
    }
  }
  if(isTauri()) await invoke('save_data', { json, removed });
  else localStorage.setItem('orbit-v1',json);
}

/** Live updates. The desktop hears the in-process event; a browser polls the same workspace. */
export function watchWorkspace(onItems: (items: Item[]) => void): () => void {
  if (isTauri()) {
    const pending = listen<Item[]>('chats-added', event => onItems(event.payload ?? []));
    return () => { void pending.then(unlisten => unlisten()); };
  }
  let stopped = false;
  let primed = false;
  const known = new Map<string, string>();
  const tick = async () => {
    if (stopped) return;
    const port = await workspacePort();
    if (!port) return;
    try {
      const data = await readHttp(port);
      const changed = data.items.filter(item => {
        const stamp = `${item.updated}:${item.title}:${item.projectId ?? ''}`;
        const before = known.get(item.id);
        known.set(item.id, stamp);
        return primed && before !== stamp;
      });
      primed = true;
      if (changed.length) onItems(changed);
    } catch { /* The next tick tries again. A quiet miss is not an empty workspace. */ }
  };
  const timer = setInterval(() => void tick(), 2000);
  void tick();
  return () => { stopped = true; clearInterval(timer); };
}
export async function openDestination(url: string) {
  if(isTauri()) await invoke('open_url',{url});
  else { const link=document.createElement('a'); link.href=url; link.target='_blank'; link.rel='noopener noreferrer'; link.click(); }
}
