import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  BUNDLED_EXTENSION_VERSION,
  UPDATE_ENDPOINT,
  UPDATE_INTERVAL_MS,
  compareSemver,
  extensionOffer,
  updateFailure,
} from '../src/updates.mjs';
import {
  UPDATE_PLATFORMS,
  assembleManifest,
  fragmentFromSignatures,
  platformOf,
  signatureField,
  wixVersion,
} from '../scripts/updater-manifest.mjs';

const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
const extension = JSON.parse(readFileSync(new URL('../browser-extension/manifest.json', import.meta.url), 'utf8'));

test('a prerelease is older than the next prerelease, and older than the release', () => {
  assert.ok(compareSemver('0.3.0-alpha.3', '0.3.0-alpha.2') > 0);
  assert.ok(compareSemver('0.3.0-alpha.10', '0.3.0-alpha.3') > 0);
  assert.ok(compareSemver('0.3.0', '0.3.0-alpha.10') > 0);
  assert.equal(compareSemver('0.3.0-alpha.3', '0.3.0-alpha.3'), 0);
  assert.ok(compareSemver('0.3.0-alpha.3+3', '0.3.0-alpha.4+4') < 0);
});

test('the extension notice is only for a newer zip', () => {
  assert.equal(extensionOffer({ extensionVersion: '0.3.2' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.1' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.3' }), '0.3.3');
  assert.equal(extensionOffer({}), '');
  assert.equal(BUNDLED_EXTENSION_VERSION, extension.version);
});

test('a missed network check stays quiet and a bad signature does not', () => {
  assert.equal(updateFailure(Error('error sending request for url (https://github.com)')), '');
  assert.equal(updateFailure(Error('Could not fetch a valid release JSON from the remote')), '');
  assert.match(updateFailure(Error('The signature abc could not be decoded')), /signature/);
  assert.match(updateFailure(Error('The update was signed for version 0.3.0 but the update endpoint announced version 0.3.0-alpha.4. tampered')), /tampered/);
});

test('the app asks again every six hours and reads the prerelease manifest', () => {
  assert.equal(UPDATE_INTERVAL_MS, 6 * 60 * 60 * 1000);
  assert.equal(tauri.plugins.updater.endpoints[0], UPDATE_ENDPOINT);
  assert.equal(tauri.plugins.updater.endpoints.some(url => url.includes('/releases/latest/')), false);
  assert.equal(tauri.plugins.updater.requireSignedVersion, true);
  assert.equal(tauri.bundle.createUpdaterArtifacts, true);
  assert.equal(
    tauri.plugins.updater.pubkey,
    'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI0NTM2QUIyRjMzQjU2Q0QKUldUTlZqdnpzbXBUSkp4ZmxWZHN5OXdxR2djZEVYb2o3NzM3UHpzdVlDZ25aTFNyRUdGWjA5b2QK',
  );
});

test('MSI gets a numeric build and the app version keeps the prerelease', () => {
  assert.equal(wixVersion('0.3.0-alpha.3'), '0.3.0.3');
  assert.equal(wixVersion('0.3.0-alpha.10'), '0.3.0.10');
  assert.equal(wixVersion('0.3.0'), '0.3.0.0');
  assert.throws(() => wixVersion('0.3.0-alpha'), /MSI/);
});

test('only the updater bundles become platforms, and the signature is the sig file in base64', () => {
  assert.equal(platformOf('src-tauri/target/release/bundle/appimage/Orbit.AppImage.sig'), 'linux-x86_64');
  assert.equal(platformOf('src-tauri/target/release/bundle/nsis/Orbit-setup.exe.sig'), 'windows-x86_64');
  assert.equal(platformOf('src-tauri/target/release/bundle/msi/Orbit.msi.sig'), '');
  assert.equal(platformOf('src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbit.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(platformOf('src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Orbit.app.tar.gz.sig'), 'darwin-x86_64');
  const bytes = Buffer.from('untrusted comment: signature\nABC=\n');
  assert.equal(signatureField(bytes), Buffer.from('untrusted comment: signature\nABC=\n').toString('base64'));
  const already = Buffer.from(bytes).toString('base64');
  assert.equal(signatureField(Buffer.from(already)), already);
  const fragment = fragmentFromSignatures({
    version: '0.3.0-alpha.3',
    tag: 'v0.3.0-alpha.3',
    repo: 'Anant/tekt.orbiter',
    files: [
      { path: 'bundle/nsis/Orbit-setup.exe.sig', name: 'Orbit-setup.exe', bytes },
      { path: 'bundle/msi/Orbit.msi.sig', name: 'Orbit.msi', bytes },
    ],
  });
  assert.deepEqual(Object.keys(fragment.platforms), ['windows-x86_64']);
  assert.equal(
    fragment.platforms['windows-x86_64'].url,
    'https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.3/Orbit-setup.exe',
  );
});

test('the manifest is refused until every platform has signed', () => {
  const one = platform => ({
    version: '0.3.0-alpha.3',
    platforms: { [platform]: { signature: 'c2ln', url: `https://example.invalid/${platform}` } },
  });
  assert.throws(() => assembleManifest([one('linux-x86_64')], { extensionVersion: '0.3.1', pubDate: '2026-12-06T00:00:00Z' }), /missing windows-x86_64/);
  const manifest = assembleManifest(UPDATE_PLATFORMS.map(one), { extensionVersion: '0.3.1', pubDate: '2026-12-06T00:00:00Z' });
  assert.equal(manifest.version, '0.3.0-alpha.3');
  assert.equal(manifest.extensionVersion, '0.3.1');
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...UPDATE_PLATFORMS].sort());
});
