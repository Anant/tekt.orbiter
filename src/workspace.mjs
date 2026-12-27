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

/** Both of Orbiter's tokens are 32 random bytes in hex. Anything else is not one. */
export function isToken(value) {
  return typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
}

/**
 * The pairing token someone gave the browser preview, as `#token=…`. A fragment is not sent to
 * the server that serves the page.
 * @param {string} hash
 * @returns {string | null}
 */
export function tokenInHash(hash) {
  const token = new URLSearchParams(hash.replace(/^#/, '')).get('token');
  return isToken(token) ? token : null;
}

const hex = bytes => [...bytes].map(byte => byte.toString(16).padStart(2, '0')).join('');

async function keyed(token, message) {
  const encoder = new TextEncoder();
  const key = await crypto.subtle.importKey('raw', encoder.encode(token), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  return hex(new Uint8Array(await crypto.subtle.sign('HMAC', key, encoder.encode(message))));
}

export const newNonce = () => hex(crypto.getRandomValues(new Uint8Array(32)));

/**
 * What to present to the program on `port` in place of the pairing token, or null when its answer
 * to `/proof` does not show it holds that token. The port is the one this page asked: a program on
 * another port can get an answer from Orbiter, and it names Orbiter's port. `Launch` in
 * `workspace_api.rs` makes the same two values.
 * @param {string} token
 * @param {number} port
 * @param {string} nonce
 * @param {any} answer
 * @returns {Promise<string | null>}
 */
export async function sessionKey(token, port, nonce, answer) {
  if (!isToken(answer?.launch) || !isToken(answer.proof)) return null;
  if (answer.proof !== await keyed(token, `orbiter-workspace-proof\n${port}\n${answer.launch}\n${nonce}`)) return null;
  return keyed(token, `orbiter-workspace-session\n${port}\n${answer.launch}`);
}

/**
 * The first choice sticks. A later probe must not move a save onto another store.
 * @param {{ kind: 'http', port: number, token: string } | { kind: 'ipc' } | { kind: 'browser' } | null} current
 * @param {{ port: number, token: string } | null} access
 * @param {boolean} tauri
 * @returns {{ kind: 'http', port: number, token: string } | { kind: 'ipc' } | { kind: 'browser' }}
 */
export function stickBackend(current, access, tauri) {
  if (current) return current;
  if (access) return { kind: 'http', port: access.port, token: access.token };
  return { kind: tauri ? 'ipc' : 'browser' };
}

/** `locked` is Orbiter answering, and this page having no token it accepts. */
export function sourceCaption(source, locked = false) {
  if (source === 'http') return 'Reading the workspace from Orbiter on this computer.';
  if (source === 'browser' && locked) return 'Orbiter is running but this page has no valid token, so it is using this browser only. Open it with #token= and the pairing token.';
  if (source === 'browser') return 'Orbiter is not running, so this preview is using this browser only.';
  return '';
}

const LAUNCH = ['claude', 'chatgpt', 'grok', 'gemini', 'copilot'];

function plainObject(value) {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}

/** The same repair `appSettings` applies: one app stays on, and the default has to be one that is on. */
function launcherChoice(settings) {
  const stored = settings?.apps;
  const hasStored = plainObject(stored);
  const apps = {};
  for (const id of LAUNCH) apps[id] = hasStored ? stored[id] !== false : true;
  if (LAUNCH.every(id => !apps[id])) apps.claude = true;
  const requested = typeof settings?.defaultApp === 'string' ? settings.defaultApp : '';
  const defaultApp = LAUNCH.includes(requested) && apps[requested] === true ? requested : '';
  return { apps, defaultApp, grok: apps.grok };
}

/**
 * What this window actually changed, laid over the workspace as it is now.
 * An untouched pin, note, folder, or launcher switch is left out, so a stale copy cannot put it back.
 * An entry that was already here and is gone now stays gone, even if this window opened it.
 * A new entry is still written.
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
      if (!base) items.push(item);
      continue;
    }
    if (base && canonical(base) === canonical(item)) continue;
    items.push(base ? overlay(base, item, server) : item);
  }
  return { items, settings: mergeSettings(baseline?.settings, local?.settings, fresh?.settings), removed: [...gone] };
}

function mergeSettings(baseSettings = {}, localSettings = {}, freshSettings = {}) {
  const settings = {};
  const launch = new Set(['apps', 'defaultApp', 'grok']);
  for (const key of Object.keys(localSettings)) {
    if (launch.has(key) || key === 'storage') continue;
    if (canonical(localSettings[key]) === canonical(baseSettings[key])) continue;
    if (plainObject(localSettings[key]) && plainObject(baseSettings[key])) {
      const merged = plainObject(freshSettings[key]) ? { ...freshSettings[key] } : {};
      let changed = false;
      for (const child of new Set([...Object.keys(localSettings[key]), ...Object.keys(baseSettings[key])])) {
        if (canonical(localSettings[key][child]) !== canonical(baseSettings[key][child])) {
          // A key this window dropped is a clear. Leaving it undefined would put the old value back
          // once the object is written, which is how a provider override would stick after “Same as the default”.
          if (localSettings[key][child] === undefined) delete merged[child];
          else merged[child] = localSettings[key][child];
          changed = true;
        }
      }
      if (changed) settings[key] = merged;
    } else {
      settings[key] = localSettings[key];
    }
  }
  const baseChoice = launcherChoice(baseSettings);
  const localChoice = launcherChoice(localSettings);
  const freshChoice = launcherChoice(freshSettings);
  const apps = { ...freshChoice.apps };
  let touched = false;
  for (const id of LAUNCH) {
    if (localChoice.apps[id] !== baseChoice.apps[id]) {
      apps[id] = localChoice.apps[id];
      touched = true;
    }
  }
  if (LAUNCH.every(id => !apps[id])) apps.claude = true;
  const picked = localChoice.defaultApp !== baseChoice.defaultApp ? localChoice.defaultApp : freshChoice.defaultApp;
  const defaultApp = apps[picked] === true ? picked : '';
  if (localChoice.defaultApp !== baseChoice.defaultApp) touched = true;
  const next = { apps, defaultApp, grok: apps.grok === true };
  if (touched && canonical(next) !== canonical(freshChoice)) {
    settings.apps = next.apps;
    settings.defaultApp = next.defaultApp;
    settings.grok = next.grok;
  }
  return settings;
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

export function previewCaption(source, current, locked = false) {
  if (current !== STOCK_CAPTION) return current;
  return sourceCaption(source, locked) || current;
}
