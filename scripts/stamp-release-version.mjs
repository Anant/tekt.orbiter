// The tag is the app version, prerelease included. Stripping it makes 0.3.0-alpha.4 older than
// an installed 0.3.0, so the updater would never offer the next prerelease.
// `--dev <tag>` stamps `{tag}.dev`, which is newer than that tag and older than the next one,
// so a dev build is offered an update every time a newer tag is published.
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { devVersionFollowing } from '../src/updates.mjs';
import { wixVersion } from './updater-manifest.mjs';

export function versionFromArgv(argv) {
  const dev = argv[0] === '--dev';
  const tag = dev ? argv[1] : argv[0];
  if (!tag?.startsWith('v')) throw Error('Pass the release tag, for example v0.3.0-alpha.6.');
  return dev ? devVersionFollowing(tag) : tag.slice(1);
}

export function stampTree(root, version) {
  const packagePath = join(root, 'package.json');
  const packageJson = JSON.parse(readFileSync(packagePath, 'utf8'));
  packageJson.version = version;
  writeFileSync(packagePath, `${JSON.stringify(packageJson, null, 2)}\n`);

  const tauriPath = join(root, 'src-tauri', 'tauri.conf.json');
  const tauri = JSON.parse(readFileSync(tauriPath, 'utf8'));
  tauri.version = version;
  tauri.bundle ??= {};
  tauri.bundle.windows ??= {};
  tauri.bundle.windows.wix ??= {};
  tauri.bundle.windows.wix.version = wixVersion(version);
  writeFileSync(tauriPath, `${JSON.stringify(tauri, null, 2)}\n`);

  const cargoPath = join(root, 'src-tauri', 'Cargo.toml');
  if (existsSync(cargoPath)) {
    const cargo = readFileSync(cargoPath, 'utf8');
    const next = cargo.replace(/^version = "[^"]*"/m, `version = "${version}"`);
    if (next === cargo) throw Error('src-tauri/Cargo.toml has no package version to stamp.');
    writeFileSync(cargoPath, next);
  }
  return { version, wix: wixVersion(version) };
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const stamped = stampTree(process.cwd(), versionFromArgv(process.argv.slice(2)));
  console.log(`Stamped ${stamped.version}. MSI version ${stamped.wix}.`);
}
