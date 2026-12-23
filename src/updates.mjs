// How Orbiter notices a newer build, and a newer Orbiter Link, without installing either by itself.
//
// The app polls a standing release named `updater`, whose latest.json is replaced on every
// release. GitHub Latest is the download page, not this feed: a version tag is marked Latest,
// and the updater release is not. The signature is checked by the updater plugin.

import packageJson from '../package.json' with { type: 'json' };

/** Stable address of the signed manifest. The versioned release carries the same file. */
export const UPDATE_ENDPOINT =
  'https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json';

/** Rolling feed for `dev` merges. Never the Latest download, and never the stable updater release. */
export const DEV_UPDATE_ENDPOINT =
  'https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json';

/** Where a person downloads an installer. Version tags are published as this Latest release. */
export const LATEST_RELEASE_PAGE = 'https://github.com/Anant/tekt.orbiter/releases/latest';

/** Where a tester downloads the rolling `dev` prerelease. */
export const DEV_RELEASE_PAGE = 'https://github.com/Anant/tekt.orbiter/releases/tag/dev-latest';

/** Launch checks once. A running app checks again on this interval. */
export const UPDATE_INTERVAL_MS = 6 * 60 * 60 * 1000;

/** How long Check now waits on the plugin's release check. A hung feed must not stay on Checking. */
export const APP_CHECK_MS = 15000;

/** Orbiter Link version shipped beside this app. The manifest's extensionVersion is compared to it. */
export const BUNDLED_EXTENSION_VERSION = '0.3.5';

/**
 * The version in package.json and tauri.conf.json. The installed app reports its own.
 * Read from package.json, not written here: the release job stamps package.json from the tag
 * before the bundle is built, and a literal here shipped alpha.3 inside alpha.4 to alpha.6.
 * A dev checkout is `{latest tag}.dev`, so it is newer than that tag and older than the next one.
 */
export const APP_VERSION = packageJson.version;

/** A manifest that names a version, platform or signature the updater cannot use. */
export class UpdateManifestError extends Error {
  constructor(message) {
    super(message);
    this.name = 'UpdateManifestError';
  }
}

/** The feed answered, and the status was not 2xx. Shown, with the status and the URL. */
export class UpdateFeedError extends Error {
  constructor(status, url) {
    super(`The update feed returned HTTP ${status} from ${url}. Check now to try again.`);
    this.name = 'UpdateFeedError';
    this.status = status;
    this.url = url;
  }
}

/** Seconds, the feed address, and what to do next. A hung check has to say which feed stalled. */
export function timeoutMessage(ms, url = UPDATE_ENDPOINT) {
  const seconds = Math.max(1, Math.round(ms / 1000));
  const unit = seconds === 1 ? 'second' : 'seconds';
  return `The update check timed out. The update source did not answer within ${seconds} ${unit} (${url}). Check the network, then use Check now to try again.`;
}

/** A check that did not settle in time. */
export class UpdateTimeoutError extends Error {
  constructor(ms, url = UPDATE_ENDPOINT) {
    super(timeoutMessage(ms, url));
    this.name = 'UpdateTimeoutError';
    this.ms = ms;
    this.url = url;
  }
}

export function isUpdateTimeout(error) {
  if (error instanceof UpdateTimeoutError) return true;
  const name = error && typeof error === 'object' && 'name' in error ? String(error.name) : '';
  if (name === 'TimeoutError') return true;
  const message = error instanceof Error ? error.message : String(error ?? '');
  return /timed out|timeout/i.test(message);
}

const SEMVER = /^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

/** major.minor.patch with an optional prerelease and build, as the updater's semver parser reads it. */
export function isVersion(value) {
  return typeof value === 'string' && SEMVER.test(value.trim());
}

/** A published rolling build: `0.3.0-dev.12`. Distinct from a checkout that follows a tag. */
export function isPublishedDevVersion(version) {
  const body = String(version ?? '').trim().replace(/^v/, '').split('+')[0];
  const dash = body.indexOf('-');
  if (dash < 0) return false;
  return /^dev\.(0|[1-9]\d*)$/.test(body.slice(dash + 1));
}

/** A dev build follows a tag: `0.3.0-alpha.6.dev`, `0.3.0-dev` after a stable tag, or `0.3.0-dev.12`. */
export function isDevVersion(version) {
  const body = String(version ?? '').trim().replace(/^v/, '').split('+')[0];
  const dash = body.indexOf('-');
  if (dash < 0) return false;
  const pre = body.slice(dash + 1);
  return pre === 'dev' || pre.endsWith('.dev') || isPublishedDevVersion(body);
}

/**
 * The version a dev build stamps from the latest tag.
 * `v0.3.0-alpha.6` becomes `0.3.0-alpha.6.dev`: newer than that tag, older than alpha.7 and stable.
 * A dev checkout left on alpha.3 would be offered alpha.6, which is an older tree with a higher number.
 */
export function devVersionFollowing(tag) {
  const version = String(tag ?? '').trim().replace(/^v/, '').split('+')[0];
  if (!isVersion(version)) throw Error(`Not a version: ${tag}`);
  if (isDevVersion(version)) return version;
  return version.includes('-') ? `${version}.dev` : `${version}-dev`;
}

