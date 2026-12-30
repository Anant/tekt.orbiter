// Virtual projects (#34): a view over the index, keyed by a normalized project name.
// Lives in the extension so an unpacked checkout can load it. Desktop re-exports this file.
// Upstream rows stay separate. Nothing here writes a merged project or a transcript.

const titleCollator = new Intl.Collator('en', { sensitivity: 'accent' });

function isBot(item) {
  return Array.isArray(item?.tags) && item.tags.includes('bot');
}

function chatSort(value) {
  return value === 'alpha' ? 'alpha' : 'recent';
}

/**
 * The shelf key. Trim, lowercase, no spaces around `/`, remaining spaces become `-`.
 * A leading-dot control name stays a leading-dot name: `.inbox` is not `inbox`.
 * Empty titles have no key, so two unnamed rows never collapse into one shelf.
 */
export function canonicalKey(title) {
  const trimmed = String(title ?? '').trim().toLowerCase();
  if (!trimmed) return '';
  const slashed = trimmed.replace(/\s*\/\s*/g, '/');
  return slashed.replace(/\s+/g, '-');
}

function tagsOf(item) {
  return Array.isArray(item?.tags) ? item.tags.join(' ') : '';
}

function projectHay(item) {
  return `${item.title} ${canonicalKey(item.title)} ${item.note || ''} ${item.provider} ${item.url || ''} ${item.folder || ''} ${tagsOf(item)}`.toLowerCase();
}

function chatHay(item, project) {
  const shelf = project ? ` ${project.title} ${canonicalKey(project.title)}` : '';
  return `${item.title} ${item.note || ''} ${item.provider} ${item.url || ''} ${item.folder || ''} ${tagsOf(item)}${shelf}`.toLowerCase();
}

function byTitle(a, b) {
  return titleCollator.compare(String(a.title || ''), String(b.title || '')) || b.updated - a.updated;
}

function matchesScope(item, type) {
  if (!type || type === 'all') return true;
  if (type === 'bot') return item.type === 'project' && isBot(item);
  if (type === 'project') return item.type === 'project' && !isBot(item);
  return item.type === type;
}

function projectsById(items) {
  const map = new Map();
  for (const item of items) if (item?.type === 'project' && item.id) map.set(item.id, item);
  return map;
}

/**
 * Find matches a chat on its own L0 fields, and also when the project it is filed under
 * matches. Searching `.inbox` therefore lists chats from every `.inbox` project.
 */
export function searchWithShelves(items, query, provider = 'all', type = 'all', sort = 'recent') {
  const words = String(query ?? '').trim().toLowerCase().split(/\s+/).filter(Boolean);
  const order = chatSort(sort) === 'alpha' ? byTitle : (a, b) => b.updated - a.updated;
  const projects = projectsById(items);
  return items.filter(item => {
    if (provider !== 'all' && item.provider !== provider) return false;
    if (!matchesScope(item, type)) return false;
    if (!words.length) return true;
    const hay = item.type === 'chat' ? chatHay(item, projects.get(item.projectId)) : projectHay(item);
    return words.every(word => hay.includes(word));
  }).sort((a, b) => ((b.pinned ? 1 : 0) - (a.pinned ? 1 : 0)) || order(a, b));
}

function shelfTitle(members) {
  const newest = [...members].sort((a, b) => b.updated - a.updated)[0];
  return newest?.title || members[0]?.title || '';
}

function sourcesOf(members) {
  const seen = new Set();
  const sources = [];
  for (const member of members) {
    const provider = member.provider || '';
    const accountId = typeof member.accountId === 'string' ? member.accountId : '';
    const id = `${provider}\0${accountId}`;
    if (seen.has(id)) continue;
    seen.add(id);
    sources.push({ provider, accountId });
  }
  return sources;
}

/**
 * Group non-bot projects whose canonical keys match. A key that appears once is still a
 * shelf, so Virtual mode does not hide a project that exists on only one tool.
 * Bots stay out: they have their own list.
 */
export function virtualShelves(projects, sort = 'recent') {
  const groups = new Map();
  for (const project of projects) {
    if (!project || project.type !== 'project' || isBot(project)) continue;
    const key = canonicalKey(project.title) || `id:${project.id}`;
    const list = groups.get(key);
    if (list) list.push(project);
    else groups.set(key, [project]);
  }
  const shelves = [...groups.entries()].map(([key, members]) => {
    const ordered = [...members].sort((a, b) => b.updated - a.updated);
    return {
      key,
      title: shelfTitle(ordered),
      members: ordered,
      providers: [...new Set(ordered.map(member => member.provider))],
      sources: sourcesOf(ordered),
      pinned: ordered.some(member => member.pinned),
      updated: Math.max(0, ...ordered.map(member => member.updated || 0)),
    };
  });
  const order = chatSort(sort) === 'alpha' ? byTitle : (a, b) => b.updated - a.updated;
  return shelves.sort((a, b) => ((b.pinned ? 1 : 0) - (a.pinned ? 1 : 0)) || order(a, b));
}

/** Chats filed under any member of the shelf, optionally narrowed to one provider. */
export function chatsOfShelf(items, shelf, provider = 'all') {
  const ids = new Set((shelf?.members ?? []).map(member => member.id));
  return items.filter(item => item.type === 'chat' && ids.has(item.projectId) && (provider === 'all' || item.provider === provider));
}

export function shelfByKey(items, key) {
  if (!key) return null;
  const projects = items.filter(item => item.type === 'project' && !isBot(item));
  return virtualShelves(projects).find(shelf => shelf.key === key) ?? null;
}

/** Link's project list: same shelves, members kept so a click can name every source. */
export function groupProjectMatches(matches) {
  const projects = [];
  const rest = [];
  for (const item of matches ?? []) {
    if (item?.type === 'project' && !isBot(item)) projects.push(item);
    else rest.push(item);
  }
  return { shelves: virtualShelves(projects), rest };
}

/**
 * The member a save can file under without guessing. One remaining member is unambiguous.
 * Several members, including two accounts of the same tool, leave the choice to the person.
 */
export function filingMember(shelf, provider = 'all') {
  const members = (shelf?.members ?? []).filter(member => provider === 'all' || member.provider === provider);
  return members.length === 1 ? members[0] : null;
}
