import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { EXTENSION_INSTALL_HINT, RELEASES_PAGE, fallbackDownloads, pickExtensionDownloads, releaseApiUrl, resolveExtensionDownloads } from '../src/extension-downloads.mjs';
import { groups } from '../src/preference-groups.mjs';

const dl = name => `https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/${name}`;
const devLatest = {
  tag_name: 'dev-latest',
  assets: ['Orbiter-Link-0.3.5.xpi', 'Orbiter-Link-0.3.5.zip', 'orbiter-link-chrome-v0.3.5.zip', 'orbiter-link-edge-v0.3.5.zip', 'Orbiter_0.3.5_x64.dmg']
    .map(name => ({ name, browser_download_url: dl(name) })),
};
const reply = (status, body) => ({ ok: status >= 200 && status < 300, status, json: async () => body });

test('Setup headers name what each section connects', () => {
  assert.equal(groups.find(group => group.id === 'pairing').title, 'Connect / Pair Browser');
  assert.equal(groups.find(group => group.id === 'connection').title, 'Connect with Agent / MCP');
});

test('the channel picks the release: dev-latest for dev, Latest for stable', () => {
  assert.equal(releaseApiUrl('dev'), 'https://api.github.com/repos/Anant/tekt.orbiter/releases/tags/dev-latest');
  assert.equal(releaseApiUrl('stable'), 'https://api.github.com/repos/Anant/tekt.orbiter/releases/latest');
  assert.equal(releaseApiUrl(undefined), 'https://api.github.com/repos/Anant/tekt.orbiter/releases/latest');
});

test('dev-latest assets resolve to the Chrome store zip and the Firefox xpi', () => {
  const picked = pickExtensionDownloads(devLatest, 'dev');
  assert.equal(picked.resolved, true);
  assert.equal(picked.reason, '');
  assert.deepEqual(picked.chrome, { name: 'orbiter-link-chrome-v0.3.5.zip', url: dl('orbiter-link-chrome-v0.3.5.zip') });
  assert.deepEqual(picked.firefox, { name: 'Orbiter-Link-0.3.5.xpi', url: dl('Orbiter-Link-0.3.5.xpi') });
});

test('without the store zip or xpi, Orbiter-Link-*.zip serves both browsers', () => {
  const assets = devLatest.assets.filter(asset => asset.name === 'Orbiter-Link-0.3.5.zip');
  const picked = pickExtensionDownloads({ tag_name: 'v0.4.0', assets }, 'stable');
  assert.equal(picked.resolved, true);
  assert.equal(picked.chrome.name, 'Orbiter-Link-0.3.5.zip');
  assert.equal(picked.firefox.name, 'Orbiter-Link-0.3.5.zip');
});

test('a release without a package keeps the releases page and says which one moved', () => {
  const picked = pickExtensionDownloads({ tag_name: 'v0.4.0', assets: [{ name: 'Orbiter_0.4.0_x64.dmg', browser_download_url: dl('x.dmg') }] }, 'stable');
  assert.equal(picked.resolved, false);
  assert.equal(picked.chrome.url, RELEASES_PAGE);
  assert.equal(picked.firefox.url, RELEASES_PAGE);
  assert.match(picked.reason, /v0\.4\.0/);
  assert.match(picked.reason, /Chrome or Firefox/);
});

test('an asset that does not download from github.com is not linked', () => {
  const assets = [{ name: 'orbiter-link-chrome-v0.3.5.zip', browser_download_url: 'https://example.com/x.zip' }];
  assert.equal(pickExtensionDownloads({ assets }, 'dev').chrome.url, RELEASES_PAGE);
});

test('resolve asks the channel release and returns its packages', async () => {
  const asked = [];
  const result = await resolveExtensionDownloads('dev', { fetchImpl: async url => { asked.push(url); return reply(200, devLatest); } });
  assert.deepEqual(asked, [releaseApiUrl('dev')]);
  assert.equal(result.firefox.name, 'Orbiter-Link-0.3.5.xpi');
});

test('offline, rate-limited, or broken lookups fall back to the releases page', async () => {
  const offline = await resolveExtensionDownloads('dev', { fetchImpl: async () => { throw new TypeError('Failed to fetch'); } });
  assert.deepEqual([offline.chrome.url, offline.firefox.url, offline.resolved], [RELEASES_PAGE, RELEASES_PAGE, false]);
  assert.match(offline.reason, /could not be reached/);
  const limited = await resolveExtensionDownloads('stable', { fetchImpl: async () => reply(403, { message: 'API rate limit exceeded' }) });
  assert.equal(limited.chrome.url, RELEASES_PAGE);
  assert.match(limited.reason, /rate-limiting/);
  const missing = await resolveExtensionDownloads('stable', { fetchImpl: async () => reply(404, {}) });
  assert.match(missing.reason, /HTTP 404/);
  const garbled = await resolveExtensionDownloads('dev', { fetchImpl: async () => ({ ok: true, status: 200, json: async () => { throw SyntaxError('bad'); } }) });
  assert.match(garbled.reason, /did not return JSON/);
  assert.equal(garbled.firefox.url, RELEASES_PAGE);
});

test('before a lookup answers, both links already open the releases page', () => {
  const initial = fallbackDownloads('dev');
  assert.deepEqual([initial.chrome.url, initial.firefox.url, initial.reason], [RELEASES_PAGE, RELEASES_PAGE, '']);
});

test('the pairing section shows both downloads and the install hint', () => {
  const source = readFileSync(new URL('../src/Preferences.tsx', import.meta.url), 'utf8');
  assert.match(source, /resolveExtensionDownloads\(channel\)/);
  assert.match(source, /Chrome \/ Edge \(\.zip\)/);
  assert.match(source, /onOpen\(downloads\.firefox\.url\)/);
  assert.match(source, /EXTENSION_INSTALL_HINT/);
  assert.match(EXTENSION_INSTALL_HINT, /Load unpacked/);
  assert.match(EXTENSION_INSTALL_HINT, /Load Temporary Add-on/);
});

test('the webview may read the GitHub releases API', () => {
  const conf = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
  assert.match(conf.app.security.csp, /connect-src[^;]*https:\/\/api\.github\.com/);
});
