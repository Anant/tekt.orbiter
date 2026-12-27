// Writes this runner's updater fragment. The release job merges every platform into latest.json.
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fragmentFromSignatures } from './updater-manifest.mjs';

const tag = process.argv[2];
const out = process.argv[3] ?? 'updater-fragment.json';
// A dispatch republishes from the .sig files already on the release. Those names are the
// uploaded assets. A tag build walks the bundle output, whose Mac archive has no architecture.
const root = process.argv[4] ?? 'src-tauri/target';
if (tag !== 'dev-latest' && !tag?.startsWith('v')) {
  throw Error('Pass the release tag, for example v0.3.0-alpha.3 or dev-latest.');
}

function walk(dir, found = []) {
  let names;
  try {
    names = readdirSync(dir);
  } catch {
    return found;
  }
  for (const name of names) {
    const path = join(dir, name);
    const stat = statSync(path);
    if (stat.isDirectory()) walk(path, found);
    else if (name.endsWith('.sig')) found.push(path);
  }
  return found;
}

const version = JSON.parse(readFileSync('package.json', 'utf8')).version;
const files = walk(root).map(path => ({
  path,
  name: basename(path).slice(0, -'.sig'.length),
  bytes: readFileSync(path),
}));
if (!files.length) {
  throw Error(`No .sig files under ${root}. The updater bundle was not signed.`);
}
const fragment = fragmentFromSignatures({
  version,
  tag,
  repo: process.env.GITHUB_REPOSITORY || 'Anant/tekt.orbiter',
  files,
});
writeFileSync(out, `${JSON.stringify(fragment, null, 2)}\n`);
console.log(`Updater fragment ${out}: ${Object.keys(fragment.platforms).join(', ')}`);
