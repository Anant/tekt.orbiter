// Copies the built Link extension into a companion whose only extra is the new-tab override.
// The main manifest stays without chrome_url_overrides so store review of Orbiter Link does not
// ask to replace the new tab.
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const built = join(root, 'build-extension');
const out = join(root, 'build-extension-newtab');
const manifestPath = join(root, 'browser-extension/newtab/manifest.json');

if (!existsSync(join(built, 'search.html'))) {
  throw Error('build-extension/search.html is missing. Run pnpm build:extension first.');
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
cpSync(built, out, { recursive: true });
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const version = JSON.parse(readFileSync(join(built, 'manifest.json'), 'utf8')).version;
manifest.version = version;
writeFileSync(join(out, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
