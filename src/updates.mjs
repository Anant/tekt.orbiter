// How Orbiter notices a newer build, and a newer Orbiter Link, without installing either by itself.
//
// GitHub's /releases/latest skips prereleases, so a check there would never offer alpha.4 to
// someone on alpha.3. The endpoint is a release named `updater` whose latest.json is replaced
// on every release, including prereleases. The signature is checked by the updater plugin.

import packageJson from '../package.json' with { type: 'json' };

/** Stable address of the signed manifest. The versioned release carries the same file. */
export const UPDATE_ENDPOINT =
  'https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json';

/** Launch checks once. A running app checks again on this interval. */
export const UPDATE_INTERVAL_MS = 6 * 60 * 60 * 1000;

/** Orbiter Link version shipped beside this app. The manifest's extensionVersion is compared to it. */
export const BUNDLED_EXTENSION_VERSION = '0.3.5';

/**
 * The version in package.json and tauri.conf.json. The installed app reports its own.
 * Read from package.json, not written here: the release job stamps package.json from the tag
 * before the bundle is built, and a literal here shipped alpha.3 inside alpha.4 to alpha.6.
 */
export const APP_VERSION = packageJson.version;

/** A manifest that names a version, platform or signature the updater cannot use. */
export class UpdateManifestError extends Error {
  constructor(message) {
    super(message);
    this.name = 'UpdateManifestError';
  }
}

/** A check that did not settle in time. Quiet on the timer, said on Check now. */
export class UpdateTimeoutError extends Error {
  constructor(ms) {
    super(`The update check timed out after ${ms} ms.`);
    this.name = 'UpdateTimeoutError';
    this.ms = ms;
  }
}

const SEMVER = /^v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

/** major.minor.patch with an optional prerelease and build, as the updater's semver parser reads it. */
export function isVersion(value) {
  return typeof value === 'string' && SEMVER.test(value.trim());
}

/** The one updater feed. A prerelease version is that channel. There is no switch. */
export function updateChannel(version) {
  const body = String(version ?? '').trim().replace(/^v/, '').split('+')[0];
  const dash = body.indexOf('-');
  if (dash < 0) return 'release';
  const name = body.slice(dash + 1).split('.')[0];
  return name || 'prerelease';
}

export function channelLabel(channel) {
  if (!channel || channel === 'release') return 'Release';
  return channel.charAt(0).toUpperCase() + channel.slice(1);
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

/**
 * The extension version to mention, or '' when this build is already that new.
 * A manifest without the field offers nothing. One whose field is not a version throws, by name:
 * the plugin ignores extensionVersion, so nothing else would notice it moved.
 */
export function extensionOffer(manifest, bundled = BUNDLED_EXTENSION_VERSION) {
  const field = manifest && typeof manifest === 'object' ? manifest.extensionVersion : undefined;
  if (field === undefined || field === null || field === '') return '';
  if (!isVersion(field)) {
    throw new UpdateManifestError(`latest.json extensionVersion is not a version: ${JSON.stringify(field)}.`);
  }
  const remote = field.trim().replace(/^v/, '');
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
  if ('extensionVersion' in manifest) extensionOffer(manifest);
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
  if (error instanceof UpdateManifestError) return error.message;
  if (error instanceof UpdateTimeoutError) return '';
  const message = error instanceof Error ? error.message : String(error ?? '');
  if (!message) return '';
  // Checked before the network words: "the platform `x` was not found in the response" is a
  // manifest that left this machine out, not a missed check, and "not found" would hide it.
  if (/sign|pubkey|minisign|base64|tampered|could not be decoded|decoding|serialization|invalid updater|platform|at line \d+ column/i.test(message)) {
    return message;
  }
  if (/sending request|timed out|timeout|dns|connect|offline|network|release json from the remote|not found|refused|unreachable/i.test(message)) {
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

/** What an explicit Check now says. A missed network check stays quiet on the timer, and is said here. */
export function explicitUpdateFailure(error) {
  const shown = updateFailure(error);
  if (shown) return shown;
  if (error instanceof UpdateTimeoutError) return `The update source did not answer within ${Math.round(error.ms / 1000)} seconds.`;
  return 'Could not reach the update source.';
}
