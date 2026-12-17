/** Which browser opens a web chat or a provider link.
 *
 *  The stored value is a browser name (`paired.kind`, or the name of an installed
 *  browser) or `''` for the system default. It is not a profile, and it is not the
 *  ` browser:` suffix two Chromium rows use to stay distinct. A coarse pairing label
 *  (`Chrome or Edge`, `A browser`) is not a browser Orbiter can launch.
 *
 *  A choice that is still installed is used even after Forget pairing: the choice
 *  names the browser, and the binary is still there. It falls back to the system
 *  default only when that browser can no longer be launched, and the status says why. */

import { connectedBrowserName } from './preference-groups.mjs';
import { providers } from './providers.mjs';

/** Select value for “follow the global choice”. It is not a browser name: `keptDefaultBrowser` refuses a `browser:` prefix. */
export const SAME_AS_DEFAULT = 'browser:default';

const LIMIT = 40;
const CONTROL = /\p{Cc}/u;
const REFUSED = /[/\\"';&$`|<>=]/u;
const COARSE = new Set(['chrome or edge', 'a browser']);
const KNOWN_ALIASES = new Map([
  ['safari', 'Safari'],
  ['chrome', 'Chrome'],
  ['google chrome', 'Chrome'],
  ['google-chrome', 'Chrome'],
  ['google-chrome-stable', 'Chrome'],
  ['firefox', 'Firefox'],
  ['mozilla firefox', 'Firefox'],
  ['firefox web browser', 'Firefox'],
  ['firefox-esr', 'Firefox'],
  ['edge', 'Edge'],
  ['microsoft edge', 'Edge'],
  ['msedge', 'Edge'],
  ['microsoft-edge', 'Edge'],
  ['brave', 'Brave'],
  ['brave browser', 'Brave'],
  ['brave-browser', 'Brave'],
  ['chromium', 'Chromium'],
  ['chromium-browser', 'Chromium'],
  ['opera', 'Opera'],
  ['opera browser', 'Opera'],
  ['vivaldi', 'Vivaldi'],
  ['vivaldi browser', 'Vivaldi'],
  ['arc', 'Arc'],
  ['arc browser', 'Arc'],
  ['librewolf', 'LibreWolf'],
  ['libre wolf', 'LibreWolf'],
  ['waterfox', 'Waterfox'],
]);

function canonicalBrowser(value) {
  const text = String(value ?? '').trim();
  if (!text) return '';
  return KNOWN_ALIASES.get(text.toLowerCase()) || text;
}

function same(left, right) {
  return canonicalBrowser(left).toLowerCase() === canonicalBrowser(right).toLowerCase();
}

/** `''` is the system default. Anything Orbiter would refuse to put on a command line is too. */
export function keptDefaultBrowser(value) {
  const text = String(value ?? '').trim();
  if (!text) return '';
  const lower = text.toLowerCase();
  if (lower === 'system' || lower === 'system default') return '';
  if (COARSE.has(lower)) return '';
  if (lower.startsWith('browser:') || text.includes(' browser:')) return '';
  if ([...text].length > LIMIT) return '';
  if (CONTROL.test(text) || REFUSED.test(text)) return '';
  return canonicalBrowser(text);
}

function launchableKind(value) {
  return keptDefaultBrowser(value);
}

function installedName(browser) {
  if (typeof browser === 'string') return launchableKind(browser);
  return launchableKind(browser?.name);
}

/**
 * System default, then each paired kind (with its rename), then installed browsers not already listed.
 * @param {{ paired?: { kind?: string, label?: string, origin?: string }[], installed?: ({ name?: string } | string)[], selected?: string }} [args]
 */
export function defaultBrowserOptions({ paired = [], installed = [], selected = '' } = {}) {
  const options = [{ id: '', label: 'System default' }];
  const seen = new Set();
  const add = (id, label) => {
    const key = id.toLowerCase();
    if (seen.has(key)) return false;
    seen.add(key);
    options.push({ id, label });
    return true;
  };
  const renamed = new Map();
  for (const client of paired || []) {
    const kind = launchableKind(client?.kind);
    if (!kind) continue;
    const label = connectedBrowserName({ ...client, kind }) || kind;
    const key = kind.toLowerCase();
    const better = label !== kind && !renamed.get(key);
    if (seen.has(key) && !better) continue;
    if (seen.has(key)) {
      const row = options.find(option => option.id.toLowerCase() === key);
      if (row) row.label = label;
      renamed.set(key, true);
      continue;
    }
    add(kind, label);
    if (label !== kind) renamed.set(key, true);
  }
  for (const browser of installed || []) {
    const name = installedName(browser);
    if (!name) continue;
    add(name, name);
  }
  const chosen = launchableKind(selected);
  if (chosen && !seen.has(chosen.toLowerCase())) {
    options.push({ id: chosen, label: chosen, unavailable: true });
  }
  return options;
}

/** The option id the select should show. Comparison ignores case; the id keeps the list's spelling. */
export function selectedDefaultBrowser(choice, options) {
  const name = keptDefaultBrowser(choice);
  if (!name) return '';
  const hit = (options || []).find(option => option.id && same(option.id, name));
  return hit ? hit.id : '';
}

/**
 * @param {string} choice
 * @param {{ paired?: { kind?: string, label?: string }[], installed?: ({ name?: string } | string)[], installedKnown?: boolean }} [state]
 * @returns {{ browser: string, status: string, reason: '' | 'unpaired' | 'forgotten' | 'missing' }}
 * `browser` empty means the system opener. `installedKnown` false means the desktop has not
 * answered yet, so a named choice is still tried rather than declared missing.
 */
export function resolveDefaultBrowser(choice, { paired = [], installed = [], installedKnown = true } = {}) {
  const name = keptDefaultBrowser(choice);
  if (!name) return { browser: '', status: '', reason: '' };

  const installedHit = (installed || []).find(browser => same(installedName(browser), name));
  if (installedHit) {
    return { browser: installedName(installedHit), status: '', reason: '' };
  }
  const pairedHit = (paired || []).map(client => launchableKind(client?.kind)).find(kind => same(kind, name));
  if (!installedKnown) {
    return { browser: pairedHit || name, status: '', reason: '' };
  }
  if (pairedHit) {
    return {
      browser: '',
      reason: 'missing',
      status: `${pairedHit} is not installed, so this opens in the system default browser.`,
    };
  }
  const anyPaired = (paired || []).some(client => connectedBrowserName(client));
  if (!anyPaired) {
    return {
      browser: '',
      reason: 'forgotten',
      status: `The paired browsers were forgotten, so ${name} opens in the system default browser.`,
    };
  }
  return {
    browser: '',
    reason: 'unpaired',
    status: `${name} is no longer paired, so this opens in the system default browser.`,
  };
}

/**
 * After a real launch. The installed list can be older than the machine, so a
 * named choice is always handed to the launcher. Its fallback is what says the
 * browser is missing; pairing then picks the sentence.
 * @param {string} choice
 * @param {{ kind?: string, label?: string }[]} [paired]
 * @param {{ fallback?: string | null, warning?: string | null }} [opened]
 */
export function launchStatus(choice, paired = [], opened = {}) {
  const name = keptDefaultBrowser(choice);
  const fallback = typeof opened?.fallback === 'string' ? opened.fallback.trim() : '';
  if (!name || !fallback) return openingStatus({ status: '' }, opened);
  const pairedHit = (paired || []).map(client => keptDefaultBrowser(client?.kind)).find(kind => same(kind, name));
  if (pairedHit) return `${pairedHit} is not installed, so this opens in the system default browser.`;
  const anyPaired = (paired || []).some(client => connectedBrowserName(client));
  if (!anyPaired) return `The paired browsers were forgotten, so ${name} opens in the system default browser.`;
  return `${name} is no longer paired, so this opens in the system default browser.`;
}

/** The sentence to show after an open. The resolver's reason wins; the launcher's fallback is the rest. */
export function openingStatus(resolved, opened) {
  if (resolved?.status) return resolved.status;
  const fallback = opened?.fallback;
  if (typeof fallback === 'string' && fallback.trim()) return fallback;
  const warning = opened?.warning;
  if (typeof warning === 'string' && warning.trim()) return warning;
  return '';
}

/** Provider ids already in the launcher list. This does not add or rename one. */
export function providerIds() {
  return (providers || []).map(provider => provider?.id).filter(id => typeof id === 'string' && id);
}

/**
 * Overrides only. A missing key inherits the global choice. `''` is the system
 * default for that provider. A name Orbiter would not launch is left out, so it
 * inherits rather than becoming a silent system default.
 * @param {unknown} value
 * @param {string[]} [ids]
 * @returns {Record<string, string>}
 */
export function keptProviderBrowsers(value, ids = providerIds()) {
  const allowed = new Set(ids);
  /** @type {Record<string, string>} */
  const kept = {};
  if (!value || typeof value !== 'object' || Array.isArray(value)) return kept;
  for (const id of allowed) {
    if (!Object.prototype.hasOwnProperty.call(value, id)) continue;
    const raw = value[id];
    if (raw === '' || raw === null) {
      kept[id] = '';
      continue;
    }
    const name = keptDefaultBrowser(raw);
    if (name) kept[id] = name;
  }
  return kept;
}

/** Per-provider, then the global choice, then the system default (`''`). */
export function openingBrowser(settings, provider) {
  const map = keptProviderBrowsers(settings?.providerBrowsers);
  if (provider && Object.prototype.hasOwnProperty.call(map, provider)) return map[provider];
  return keptDefaultBrowser(settings?.defaultBrowser);
}

/** Same list as the global setting, with “Same as the default” first. */
export function providerBrowserOptions(args = {}) {
  return [{ id: SAME_AS_DEFAULT, label: 'Same as the default' }, ...defaultBrowserOptions(args)];
}

/** `undefined` means the provider has no override. `''` is its system default. */
export function selectedProviderBrowser(stored, options) {
  if (stored === undefined) return SAME_AS_DEFAULT;
  if (!stored) return '';
  const hit = (options || []).find(option => option.id && option.id !== SAME_AS_DEFAULT && same(option.id, stored));
  return hit ? hit.id : SAME_AS_DEFAULT;
}

/**
 * The map to store after one provider changes.
 * `browser:default` drops that provider. `''` keeps an explicit system default.
 * @param {unknown} current
 * @param {string} provider
 * @param {string} value
 * @returns {Record<string, string>}
 */
export function withProviderBrowser(current, provider, value) {
  const next = keptProviderBrowsers(current);
  if (!providerIds().includes(provider)) return next;
  if (value === SAME_AS_DEFAULT) {
    delete next[provider];
    return next;
  }
  const name = keptDefaultBrowser(value);
  if (value !== '' && !name) {
    delete next[provider];
    return next;
  }
  next[provider] = name;
  return next;
}

/** Tauri rejects a `Result<(), String>` as the string itself. */
export function openFailure(error) {
  if (typeof error === 'string' && error.trim()) return error;
  if (error instanceof Error && error.message.trim()) return error.message;
  return 'Could not open the link. Check your default browser.';
}
