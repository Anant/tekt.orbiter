// Turns the per-platform `.sig` files into the one latest.json the updater reads.
//
// The signature field is the base64 of the whole `.sig` file. The updater decodes that before
// minisign. A raw copy of the file is not a signature it will accept.

import { Buffer } from 'node:buffer';

export const UPDATE_PLATFORMS = ['linux-x86_64', 'windows-x86_64', 'darwin-aarch64', 'darwin-x86_64'];

/** MSI wants major.minor.patch.build. `0.3.0-alpha.3` becomes `0.3.0.3`. The app version stays semver. */
export function wixVersion(version) {
  const [core, pre] = String(version).split('+')[0].split('-');
  if (!/^\d+\.\d+\.\d+$/.test(core)) throw Error(`Not a major.minor.patch version: ${version}`);
  if (!pre) return `${core}.0`;
  const match = /^(?:alpha|beta|rc)\.(\d+)$/.exec(pre);
  if (!match) throw Error(`No MSI build number for ${version}. Use a numeric prerelease such as alpha.3.`);
  return `${core}.${match[1]}`;
}

/** Which updater platform a signature path belongs to. MSI, dmg and deb signatures are not update payloads. */
export function platformOf(filePath) {
  const path = `/${String(filePath).replaceAll('\\', '/')}`;
  if (!path.endsWith('.sig')) return '';
  if (path.includes('/bundle/appimage/') && path.endsWith('.AppImage.sig')) return 'linux-x86_64';
  if (path.includes('/bundle/nsis/') && path.endsWith('.exe.sig')) return 'windows-x86_64';
  if (path.includes('/bundle/macos/') && path.endsWith('.app.tar.gz.sig')) {
    if (path.includes('aarch64')) return 'darwin-aarch64';
    if (path.includes('x86_64') || path.includes('x64')) return 'darwin-x86_64';
  }
  return '';
}

/** The updater decodes this once. A `.sig` file is sometimes already that base64 line. */
export function signatureField(bytes) {
  const text = Buffer.from(bytes).toString('utf8').trim();
  if (text.startsWith('untrusted comment:')) return Buffer.from(`${text}\n`).toString('base64');
  const decoded = Buffer.from(text, 'base64').toString('utf8');
  if (!decoded.startsWith('untrusted comment:')) {
    throw Error('Updater signature is neither minisign text nor its base64.');
  }
  return text;
}

export function releaseAssetUrl(repo, tag, filename) {
  return `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(filename)}`;
}

/**
 * One job's fragment. `files` are `{ path, name, bytes }` for `.sig` files found on that runner.
 * `name` is the bundle's file name, without `.sig`.
 */
export function fragmentFromSignatures({ version, tag, repo, files }) {
  const platforms = {};
  for (const file of files) {
    const platform = platformOf(file.path);
    if (!platform) continue;
    if (platforms[platform]) throw Error(`Two updater signatures for ${platform}.`);
    if (!file.bytes?.length) throw Error(`${platform} signature is empty.`);
    platforms[platform] = {
      signature: signatureField(file.bytes),
      url: releaseAssetUrl(repo, tag, file.name),
    };
  }
  if (!Object.keys(platforms).length) throw Error('This build produced no updater signature.');
  return { version, platforms };
}

/** Every platform, one version, and the Orbiter Link version a person still has to load by hand. */
export function assembleManifest(fragments, { extensionVersion, pubDate, notes }) {
  const platforms = {};
  let version = '';
  for (const fragment of fragments) {
    if (!fragment?.version) throw Error('An updater fragment has no version.');
    if (version && version !== fragment.version) throw Error(`Updater versions disagree: ${version} and ${fragment.version}.`);
    version = fragment.version;
    for (const [platform, entry] of Object.entries(fragment.platforms ?? {})) {
      if (platforms[platform]) throw Error(`Two updater signatures for ${platform}.`);
      if (!entry?.signature || !entry?.url) throw Error(`${platform} is missing a signature or a url.`);
      platforms[platform] = { signature: entry.signature, url: entry.url };
    }
  }
  for (const platform of UPDATE_PLATFORMS) {
    if (!platforms[platform]) throw Error(`The update manifest is missing ${platform}.`);
  }
  if (!extensionVersion) throw Error('The update manifest has no Orbiter Link version.');
  return {
    version,
    notes: notes ?? `Orbiter ${version}. Orbiter Link ${extensionVersion}.`,
    pub_date: pubDate,
    extensionVersion,
    platforms,
  };
}