/** The one updater feed. A prerelease version is that channel. A `.dev` build is the dev channel. */
export function updateChannel(version) {
  const body = String(version ?? '').trim().replace(/^v/, '').split('+')[0];
  if (isDevVersion(body)) return 'dev';
  const dash = body.indexOf('-');
  if (dash < 0) return 'release';
  const name = body.slice(dash + 1).split('.')[0];
  return name || 'prerelease';
}

export function channelLabel(channel) {
  if (!channel || channel === 'release') return 'Release';
  return channel.charAt(0).toUpperCase() + channel.slice(1);
}

/** The feed a person picked, or '' when the version should decide. */
export function keptReleaseChannel(value) {
  return value === 'stable' || value === 'dev' ? value : '';
}

/**
 * Which feed this install polls. A stored Stable / Dev choice wins. A published
 * `0.3.0-dev.N` build defaults to Dev so the next merge is offered. Everything
 * else, including a checkout stamped `{tag}.dev`, stays on the stable feed.
 */
export function releaseChannel(stored, version = APP_VERSION) {
  const kept = keptReleaseChannel(stored);
  if (kept) return kept;
  return isPublishedDevVersion(version) ? 'dev' : 'stable';
}

export function updateEndpoint(channel) {
  return channel === 'dev' ? DEV_UPDATE_ENDPOINT : UPDATE_ENDPOINT;
}

export function releaseChannelLabel(channel) {
  return channel === 'dev' ? 'Dev' : 'Stable';
}

function parts(version) {
  const [core, pre = ''] = String(version).replace(/^v/, '').split('+')[0].split('-');
  // Number('') is 0, so an empty part has to be refused by shape, not by value.
  const numbers = core.split('.').map(part => {
    if (!/^\d+$/.test(part)) throw Error(`Not a version: ${version}`);
    return Number(part);
  });
  const identifiers = pre ? pre.split('.') : [];
  return { numbers, identifiers };
}

/** Positive when `left` is newer. A prerelease is older than the same numbers without one. */
export function compareSemver(left, right) {
  const a = parts(left);
  const b = parts(right);
  const length = Math.max(a.numbers.length, b.numbers.length);
  for (let i = 0; i < length; i += 1) {
    const diff = (a.numbers[i] ?? 0) - (b.numbers[i] ?? 0);
    if (diff) return diff;
  }
  if (!a.identifiers.length && !b.identifiers.length) return 0;
  if (!a.identifiers.length) return 1;
  if (!b.identifiers.length) return -1;
  const count = Math.max(a.identifiers.length, b.identifiers.length);
  for (let i = 0; i < count; i += 1) {
    const leftId = a.identifiers[i];
    const rightId = b.identifiers[i];
    if (leftId === undefined) return -1;
    if (rightId === undefined) return 1;
    const leftNumber = /^\d+$/.test(leftId) ? Number(leftId) : null;
    const rightNumber = /^\d+$/.test(rightId) ? Number(rightId) : null;
    if (leftNumber !== null && rightNumber !== null && leftNumber !== rightNumber) return leftNumber - rightNumber;
    if (leftNumber !== null && rightNumber === null) return -1;
    if (leftNumber === null && rightNumber !== null) return 1;
    if (leftId !== rightId) return leftId < rightId ? -1 : 1;
  }
  return 0;
}

/** What to show when the feed names an extensionVersion that is not a version. The raw value stays visible. */
export function invalidExtensionVersion(field) {
  const raw = typeof field === 'string' ? field : JSON.stringify(field);
  return `unknown/invalid (${raw})`;
}

/**
 * The extension version to mention, '' when this build is already that new, or
 * `unknown/invalid (raw)` when the field is present and is not a version.
 * A missing field offers nothing. Hiding a broken value makes the feed impossible to debug.
 * Publishing still rejects it: validateUpdateManifest throws, this display does not.
 */
export function extensionOffer(manifest, bundled = BUNDLED_EXTENSION_VERSION) {
  const field = manifest && typeof manifest === 'object' ? manifest.extensionVersion : undefined;
  if (field === undefined || field === null || field === '') return '';
  if (!isVersion(field)) return invalidExtensionVersion(field);
  const remote = String(field).trim().replace(/^v/, '');
  return compareSemver(remote, bundled) > 0 ? remote : '';
}

/**
 * The fields the updater plugin and Orbiter read from latest.json, checked before it is trusted.
 * Throws UpdateManifestError naming the first field that moved. Returns the manifest unchanged.
 */
