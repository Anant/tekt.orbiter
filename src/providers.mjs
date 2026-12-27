export const providers = [
  { id: 'claude', name: 'Claude', mark: 'C', color: '#dfaa88', url: 'https://claude.ai/new', kind: 'web' },
  { id: 'chatgpt', name: 'ChatGPT', mark: 'G', color: '#8fceb7', url: 'https://chatgpt.com/', kind: 'web' },
  { id: 'codex', name: 'Codex', mark: '>', color: '#a7bded', url: 'https://chatgpt.com/codex', kind: 'code' },
  { id: 'claude-code', name: 'Claude Code', mark: '/>', color: '#e2b791', url: 'https://claude.ai/code', kind: 'code' },
  { id: 'grok', name: 'Grok', mark: 'X', color: '#ccd4dc', url: 'https://grok.com/', kind: 'web' },
  { id: 'gemini', name: 'Gemini', mark: 'Ge', color: '#9bb7f0', url: 'https://gemini.google.com/app', kind: 'web' },
  { id: 'copilot', name: 'Copilot', mark: 'Co', color: '#e7b3d1', url: 'https://copilot.com/', kind: 'web' }
];
export function validateChatUrl(value, provider) {
  try {
    const url = new URL(value);
    const hosts = { claude: ['claude.ai'], chatgpt: ['chatgpt.com'], codex: ['chatgpt.com'], 'claude-code': ['claude.ai'], grok: ['grok.com'], gemini: ['gemini.google.com'], copilot: ['copilot.microsoft.com', 'copilot.com', 'm365.cloud.microsoft'] };
    if (url.protocol !== 'https:' || url.username || url.password || url.port || !hosts[provider]?.includes(url.hostname)) return null;
    return url.href;
  } catch { return null; }
}
/** Recent is the list people already have. Anything else, including a missing value, stays recent. */
export function chatSort(value) {
  return value === 'alpha' ? 'alpha' : 'recent';
}

// Code-unit order puts “Éclair” after “Zebra”. English dictionary order keeps the accent with its letter, and does not follow the machine locale.
const titleCollator = new Intl.Collator('en', { sensitivity: 'accent' });

function byTitle(a, b) {
  return titleCollator.compare(String(a.title || ''), String(b.title || '')) || b.updated - a.updated;
}

/** Chats, projects, and bots are three lists. A bot is stored as a project. A chat someone labeled bot stays a chat. */
function matchesScope(item, type) {
  if (!type || type === 'all') return true;
  if (type === 'bot') return item.type === 'project' && isBot(item);
  if (type === 'project') return item.type === 'project' && !isBot(item);
  return item.type === type;
}

export function searchItems(items, query, provider = 'all', type = 'all', sort = 'recent') {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  // Pins stay first in either order. Alphabetical does not bury a chat someone pinned.
  const order = chatSort(sort) === 'alpha' ? byTitle : (a, b) => b.updated - a.updated;
  return items.filter(item => (provider === 'all' || item.provider === provider) && matchesScope(item, type) && words.every(word => `${item.title} ${item.note || ''} ${item.provider} ${item.url || ''} ${item.folder || ''} ${tagsOf(item)}`.toLowerCase().includes(word)))
    .sort((a, b) => (b.pinned - a.pinned) || order(a, b));
}

/**
 * The accounts a provider's rows came from (#31), only when there are two or more to tell apart.
 * The key is what the import stored: an organization or account id, never an email. No provider
 * name for it is read yet, so the label is the end of the id: stable, and the same on every run.
 * Rows saved before the import recorded an account are listed last as "not recorded".
 */
export function accountsOf(items, provider) {
  const counts = new Map();
  for (const item of items) {
    if (item.provider !== provider) continue;
    const id = typeof item.accountId === 'string' ? item.accountId : '';
    counts.set(id, (counts.get(id) ?? 0) + 1);
  }
  const known = [...counts.keys()].filter(Boolean).sort();
  if (known.length < 2) return [];
  return [...known, ...(counts.has('') ? [''] : [])]
    .map(id => ({ id, label: accountLabel(id), count: counts.get(id) }));
}

export function accountLabel(id) {
  return id ? `Account …${id.slice(-4)}` : 'Account not recorded';
}

/** `account` is `all`, an account id, or `''` for rows with none recorded. */
export function inAccount(item, account) {
  return account === 'all' || (typeof item.accountId === 'string' ? item.accountId : '') === account;
}

