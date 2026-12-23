// Turns the per-platform `.sig` files into the one latest.json the updater reads.
//
// The signature field is the base64 of the whole `.sig` file. The updater decodes that before
// minisign. A raw copy of the file is not a signature it will accept.

import { Buffer } from 'node:buffer';

export const UPDATE_PLATFORMS = ['linux-x86_64', 'windows-x86_64', 'darwin-aarch64', 'darwin-x86_64'];

/** Dev prereleases skip the Intel Mac build. Tagged releases still require darwin-x86_64. */
export const DEV_UPDATE_PLATFORMS = UPDATE_PLATFORMS.filter(platform => platform !== 'darwin-x86_64');

/**
 * Linux and Windows. A Dev stamp still publishes these when the Apple Silicon runner
 * is cancelled or never starts. darwin-aarch64 is included when its fragment exists.
 */
export const DEV_CORE_UPDATE_PLATFORMS = ['linux-x86_64', 'windows-x86_64'];

/** MSI wants major.minor.patch.build. `0.3.0-alpha.3` becomes `0.3.0.3`. A `.dev` follow uses the tag's build. */
export function wixVersion(version) {
  const bare = String(version).split('+')[0].replace(/\.dev$/, '').replace(/-dev$/, '');
  const [core, pre] = bare.split('-');
  if (!/^\d+\.\d+\.\d+$/.test(core)) throw Error(`Not a major.minor.patch version: ${version}`);
  if (!pre) return `${core}.0`;
  const match = /^(?:alpha|beta|rc|dev)\.(\d+)$/.exec(pre);
  if (!match) throw Error(`No MSI build number for ${version}. Use a numeric prerelease such as alpha.3.`);
  return `${core}.${match[1]}`;
}

/** tauri-action@v0 names a Mac updater upload `x64`, while the updater key stays `darwin-x86_64`. */
const MACOS_UPLOAD_ARCH = {
  'darwin-aarch64': 'aarch64',
  'darwin-x86_64': 'x64',
};

function macosUpdaterArch(path) {
  if (path.includes('aarch64') || path.includes('arm64')) return 'darwin-aarch64';
  if (path.includes('x86_64') || path.includes('x64')) return 'darwin-x86_64';
  return '';
}

/**
 * Which updater platform a signature path belongs to. MSI, dmg and deb signatures are not update payloads.
 * A build path is classified by its bundle directory. A signature downloaded back off the release
 * has already been renamed, so the file name is enough.
 */
export function platformOf(filePath) {
  const path = `/${String(filePath).replaceAll('\\', '/')}`;
  if (!path.endsWith('.sig')) return '';
  if (path.includes('/bundle/')) {
    if (path.includes('/bundle/appimage/') && path.endsWith('.AppImage.sig')) return 'linux-x86_64';
    if (path.includes('/bundle/nsis/') && path.endsWith('.exe.sig')) return 'windows-x86_64';
    if (path.includes('/bundle/macos/') && path.endsWith('.app.tar.gz.sig')) return macosUpdaterArch(path);
    return '';
  }
  const name = path.slice(path.lastIndexOf('/') + 1);
  if (name.endsWith('.app.tar.gz.sig')) return macosUpdaterArch(name);
  if (name.endsWith('.AppImage.sig')) return 'linux-x86_64';
  if (name.endsWith('-setup.exe.sig')) return 'windows-x86_64';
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
 * The name tauri-action@v0 actually uploads.
 * Tauri signs `Orbiter.app.tar.gz` on both Macs. The action inserts `_aarch64` or `_x64`
 * so the two archives do not share one release asset. Linux and Windows already carry
 * the architecture in the name Tauri wrote, and a file downloaded from the release is
 * already the upload name.
 */
export function releaseAssetName(filePath, filename, version = '') {
  const name = String(filename).endsWith('.sig') ? String(filename).slice(0, -'.sig'.length) : String(filename);
  if (!name.endsWith('.app.tar.gz')) return name;
  if (/_\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?_(?:aarch64|x64)\.app\.tar\.gz$/.test(name)) return name;
  if (/_(?:aarch64|x64)\.app\.tar\.gz$/.test(name) && !version) return name;
  const platform = platformOf(String(filePath).endsWith('.sig') ? filePath : `${filePath}.sig`);
  const arch = MACOS_UPLOAD_ARCH[platform];
  if (!arch) throw Error(`${name} has no Mac architecture in its path, so its release asset name is unknown.`);
  const stem = name.replace(/_(?:aarch64|x64)\.app\.tar\.gz$/, '').replace(/\.app\.tar\.gz$/, '');
  return version ? `${stem}_${version}_${arch}.app.tar.gz` : `${stem}_${arch}.app.tar.gz`;
}

/** Dev-channel Mac updater archives carry the version so a new upload cannot replace the live one. */
export function versionedMacUpdaterName(filename, version) {
  return releaseAssetName(filename, filename, version);
}

function releaseAssetFilename(url) {
  let filename;
  try {
    filename = decodeURIComponent(new URL(url).pathname.split('/').pop() ?? '');
  } catch {
    throw Error(`Updater url is not a release asset: ${url}`);
  }
  if (!filename) throw Error(`Updater url has no file name: ${url}`);
  return filename;
}

/**
 * One job's fragment. `files` are `{ path, name, bytes }` for `.sig` files found on that runner.
 * `name` is the bundle's file name, without `.sig`.
 */
export function fragmentFromSignatures({ version, tag, repo, files }) {
  const platforms = {};
  const assetVersion = tag === 'dev-latest' ? version : '';
  for (const file of files) {
    const platform = platformOf(file.path);
    if (!platform) continue;
    if (platforms[platform]) throw Error(`Two updater signatures for ${platform}.`);
    if (!file.bytes?.length) throw Error(`${platform} signature is empty.`);
    platforms[platform] = {
      signature: signatureField(file.bytes),
      url: releaseAssetUrl(repo, tag, releaseAssetName(file.path, file.name, assetVersion)),
    };
  }
  if (!Object.keys(platforms).length) throw Error('This build produced no updater signature.');
  return { version, platforms };
}

/** Every required platform, one version, and the Orbiter Link version a person still has to load by hand. */
export function assembleManifest(fragments, { extensionVersion, pubDate, notes, platforms: required = UPDATE_PLATFORMS }) {
  const platforms = {};
  let version = '';
  for (const fragment of fragments) {
    if (!fragment?.version) throw Error('An updater fragment has no version.');
    if (version && version !== fragment.version) throw Error(`Updater versions disagree: ${version} and ${fragment.version}.`);
    version = fragment.version;
    for (const [platform, entry] of Object.entries(fragment.platforms ?? {})) {
      if (platforms[platform]) throw Error(`Two updater signatures for ${platform}.`);
      if (!entry?.signature || !entry?.url) throw Error(`${platform} is missing a signature or a url.`);
      const arch = MACOS_UPLOAD_ARCH[platform];
      if (arch) {
        const filename = releaseAssetFilename(entry.url);
        const expected = `_${arch}.app.tar.gz`;
        if (!filename.endsWith(expected)) {
          throw Error(`${platform} names ${filename}. The release asset for that Mac ends with ${expected}.`);
        }
        if (entry.url.includes('/download/dev-latest/') && !filename.includes(`_${version}_`)) {
          throw Error(`${platform} names ${filename}. A dev-latest Mac updater archive must carry ${version} so a later upload cannot replace it.`);
        }
      }
      platforms[platform] = { signature: entry.signature, url: entry.url };
    }
  }
  for (const platform of required) {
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
