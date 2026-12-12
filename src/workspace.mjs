// The workspace read and write, as data the HTTP service and the window can share.
// The companion service is a different listener: write-only, and only for a paired extension.

export const PORTS = [41489, 41490, 41491, 41492, 41493];

const STOCK_CAPTION = 'The floating companion runs in the desktop app.';

export function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(',')}]`;
  if (value && typeof value === 'object') {
    return `{${Object.keys(value)
      .filter(key => value[key] !== undefined)
      .sort()
      .map(key => `${JSON.stringify(key)}:${canonical(value[key])}`)
      .join(',')}}`;
  }
  const encoded = JSON.stringify(value);
  return encoded === undefined ? 'null' : encoded;
}

/**
 * The first choice sticks. A later probe must not move a save onto another store.
 * @param {{ kind: 'http', port: number } | { kind: 'ipc' } | { kind: 'browser' } | null} current
 * @param {number | null} discovered
 * @param {boolean} tauri
 * @returns {{ kind: 'http', port: number } | { kind: 'ipc' } | { kind: 'browser' }}
 */
export function stickBackend(current, discovered, tauri) {
  if (current) return current;
  if (typeof discovered === 'number') return { kind: 'http', port: discovered };
  return { kind: tauri ? 'ipc' : 'browser' };
}

export function sourceCaption(source) {
  if (source === 'http') return 'Reading the workspace from Orbiter on this computer.';
  if (source === 'browser') return 'Orbiter is not running, so this preview is using this browser only.';
  return '';
}

/**
 * What this window actually changed, laid over the workspace as it is now.
 * An untouched pin, note, folder, or setting is left out, so a stale copy cannot put it back.
 * An entry the server no longer has is left out too, unless this window just created it.
 */
export function mergeWorkspace(baseline, local, fresh, removed = []) {
  const gone = new Set((removed || []).filter(id => typeof id === 'string' && id));
  const baseById = new Map((baseline?.items || []).map(item => [item.id, item]));
  const freshById = new Map((fresh?.items || []).map(item => [item.id, item]));
  const items = [];
  for (const item of local?.items || []) {
    if (!item || gone.has(item.id)) continue;
    const base = baseById.get(item.id);
    const server = freshById.get(item.id);
    if (!server) {
      // A copy this window has not touched must not bring back an entry that was deleted.
      // A new entry, or one this window has since edited, is still this window's write.
      if (!base || canonical(base) !== canonical(item)) items.push(item);
      continue;
    }
    if (base && canonical(base) === canonical(item)) continue;
    items.push(base ? overlay(base, item, server) : item);
  }
  const settings = {};
  const baseSettings = baseline?.settings || {};
  const localSettings = local?.settings || {};
  for (const key of Object.keys(localSettings)) {
    if (canonical(localSettings[key]) !== canonical(baseSettings[key])) settings[key] = localSettings[key];
  }
  return { items, settings, removed: [...gone] };
}

function overlay(base, local, server) {
  const next = { ...server };
  const keys = new Set([...Object.keys(base), ...Object.keys(local)]);
  for (const key of keys) {
    if (key === 'id') continue;
    if (canonical(local[key]) !== canonical(base[key])) next[key] = local[key];
  }
  return next;
}

/** Every field counts. A pin does not move `updated`, and a deletion is not an empty item list. */
export function watchChanges(previous, next) {
  const before = new Map((previous?.items || []).map(item => [item.id, item]));
  const afterIds = new Set();
  const items = [];
  for (const item of next?.items || []) {
    afterIds.add(item.id);
    const prior = before.get(item.id);
    if (!prior || canonical(prior) !== canonical(item)) items.push(item);
  }
  const removed = [];
  for (const item of previous?.items || []) {
    if (!afterIds.has(item.id)) removed.push(item.id);
  }
  const settingsChanged = canonical(previous?.settings || {}) !== canonical(next?.settings || {});
  return settingsChanged
    ? { items, removed, settings: next?.settings || {} }
    : { items, removed };
}

export function previewCaption(source, current) {
  if (current !== STOCK_CAPTION) return current;
  return sourceCaption(source) || current;
}
