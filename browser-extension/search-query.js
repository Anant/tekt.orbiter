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
