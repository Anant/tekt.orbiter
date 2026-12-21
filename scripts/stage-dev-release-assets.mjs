// Copies this run's installers onto names that cannot replace the live Dev feed.
// Mac updater archives leave the bundler as Orbiter.app.tar.gz; the rolling
// release stores Orbiter_<version>_<arch>.app.tar.gz so an in-flight update
// still downloads the archive its manifest signed.
import { copyFileSync, mkdirSync, readdirSync, statSync } from 'node:fs';
import { basename, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { releaseAssetName } from './updater-manifest.mjs';

function walk(dir, found = []) {
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return found;
  }
  for (const name of names) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path, found);
    else found.push(path);
  }
  return found;
}

export function stagedDevAssetName(filepath, version) {
  const name = basename(filepath);
  if (name.endsWith('.app.tar.gz') || name.endsWith('.app.tar.gz.sig')) {
    const sig = name.endsWith('.sig');
    const archive = sig ? name.slice(0, -'.sig'.length) : name;
    const versioned = releaseAssetName(filepath, archive, version);
    return sig ? `${versioned}.sig` : versioned;
  }
  return name;
}

export function stageDevReleaseAssets({ roots, version, outDir }) {
  if (!version) throw Error('Pass the dev version to stamp onto Mac updater archives.');
  mkdirSync(outDir, { recursive: true });
  const staged = [];
  for (const root of roots) {
    for (const path of walk(root)) {
      const name = stagedDevAssetName(path, version);
      const dest = join(outDir, name);
      copyFileSync(path, dest);
      staged.push(dest);
    }
  }
  if (!staged.length) throw Error(`No release assets under ${roots.join(', ')}.`);
  return staged;
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const version = process.argv[2];
  const outDir = process.argv[3] ?? 'dev-release-assets';
  const roots = process.argv.slice(4);
  if (!version || !roots.length) throw Error('Pass the version, the output directory, and the bundle roots.');
  const staged = stageDevReleaseAssets({ roots, version, outDir });
  console.log(`Staged ${staged.length} assets for ${version}.`);
}