export const LAUNCH_IDS = ['claude', 'chatgpt', 'grok', 'gemini', 'copilot'];

function tagsOf(item) {
  return Array.isArray(item?.tags) ? item.tags.join(' ') : '';
}

/** A project row that is a bot. The icon is the marker; the title stays the provider's name. */
export function isBot(item) {
  return Array.isArray(item?.tags) && item.tags.includes('bot');
}

/** Tags the workspace may keep. `bot` is one of them; a label the person added is too. */
export function keptTags(tags) {
  if (!Array.isArray(tags)) return [];
  const seen = new Set();
  const kept = [];
  for (const tag of tags) {
    if (typeof tag !== 'string') continue;
    const text = tag.trim();
    if (!text || [...text].length > 40 || /[\u0000-\u001f]/.test(text) || seen.has(text)) continue;
    seen.add(text);
    kept.push(text);
  }
  return kept;
}

/**
 * Which launcher apps are on.
 *
 * An older workspace has no `apps` object. Claude, ChatGPT, and Grok all start on: Grok chats
 * were already imported while the old Show Grok switch only hid the launcher, and that switch
 * is not a choice we can tell from the default. A provider added later also starts on when
 * the saved `apps` object does not name it. Turning an app off in `apps` is what hides it.
 * A save that turned every app off is repaired to Claude: one app has to stay on.
 */
export function appSettings(settings) {
  const stored = settings?.apps;
  const hasStored = !!stored && typeof stored === 'object' && !Array.isArray(stored);
  const on = id => (hasStored ? stored[id] !== false : true);
  // A literal, so the desktop types stay in step with LAUNCH_IDS.
  const apps = { claude: on('claude'), chatgpt: on('chatgpt'), grok: on('grok'), gemini: on('gemini'), copilot: on('copilot') };
  if (LAUNCH_IDS.every(id => !apps[id])) apps.claude = true;
  const requested = typeof settings?.defaultApp === 'string' ? settings.defaultApp : '';
  const defaultApp = LAUNCH_IDS.includes(requested) && apps[requested] === true ? requested : '';
  return { apps, defaultApp, grok: apps.grok };
}

const APP_NAMES = { claude: 'Claude', chatgpt: 'ChatGPT', grok: 'Grok', gemini: 'Gemini', copilot: 'Copilot' };

/** Turn an app on or off, or set the optional default. Refuses to turn the last one off. */
export function changeApp(settings, id, action) {
  const current = appSettings(settings);
  const apps = { ...current.apps };
  if (!LAUNCH_IDS.includes(id)) {
    return { apps, defaultApp: current.defaultApp, grok: apps.grok, ok: false, reason: 'That app is not one Orbiter can turn on.' };
  }
  if (action === 'default') {
    if (!apps[id]) {
      return { apps, defaultApp: current.defaultApp, grok: apps.grok, ok: false, reason: `Turn ${APP_NAMES[id]} on before making it the default.` };
    }
    const defaultApp = current.defaultApp === id ? '' : id;
    return { apps, defaultApp, grok: apps.grok, ok: true, reason: '' };
  }
  if (apps[id]) {
    if (LAUNCH_IDS.filter(app => apps[app]).length <= 1) {
      return { apps, defaultApp: current.defaultApp, grok: apps.grok, ok: false, reason: 'At least one app stays on.' };
    }
    apps[id] = false;
    return { apps, defaultApp: current.defaultApp === id ? '' : current.defaultApp, grok: apps.grok, ok: true, reason: '' };
  }
  apps[id] = true;
  return { apps, defaultApp: current.defaultApp, grok: apps.grok, ok: true, reason: '' };
}

/** Web apps that are on, with the default first. New chat uses this list. */
export function launchApps(settings) {
  const { apps, defaultApp } = appSettings(settings);
  const list = providers.filter(provider => provider.kind === 'web' && apps[provider.id]);
  if (!defaultApp) return list;
  return [...list.filter(provider => provider.id === defaultApp), ...list.filter(provider => provider.id !== defaultApp)];
}

/** Find filters: apps that are on, plus an app that is off but still has saved rows. */
export function filterApps(settings, items) {
  const launch = launchApps(settings);
  const seen = new Set(launch.map(provider => provider.id));
  const extra = providers.filter(provider => provider.kind === 'web' && !seen.has(provider.id) && items.some(item => item.provider === provider.id));
  return [...launch, ...extra];
}
