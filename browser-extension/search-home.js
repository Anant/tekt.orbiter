// Home-page data and keyboard for Link's full search. The page draws; this file decides.

export const TILE_ROWS = 4;
export const CONTINUE_COUNT = 3;
export const HOME_ORDER_KEY = 'homeProviderOrder';
export const HIDE_TITLES_KEY = 'hideHomeTitles';

export function projectNoun(provider) {
  return provider === 'gemini' ? 'Gems' : 'Projects';
}

/** The browser new tab loads search.html. Open full search marks the tab with full=1. */
export function isNewTabPage(locationLike, manifest) {
  try {
    const params = new URL(locationLike?.href ?? '', 'https://orbiter.invalid').searchParams;
    if (params.get('full') === '1') return false;
    if (params.get('newtab') === '1') return true;
  } catch {
    return false;
  }
  return manifest?.chrome_url_overrides?.newtab === 'search.html';
}

/** Enter belongs to a focused button or link. The search field keeps the resume shortcut. */
export function defersEnter(target, field) {
  if (!target || target === field) return false;
  const tag = String(target.tagName || target.tag || '').toUpperCase();
  return tag === 'BUTTON' || tag === 'A' || tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA'
    || target.isContentEditable === true;
}

/** Compact in tiles (12m); longer on the Continue strip (12 min ago). */
export function relativeTime(updated, now = Date.now(), compact = true) {
  const at = Number(updated);
  if (!Number.isFinite(at) || at <= 0) return '';
  const delta = Math.max(0, now - at);
  const minute = 60_000;
  const hour = 60 * minute;
  const day = 24 * hour;
  if (delta < minute) return compact ? 'now' : 'just now';
  if (delta < hour) {
    const n = Math.max(1, Math.floor(delta / minute));
    return compact ? `${n}m` : `${n} min ago`;
  }
  if (delta < day) {
    const n = Math.floor(delta / hour);
    return compact ? `${n}h` : `${n} hr ago`;
  }
  const n = Math.floor(delta / day);
  if (n < 30) return compact ? `${n}d` : `${n} day${n === 1 ? '' : 's'} ago`;
  const months = Math.floor(n / 30);
  if (months < 12) return compact ? `${months}mo` : `${months} mo ago`;
  const years = Math.floor(n / 365);
  return compact ? `${years}y` : `${years} yr ago`;
}

export function byRecent(items) {
  return [...(items ?? [])].sort((a, b) => (Number(b?.updated) || 0) - (Number(a?.updated) || 0)
    || String(a?.id ?? '').localeCompare(String(b?.id ?? '')));
}

export function continueThreads(chats, limit = CONTINUE_COUNT) {
  return byRecent((chats ?? []).filter(item => item?.type !== 'project')).slice(0, limit);
}

export function tileRows(items, limit = TILE_ROWS) {
  return byRecent(items).slice(0, limit);
}

export function providerOrder(saved, catalog) {
  const ids = (catalog ?? []).map(provider => provider.id);
  const kept = (Array.isArray(saved) ? saved : []).filter(id => ids.includes(id));
  return [...kept, ...ids.filter(id => !kept.includes(id))];
}

export function moveProvider(order, id, delta) {
  const next = [...order];
  const at = next.indexOf(id);
  const to = at + delta;
  if (at < 0 || to < 0 || to >= next.length) return next;
  next.splice(at, 1);
  next.splice(to, 0, id);
  return next;
}

function problemLines(importState) {
  return [...(importState?.problems ?? []), importState?.error ?? ''].map(String).filter(Boolean);
}

export function signedOutProviderIds(importState, catalog) {
  const lines = problemLines(importState).map(line => line.toLowerCase());
  const ids = new Set();
  for (const provider of catalog ?? []) {
    const name = String(provider.name ?? '').toLowerCase();
    if (lines.some(line => /sign in/.test(line) && (line.includes(name) || line.includes(provider.id)))) {
      ids.add(provider.id);
    }
  }
  return ids;
}

export function indexingProviderId(importState, catalog) {
  if (importState?.running !== true) return null;
  const label = String(importState.provider ?? '').toLowerCase();
  if (!label) return catalog?.[0]?.id ?? null;
  const hit = (catalog ?? []).find(provider => label.includes(provider.id) || label.includes(String(provider.name).toLowerCase()));
  return hit?.id ?? null;
}

/**
 * Tiles for providers that have index rows, are signed out with a last sync, or are indexing.
 * Everyone else collapses into Not connected. Order is the saved tile order.
 */
export function homeTiles({ catalog, order, chats = {}, projects = {}, importState, now = Date.now() } = {}) {
  const signedOut = signedOutProviderIds(importState, catalog);
  const indexing = indexingProviderId(importState, catalog);
  const tiles = [];
  const disconnected = [];
  for (const id of providerOrder(order, catalog)) {
    const provider = catalog.find(entry => entry.id === id);
    if (!provider) continue;
    const chatRows = tileRows(chats[id] ?? []);
    const projectRows = tileRows(projects[id] ?? []);
    const indexingHere = indexing === id;
    const signedOutHere = signedOut.has(id);
    const hasRows = chatRows.length + projectRows.length > 0;
    if (!hasRows && !indexingHere && !signedOutHere) {
      disconnected.push(provider);
      continue;
    }
    tiles.push({
      provider,
      chats: chatRows,
      projects: projectRows,
      signedOut: signedOutHere,
      indexing: indexingHere,
      lastSync: Number(importState?.at) || 0,
      noun: projectNoun(id),
      now,
    });
  }
  return { tiles, disconnected, continue: continueThreads(Object.values(chats).flat()) };
}

export function linkTarget(newtab) {
  return newtab ? '_self' : '_blank';
}

/**
 * Keyboard for the home and the results. `mode` is `home` or `search`.
 * Digits jump to a tile. Slash focuses search unless the field already has the key.
 */
export function keyboardAction(event, { mode, inField, tileCount = 0, resultCount = 0, selected = -1 } = {}) {
  if (!event || event.isComposing) return null;
  const key = event.key;
  const meta = event.metaKey || event.ctrlKey;
  if (key === '/' && !inField && !meta && !event.altKey) return { type: 'focus' };
  if (key === 'Escape') return { type: 'clear' };
  if (mode === 'home' && !meta && !event.altKey && /^[1-6]$/.test(key) && !inField) {
    const index = Number(key) - 1;
    if (index < tileCount) return { type: 'jump', index };
  }
  if (key === 'ArrowDown' || key === 'ArrowUp') {
    const count = mode === 'search' ? resultCount : tileCount;
    if (!count) return { type: 'move', selected };
    const next = key === 'ArrowDown'
      ? Math.min(count - 1, selected + 1)
      : selected < 0 ? count - 1 : Math.max(0, selected - 1);
    return { type: 'move', selected: next };
  }
  if (key === 'Enter') {
    if (meta) return { type: 'open-background' };
    return { type: 'resume' };
  }
  return null;
}
