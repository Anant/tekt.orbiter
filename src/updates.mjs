// How Orbiter notices a newer build, and a newer Orbiter Link, without installing either by itself.
//
// GitHub's /releases/latest skips prereleases, so a check there would never offer alpha.4 to
// someone on alpha.3. The endpoint is a release named `updater` whose latest.json is replaced
// on every release, including prereleases. The signature is checked by the updater plugin.

/** Stable address of the signed manifest. The versioned release carries the same file. */
export const UPDATE_ENDPOINT =
  'https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json';

/** Launch checks once. A running app checks again on this interval. */
export const UPDATE_INTERVAL_MS = 6 * 60 * 60 * 1000;

/** Orbiter Link version shipped beside this app. The manifest's extensionVersion is compared to it. */
export const BUNDLED_EXTENSION_VERSION = '0.3.4';

/** The version in package.json and tauri.conf.json. The installed app reports its own. */
export const APP_VERSION = '0.3.0-alpha.3';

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
  const numbers = core.split('.').map(part => {
    const value = Number(part);
    if (!Number.isInteger(value)) throw Error(`Not a version: ${version}`);
    return value;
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

/** The extension version to mention, or '' when this build is already that new. */
export function extensionOffer(manifest, bundled = BUNDLED_EXTENSION_VERSION) {
  const remote = manifest && typeof manifest.extensionVersion === 'string' ? manifest.extensionVersion.trim() : '';
  if (!remote || compareSemver(remote, bundled) <= 0) return '';
  return remote;
}

/**
 * A sentence to show, or '' when the failure is a missed network check.
 * A bad signature or a manifest that does not parse is shown. Silence there hides a broken update.
 */
export function updateFailure(error) {
  const message = error instanceof Error ? error.message : String(error ?? '');
  if (!message) return '';
  if (/sign|pubkey|minisign|base64|tampered|could not be decoded|serialization|invalid updater/i.test(message)) {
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
    timer = setTimeout(() => reject(Error('timed out')), ms);
  });
  return Promise.race([Promise.resolve().then(work), timeout]).finally(() => clearTimeout(timer));
}

/** What an explicit Check now says. A missed network check stays quiet on the timer, and is said here. */
export function explicitUpdateFailure(error) {
  const shown = updateFailure(error);
  if (shown) return shown;
  return 'Could not reach the update source.';
}