export function validateUpdateManifest(manifest, { platforms: required = [] } = {}) {
  const fail = message => { throw new UpdateManifestError(`latest.json ${message}`); };
  if (!manifest || typeof manifest !== 'object' || Array.isArray(manifest)) fail('is not a JSON object.');
  if (!isVersion(manifest.version)) fail(`version is not a version: ${JSON.stringify(manifest.version)}.`);
  if ('extensionVersion' in manifest) {
    const field = manifest.extensionVersion;
    if (field !== undefined && field !== null && field !== '' && !isVersion(field)) {
      fail(`extensionVersion is not a version: ${JSON.stringify(field)}.`);
    }
  }
  const platforms = manifest.platforms;
  if (!platforms || typeof platforms !== 'object' || Array.isArray(platforms)) fail('has no platforms object.');
  const names = Object.keys(platforms);
  if (!names.length) fail('has no platforms.');
  for (const name of names) {
    const entry = platforms[name];
    if (!entry || typeof entry.signature !== 'string' || !entry.signature.trim()) fail(`${name} has no signature.`);
    if (typeof entry.url !== 'string' || !/^https:\/\//.test(entry.url)) fail(`${name} url is not https: ${JSON.stringify(entry?.url)}.`);
  }
  for (const name of required) if (!platforms[name]) fail(`is missing ${name}.`);
  return manifest;
}

/**
 * A sentence to show, or '' when the failure is a missed network check.
 * A bad signature or a manifest that does not parse is shown. Silence there hides a broken update.
 */
export function updateFailure(error) {
  if (error instanceof UpdateManifestError || error instanceof UpdateFeedError) return error.message;
  if (error instanceof UpdateTimeoutError) return '';
  const message = error instanceof Error ? error.message : String(error ?? '');
  if (!message) return '';
  // Checked before the network words: "the platform `x` was not found in the response" is a
  // manifest that left this machine out, not a missed check, and "not found" would hide it.
  if (/sign|pubkey|minisign|base64|tampered|could not be decoded|decoding|serialization|invalid updater|platform|at line \d+ column/i.test(message)) {
    return message;
  }
  // A non-2xx body is "Could not fetch a valid release JSON from the remote". That is the feed
  // answering, not a missed check, so it is shown. The HTTP status is on UpdateFeedError.
  if (/sending request|timed out|timeout|dns|connect|offline|network|not found|refused|unreachable|load failed|failed to fetch|^typeerror\b/i.test(message)) {
    return '';
  }
  return message;
}

/** How long Check now waits on the extension manifest, including reading its body. */
export const MANIFEST_CHECK_MS = 8000;

/** Rejects when `work` does not settle. A hung manifest must not leave Settings on Checking. */
export function withTimeout(work, ms) {
  let timer;
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new UpdateTimeoutError(ms)), ms);
  });
  return Promise.race([Promise.resolve().then(work), timeout]).finally(() => clearTimeout(timer));
}

/**
 * Reads latest.json. A non-2xx throws UpdateFeedError with the status and the URL.
 * A hang throws UpdateTimeoutError. The caller shows either one and offers another try.
 * @param {string} [url]
 * @param {{ fetchImpl?: typeof globalThis.fetch, invokeImpl?: (cmd: string, args?: Record<string, unknown>) => Promise<any>, timeoutMs?: number }} [options]
 */
export async function fetchUpdateManifest(url = UPDATE_ENDPOINT, { fetchImpl = globalThis.fetch, invokeImpl = undefined, timeoutMs = APP_CHECK_MS } = {}) {
  if (invokeImpl) {
    let reply;
    try {
      reply = await invokeImpl('fetch_update_manifest', { timeoutMs, url });
    } catch (error) {
      if (isUpdateTimeout(error)) throw new UpdateTimeoutError(timeoutMs, url);
      throw error;
    }
    const source = reply?.url || url;
    if (!reply || typeof reply.status !== 'number') {
      throw new UpdateManifestError(`latest.json from ${source} returned no response.`);
    }
    if (reply.status < 200 || reply.status >= 300) throw new UpdateFeedError(reply.status, source);
    try {
      return JSON.parse(reply.body);
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      throw new UpdateManifestError(`latest.json from ${source} is not JSON: ${detail}.`);
    }
  }
  let response;
  try {
    response = await fetchImpl(url, { cache: 'no-store', signal: AbortSignal.timeout(timeoutMs) });
  } catch (error) {
    if (isUpdateTimeout(error)) throw new UpdateTimeoutError(timeoutMs, url);
    throw error;
  }
  if (!response.ok) throw new UpdateFeedError(response.status, url);
  try {
    return await response.json();
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    throw new UpdateManifestError(`latest.json from ${url} is not JSON: ${detail}.`);
  }
}

/** Tauri's missing download target. On Dev this is an unpublished build for this machine. */
export function isMissingUpdaterPlatform(error) {
  const message = error instanceof Error ? error.message : String(error ?? '');
  return /platform `.+` was not found in the response `platforms` object/.test(message)
    || /None of the fallback platforms `.+` were found in the response `platforms` object/.test(message);
}

/** What an explicit Check now says. A missed network check stays quiet on the timer, and is said here. */
export function explicitUpdateFailure(error) {
  if (error instanceof UpdateTimeoutError || error instanceof UpdateFeedError || error instanceof UpdateManifestError) return error.message;
  if (isUpdateTimeout(error)) return timeoutMessage(APP_CHECK_MS);
  const shown = updateFailure(error);
  if (shown) return shown;
  return 'Could not reach the update source.';
}
