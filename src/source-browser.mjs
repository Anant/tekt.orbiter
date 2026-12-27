/** Which browser indexed a chat, as Link recorded it.
 *
 *  A missing row is unknown. The name is not guessed from the user agent, and a
 *  pairing row is not an item. The mark is the small index icon for a known name. */

import { keptDefaultBrowser } from './default-browser.mjs';

const MARKS = {
  firefox: { letter: 'F', color: '#ff9a4a' },
  chrome: { letter: 'C', color: '#8ab4f8' },
  edge: { letter: 'E', color: '#7eb8ea' },
  brave: { letter: 'B', color: '#fb7a4a' },
  safari: { letter: 'S', color: '#6ec8f0' },
  arc: { letter: 'A', color: '#b4a7ff' },
  opera: { letter: 'O', color: '#ff6b7a' },
  vivaldi: { letter: 'V', color: '#f07178' },
  chromium: { letter: 'Cr', color: '#9ec1f5' },
  librewolf: { letter: 'L', color: '#6ec8ff' },
  waterfox: { letter: 'W', color: '#5eb0e5' },
};

/** @param {{ name?: string, profile?: string } | null | undefined} record */
export function indexedBrowser(record) {
  const name = typeof record?.name === 'string' ? record.name.trim() : '';
  if (!name) return null;
  const profile = typeof record?.profile === 'string' ? record.profile.trim() : '';
  return { name, profile, label: profile ? `${name} · ${profile}` : name };
}

/** A known browser has its own letter. Any other reported name still gets a mark, so the row is not blank. */
export function browserMark(name) {
  const text = String(name || '').trim();
  if (!text) return null;
  const known = MARKS[text.toLowerCase()];
  if (known) return { letter: known.letter, color: known.color };
  return { letter: [...text][0].toUpperCase(), color: '#9be6d5' };
}

/**
 * Item id to the browser Link recorded. A row with no name is not an entry.
 * @param {Array<{ id?: string, name?: string, profile?: string }> | null | undefined} rows
 * @returns {Record<string, { name: string, profile: string, label: string }>}
 */
export function sourceMap(rows) {
  /** @type {Record<string, { name: string, profile: string, label: string }>} */
  const map = {};
  for (const row of Array.isArray(rows) ? rows : []) {
    const id = typeof row?.id === 'string' ? row.id : '';
    const shown = indexedBrowser(row);
    if (!id || !shown) continue;
    map[id] = shown;
  }
  return map;
}

/**
 * The browser a spoken `open` or `ask` uses: the one that was named, else the one Link recorded.
 * `undefined` is neither, and then the default-browser settings decide as they do for a click.
 * A coarse label such as "Chrome or Edge" is not a browser Orbiter can launch, so it is neither.
 * @param {string | null | undefined} named
 * @param {{ name?: string } | null | undefined} recorded
 * @returns {string | undefined}
 */
export function spokenBrowser(named, recorded) {
  return keptDefaultBrowser(named) || keptDefaultBrowser(recorded?.name) || undefined;
}
