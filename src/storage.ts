import type { Item, PillPlace, Settings } from './types';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { appSettings, chatSort, keptTags, validateChatUrl } from './providers.mjs';
import { pillPlace } from './placement.mjs';
export type Data = { items: Item[]; settings: Settings };
const fresh = appSettings(undefined);
export const emptyData: Data = { items: [], settings: { grok: fresh.grok, compact: false, robot: true, apps: fresh.apps, defaultApp: '', pillPlace: 'cursor', chatSort: 'recent' } };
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
  return { items, settings: { grok: choice.grok, compact: data.settings?.compact === true, robot: data.settings?.robot !== false, apps: choice.apps, defaultApp: choice.defaultApp, pillPlace: place, chatSort: chatSort(data.settings?.chatSort), ...(Number.isFinite(windowX) && Number.isFinite(windowY) ? { windowX, windowY } : {}), ...(Number.isFinite(windowPhysicalX) && Number.isFinite(windowPhysicalY) ? { windowPhysicalX, windowPhysicalY } : {}) } };
}
export async function loadData(): Promise<Data> {
  const raw = isTauri() ? await invoke<string>('load_data') : localStorage.getItem('orbit-v1');
  return raw ? sanitizeData(JSON.parse(raw)) : emptyData;
}
/**
 * Saves the workspace. `removed` names entries deleted here, so the native side can tell a deletion
 * apart from an entry this window has simply not seen yet — the companion service writes to the
 * same storage while an import is running.
 */
export async function saveData(data: Data, removed: string[] = []) {
  const json=JSON.stringify(data);
  if(isTauri()) await invoke('save_data', { json, removed });
  else localStorage.setItem('orbit-v1',json);
}
export async function openDestination(url: string) {
  if(isTauri()) await invoke('open_url',{url});
  else { const link=document.createElement('a'); link.href=url; link.target='_blank'; link.rel='noopener noreferrer'; link.click(); }
}
