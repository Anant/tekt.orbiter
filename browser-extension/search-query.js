// Highlighting is a regular expression over titles. A typed `{` is a quantifier unless it is
// escaped, and an uncaught SyntaxError used to look like "Orbiter not running".

/** Escape regex and glob metacharacters so a query is always a literal highlight. */
export function escapeRegExp(term) {
  return String(term ?? '').replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** A case-insensitive highlight of every whitespace-separated term, or null when there is none. */
export function highlightPattern(query) {
  const terms = String(query ?? '').trim().split(/\s+/).filter(Boolean).map(escapeRegExp);
  if (!terms.length) return null;
  try {
    return new RegExp('(' + terms.join('|') + ')', 'iu');
  } catch {
    return null;
  }
}

/** Drop `q` from an extension page URL. The query stays in the field, not the address bar. */
export function urlWithoutQuery(href) {
  const url = new URL(href);
  url.searchParams.delete('q');
  return url;
}

export const SEARCH_DRAFT_KEY = 'orbiterSearchDraft';

/** Popup handoff seeds a new tab. A reload keeps the per-tab draft, including an unsent prompt. */
export function seedSearchInput({ pending, draft, fromUrl } = {}) {
  if (typeof pending === 'string' && pending) return pending;
  if (typeof draft === 'string' && draft) return draft;
  if (typeof fromUrl === 'string' && fromUrl) return fromUrl;
  return '';
}

export function readSearchDraft(storage) {
  try {
    const value = storage?.getItem?.(SEARCH_DRAFT_KEY);
    return typeof value === 'string' ? value : '';
  } catch {
    return '';
  }
}

export function writeSearchDraft(storage, raw) {
  try {
    storage?.setItem?.(SEARCH_DRAFT_KEY, String(raw ?? ''));
  } catch {
    // Private mode can refuse sessionStorage. The field still works for this load.
  }
}
