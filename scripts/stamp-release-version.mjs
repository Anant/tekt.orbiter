// The tag is the app version, prerelease included. Stripping it makes 0.3.0-alpha.4 older than
// an installed 0.3.0, so the updater would never offer the next prerelease.
import { readFileSync, writeFileSync } from 'node:fs';
import { wixVersion } from './updater-manifest.mjs';

const tag = process.argv[2];
if (!tag?.startsWith('v')) throw Error('Pass the release tag, for example v0.3.0-alpha.3.');
const version = tag.slice(1);

const packageJson = JSON.parse(readFileSync('package.json', 'utf8'));
packageJson.version = version;
writeFileSync('package.json', `${JSON.stringify(packageJson, null, 2)}\n`);

const tauri = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'));
tauri.version = version;
tauri.bundle ??= {};
tauri.bundle.windows ??= {};
tauri.bundle.windows.wix ??= {};
tauri.bundle.windows.wix.version = wixVersion(version);
writeFileSync('src-tauri/tauri.conf.json', `${JSON.stringify(tauri, null, 2)}\n`);
console.log(`Stamped ${version}. MSI version ${wixVersion(version)}.`);
