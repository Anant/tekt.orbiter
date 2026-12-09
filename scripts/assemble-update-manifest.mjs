// Merges the per-platform fragments into latest.json. Fails if any platform is missing,
// and if a Mac url is still the shared Orbiter.app.tar.gz instead of the per-arch upload.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { assembleManifest } from './updater-manifest.mjs';

const dir = process.argv[2];
const out = process.argv[3] ?? 'latest.json';
if (!dir) throw Error('Pass the directory that holds the updater fragments.');

function fragmentsIn(path, found = []) {
  for (const name of readdirSync(path)) {
    const child = join(path, name);
    if (statSync(child).isDirectory()) fragmentsIn(child, found);
    else if (name.endsWith('.json')) found.push(JSON.parse(readFileSync(child, 'utf8')));
  }
  return found;
}

const extensionVersion = JSON.parse(readFileSync('browser-extension/manifest.json', 'utf8')).version;
const manifest = assembleManifest(fragmentsIn(dir), {
  extensionVersion,
  pubDate: new Date().toISOString(),
});
writeFileSync(out, `${JSON.stringify(manifest, null, 2)}\n`);
console.log(`Wrote ${out} for ${manifest.version}, Orbiter Link ${manifest.extensionVersion}.`);
