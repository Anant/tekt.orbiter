// What a spoken search puts in Find. The words, the prompt and the rows arrive apart and stay
// apart: the typed "search > prompt" splits at the first ">", and a saved title may contain one.
import { splitFindPrompt } from '../browser-extension/prime.js';

/**
 * `prompt` is null when nothing was asked, and '' while it is being retyped. `browser` is the one
 * "open GTM in Firefox" named when more than one item matched, or ''.
 * @typedef {{prompt: string | null, ids: string[], provider: string, scope: string, browser: string}} Spoken
 */

/** @returns {Spoken} */
export function spokenFind({ provider = 'all', scope = 'all', prompt = '', ids = /** @type {string[]} */ ([]), browser = '' }) {
  return { prompt: prompt || null, ids, provider, scope, browser };
}

/**
 * The search and the prompt that Find acts on.
 * @param {string} query
 * @param {Spoken | null} spoken
 */
export function findRequest(query, spoken) {
  return spoken ? { query: query.trim(), prompt: (spoken.prompt ?? '').trim() } : splitFindPrompt(query);
}

/**
 * Typing in the box searches again. A prompt outlives that, so a name that was misheard can be
 * put right without saying the rest again. A named browser does not, because nothing on screen
 * would still say so.
 * @param {Spoken | null} spoken
 */
export function retyped(spoken) {
  return spoken?.prompt ? { ...spoken, ids: [], browser: '' } : null;
}

/**
 * The rows voice already chose, or null to search. A bot's spoken alias is in no index, so
 * searching for it again finds nothing. Changing a filter searches again.
 * @template {{id: string}} T
 * @param {T[]} items
 * @param {Spoken | null} spoken
 * @param {string} provider
 * @param {string} scope
 * @returns {T[] | null}
 */
export function chosenRows(items, spoken, provider, scope) {
  if (!spoken?.ids.length || spoken.provider !== provider || spoken.scope !== scope) return null;
  return spoken.ids.flatMap(id => items.find(item => item.id === id) ?? []);
}
