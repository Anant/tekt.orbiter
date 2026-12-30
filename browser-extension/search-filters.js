// Full-page search filters. Provider and type go to GET /search. Pinned and tags do not, so
// those two run on the matches Orbiter already returned.

export const TYPES = [['all', 'All'], ['chat', 'Chats'], ['project', 'Projects'], ['bot', 'Bots']];

export function emptyFilters() {
  return { provider: 'all', type: 'all', pinned: false, tag: '' };
}

export function activeFilterCount(filters) {
  const next = filters ?? emptyFilters();
  let count = 0;
  if (next.provider && next.provider !== 'all') count += 1;
  if (next.type && next.type !== 'all') count += 1;
  if (next.pinned) count += 1;
  if (next.tag) count += 1;
  return count;
}

export function applyLocalFilters(matches, filters) {
  const next = filters ?? emptyFilters();
  return (Array.isArray(matches) ? matches : []).filter(item => {
    if (next.pinned && item?.pinned !== true) return false;
    if (next.tag && !(item?.tags ?? []).includes(next.tag)) return false;
    return true;
  });
}

export function tagsIn(matches) {
  const seen = new Set();
  for (const item of matches ?? []) {
    for (const tag of item?.tags ?? []) {
      if (typeof tag === 'string' && tag) seen.add(tag);
    }
  }
  return [...seen].sort((a, b) => a.localeCompare(b));
}
