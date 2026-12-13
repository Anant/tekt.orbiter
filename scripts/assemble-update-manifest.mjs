// Merges the per-platform fragments into latest.json. Fails if any platform is missing,
// and if a Mac url is still the shared Orbiter.app.tar.gz instead of the per-arch upload.
// A fragment that does not parse is named by path, and the result is checked with the same
// rules the app's manifest reader uses before anything is written.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { UpdateManifestError, validateUpdateManifest } from '../src/updates.mjs';
import { UPDATE_PLATFORMS, assembleManifest } from './updater-manifest.mjs';

export function readFragments(path, found = []) {
  for (const name of readdirSync(path).sort()) {
    const child = join(path, name);
    if (statSync(child).isDirectory()) readFragments(child, found);
    else if (name.endsWith('.json')) {
      try {
        found.push(JSON.parse(readFileSync(child, 'utf8')));
      } catch (error) {
        throw new UpdateManifestError(`Updater fragment ${child} is not JSON: ${error.message}`);
      }
    }
  }
  return found;
}

export function assembleFromDirectory(dir, { extensionVersion, pubDate = new Date().toISOString() }) {
  const fragments = readFragments(dir);
  if (!fragments.length) throw new UpdateManifestError(`No updater fragments under ${dir}.`);
  return validateUpdateManifest(assembleManifest(fragments, { extensionVersion, pubDate }), { platforms: UPDATE_PLATFORMS });
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const dir = process.argv[2];
  const out = process.argv[3] ?? 'latest.json';
  if (!dir) throw Error('Pass the directory that holds the updater fragments.');
  const extensionVersion = JSON.parse(readFileSync('browser-extension/manifest.json', 'utf8')).version;
  const manifest = assembleFromDirectory(dir, { extensionVersion });
  writeFileSync(out, `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`Wrote ${out} for ${manifest.version}, Orbiter Link ${manifest.extensionVersion}.`);
}
