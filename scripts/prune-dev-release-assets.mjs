// Drops superseded rolling assets only after the new Dev feed is live.
// The current version and the one before it stay, so a client that already
// read the previous manifest can still download the archive it named.
import { execFileSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { compareSemver } from '../src/updates.mjs';

function versionFromAsset(name) {
  const match = String(name).match(/(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)-dev\.(0|[1-9]\d*)/);
  return match ? match[0] : '';
}

export function pruneDevAssetAction(name, { current, previous }) {
  const version = versionFromAsset(name);
  if (!version) {
    // Unversioned Mac updater archives belong to the feed that named them.
    // After the new feed is live they are no longer advertised.
    if (/_(?:aarch64|x64)\.app\.tar\.gz(?:\.sig)?$/.test(name)) return previous ? 'keep' : 'delete';
    return 'keep';
  }
  if (version === current || version === previous) return 'keep';
  if (compareSemver(version, current) > 0) return 'keep';
  return 'delete';
}

export function pruneDevReleaseAssets({ current, previous = '', assets, gh }) {
  const deleted = [];
  for (const name of assets) {
    if (pruneDevAssetAction(name, { current, previous }) !== 'delete') continue;
    gh(['release', 'delete-asset', 'dev-latest', name, '--yes']);
    deleted.push(name);
  }
  return deleted;
}

function ghCli(args) {
  execFileSync('gh', args, { stdio: 'inherit' });
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const current = process.argv[2];
  const previous = process.argv[3] ?? '';
  if (!current) throw Error('Pass the version that was just published.');
  const raw = execFileSync('gh', ['release', 'view', 'dev-latest', '--json', 'assets'], { encoding: 'utf8' });
  const assets = JSON.parse(raw).assets.map(asset => asset.name);
  const deleted = pruneDevReleaseAssets({ current, previous, assets, gh: ghCli });
  console.error(deleted.length ? `Removed ${deleted.join(', ')}.` : 'No superseded dev assets to remove.');
}
