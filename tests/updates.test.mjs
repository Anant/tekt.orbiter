import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  BUNDLED_EXTENSION_VERSION,
  UPDATE_ENDPOINT,
  UPDATE_INTERVAL_MS,
  compareSemver,
  extensionOffer,
  updateFailure,
} from '../src/updates.mjs';
import { publishUpdaterFeed, UPDATER_TITLE } from '../scripts/publish-updater-feed.mjs';
import { updaterFeedAction } from '../scripts/updater-feed.mjs';
import {
  UPDATE_PLATFORMS,
  assembleManifest,
  fragmentFromSignatures,
  platformOf,
  releaseAssetName,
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
  assert.equal(extensionOffer({ extensionVersion: '0.3.4' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.3' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.5' }), '0.3.5');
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
  assert.equal(platformOf('src-tauri/target/release/bundle/appimage/Orbiter.AppImage.sig'), 'linux-x86_64');
  assert.equal(platformOf('src-tauri/target/release/bundle/nsis/Orbiter-setup.exe.sig'), 'windows-x86_64');
  assert.equal(platformOf('src-tauri/target/release/bundle/msi/Orbiter.msi.sig'), '');
  assert.equal(platformOf('src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(platformOf('src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig'), 'darwin-x86_64');
  const bytes = Buffer.from('untrusted comment: signature\nABC=\n');
  assert.equal(signatureField(bytes), Buffer.from('untrusted comment: signature\nABC=\n').toString('base64'));
  const already = Buffer.from(bytes).toString('base64');
  assert.equal(signatureField(Buffer.from(already)), already);
  const fragment = fragmentFromSignatures({
    version: '0.3.0-alpha.3',
    tag: 'v0.3.0-alpha.3',
    repo: 'Anant/tekt.orbiter',
    files: [
      { path: 'bundle/nsis/Orbiter-setup.exe.sig', name: 'Orbiter-setup.exe', bytes },
      { path: 'bundle/msi/Orbiter.msi.sig', name: 'Orbiter.msi', bytes },
    ],
  });
  assert.deepEqual(Object.keys(fragment.platforms), ['windows-x86_64']);
  assert.equal(
    fragment.platforms['windows-x86_64'].url,
    'https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.3/Orbiter-setup.exe',
  );
});

test('each Mac updater url is the archive tauri-action uploads for that architecture', () => {
  const bytes = Buffer.from('untrusted comment: signature\nABC=\n');
  assert.equal(
    releaseAssetName('src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', 'Orbiter.app.tar.gz'),
    'Orbiter_aarch64.app.tar.gz',
  );
  assert.equal(
    releaseAssetName('src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', 'Orbiter.app.tar.gz'),
    'Orbiter_x64.app.tar.gz',
  );
  assert.equal(
    releaseAssetName('target/aarch64-apple-darwin/release/bundle/macos/Orbit.app.tar.gz.sig', 'Orbit.app.tar.gz'),
    'Orbit_aarch64.app.tar.gz',
  );
  assert.equal(releaseAssetName('Orbiter_aarch64.app.tar.gz.sig', 'Orbiter_aarch64.app.tar.gz'), 'Orbiter_aarch64.app.tar.gz');
  assert.equal(releaseAssetName('Orbiter_x64.app.tar.gz.sig', 'Orbiter_x64.app.tar.gz'), 'Orbiter_x64.app.tar.gz');
  const built = fragmentFromSignatures({
    version: '0.3.0-alpha.4',
    tag: 'v0.3.0-alpha.4',
    repo: 'Anant/tekt.orbiter',
    files: [
      { path: 'src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', name: 'Orbiter.app.tar.gz', bytes },
      { path: 'src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', name: 'Orbiter.app.tar.gz', bytes },
      { path: 'src-tauri/target/release/bundle/appimage/Orbiter_0.3.0-alpha.4_amd64.AppImage.sig', name: 'Orbiter_0.3.0-alpha.4_amd64.AppImage', bytes },
      { path: 'src-tauri/target/release/bundle/nsis/Orbiter_0.3.0-alpha.4_x64-setup.exe.sig', name: 'Orbiter_0.3.0-alpha.4_x64-setup.exe', bytes },
      { path: 'src-tauri/target/release/bundle/deb/Orbiter_0.3.0-alpha.4_amd64.deb.sig', name: 'Orbiter_0.3.0-alpha.4_amd64.deb', bytes },
    ],
  });
  const base = 'https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.4/';
  assert.equal(built.platforms['darwin-aarch64'].url, `${base}Orbiter_aarch64.app.tar.gz`);
  assert.equal(built.platforms['darwin-x86_64'].url, `${base}Orbiter_x64.app.tar.gz`);
  assert.equal(built.platforms['linux-x86_64'].url, `${base}Orbiter_0.3.0-alpha.4_amd64.AppImage`);
  assert.equal(built.platforms['windows-x86_64'].url, `${base}Orbiter_0.3.0-alpha.4_x64-setup.exe`);
  assert.equal(Object.keys(built.platforms).length, 4);
  assert.equal(built.platforms['darwin-aarch64'].signature, signatureField(bytes));

  assert.equal(platformOf('Orbiter_aarch64.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(platformOf('Orbiter_x64.app.tar.gz.sig'), 'darwin-x86_64');
  assert.equal(platformOf('Orbit_aarch64.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(platformOf('Orbiter_0.3.0-alpha.4_amd64.AppImage.sig'), 'linux-x86_64');
  assert.equal(platformOf('Orbiter_0.3.0-alpha.4_x64-setup.exe.sig'), 'windows-x86_64');
  assert.equal(platformOf('Orbiter_0.3.0-alpha.4_amd64.deb.sig'), '');
  assert.equal(platformOf('Orbiter_0.3.0-alpha.4_x64_en-US.msi.sig'), '');
  const republished = fragmentFromSignatures({
    version: '0.3.0-alpha.4',
    tag: 'v0.3.0-alpha.4',
    repo: 'Anant/tekt.orbiter',
    files: [
      { path: 'release-sigs/Orbiter_aarch64.app.tar.gz.sig', name: 'Orbiter_aarch64.app.tar.gz', bytes },
      { path: 'release-sigs/Orbiter_x64.app.tar.gz.sig', name: 'Orbiter_x64.app.tar.gz', bytes },
      { path: 'release-sigs/Orbiter_0.3.0-alpha.4_amd64.AppImage.sig', name: 'Orbiter_0.3.0-alpha.4_amd64.AppImage', bytes },
      { path: 'release-sigs/Orbiter_0.3.0-alpha.4_x64-setup.exe.sig', name: 'Orbiter_0.3.0-alpha.4_x64-setup.exe', bytes },
      { path: 'release-sigs/Orbiter_0.3.0-alpha.4_amd64.deb.sig', name: 'Orbiter_0.3.0-alpha.4_amd64.deb', bytes },
      { path: 'release-sigs/Orbiter_0.3.0-alpha.4_x64_en-US.msi.sig', name: 'Orbiter_0.3.0-alpha.4_x64_en-US.msi', bytes },
    ],
  });
  assert.equal(republished.platforms['darwin-aarch64'].url, `${base}Orbiter_aarch64.app.tar.gz`);
  assert.equal(republished.platforms['darwin-x86_64'].url, `${base}Orbiter_x64.app.tar.gz`);
  const manifest = assembleManifest([republished], { extensionVersion: '0.3.2', pubDate: '2026-12-09T00:00:00Z' });
  assert.equal(manifest.platforms['darwin-aarch64'].url, `${base}Orbiter_aarch64.app.tar.gz`);
  assert.equal(manifest.platforms['darwin-x86_64'].url, `${base}Orbiter_x64.app.tar.gz`);

  const shared = 'https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.4/Orbiter.app.tar.gz';
  assert.throws(() => assembleManifest([{
    version: '0.3.0-alpha.4',
    platforms: {
      'linux-x86_64': { signature: 'c2ln', url: `${base}Orbiter_0.3.0-alpha.4_amd64.AppImage` },
      'windows-x86_64': { signature: 'c2ln', url: `${base}Orbiter_0.3.0-alpha.4_x64-setup.exe` },
      'darwin-aarch64': { signature: 'c2ln', url: shared },
      'darwin-x86_64': { signature: 'c2ln', url: `${base}Orbiter_x64.app.tar.gz` },
    },
  }], { extensionVersion: '0.3.2', pubDate: '2026-12-09T00:00:00Z' }), /darwin-aarch64 names Orbiter\.app\.tar\.gz/);
});

test('an alpha.3 install still matches this build: same identity, same binary, renamed packages', () => {
  assert.equal(tauri.productName, 'Orbiter');
  assert.equal(tauri.mainBinaryName, 'orbit');
  assert.equal(tauri.identifier, 'md.tekt.orbit');
  assert.equal(tauri.app.windows[0].title, 'Orbiter');
  assert.equal(tauri.plugins.updater.endpoints[0], UPDATE_ENDPOINT);
  assert.equal(tauri.bundle.windows.wix.upgradeCode, 'e565e6a7-7e49-592e-a3b5-ba31cc409281');
  assert.deepEqual(tauri.bundle.linux.deb.replaces, ['orbit']);
  assert.deepEqual(tauri.bundle.linux.deb.conflicts, ['orbit']);
  assert.equal(extension.browser_specific_settings.gecko.id, 'orbit@anant.us');
  assert.equal(extension.name, 'Orbiter Link');
  assert.equal(extension.action.default_title, 'Orbiter Link');
  // The updater classifies a signature by its bundle directory, not the product prefix,
  // so an alpha.3 Orbit.app.tar.gz and the renamed Orbiter.app.tar.gz are the same platform.
  // The release asset still inserts the architecture, which is what alpha.3 published.
  assert.equal(platformOf('target/aarch64-apple-darwin/release/bundle/macos/Orbit.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(platformOf('target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig'), 'darwin-aarch64');
  assert.equal(
    releaseAssetName('target/x86_64-apple-darwin/release/bundle/macos/Orbit.app.tar.gz.sig', 'Orbit.app.tar.gz'),
    'Orbit_x64.app.tar.gz',
  );
  assert.equal(platformOf('target/release/bundle/nsis/Orbit_0.3.0-alpha.3_x64-setup.exe.sig'), 'windows-x86_64');
  assert.equal(platformOf('target/release/bundle/nsis/Orbiter_0.3.0-alpha.4_x64-setup.exe.sig'), 'windows-x86_64');
  const assetUrl = platform => `https://example.invalid/${{
    'linux-x86_64': 'Orbiter_0.3.0-alpha.4_amd64.AppImage',
    'windows-x86_64': 'Orbiter_0.3.0-alpha.4_x64-setup.exe',
    'darwin-aarch64': 'Orbiter_aarch64.app.tar.gz',
    'darwin-x86_64': 'Orbiter_x64.app.tar.gz',
  }[platform]}`;
  const notes = assembleManifest(UPDATE_PLATFORMS.map(platform => ({
    version: '0.3.0-alpha.4',
    platforms: { [platform]: { signature: 'c2ln', url: assetUrl(platform) } },
  })), { extensionVersion: '0.3.2', pubDate: '2026-12-08T00:00:00Z' }).notes;
  assert.equal(notes, 'Orbiter 0.3.0-alpha.4. Orbiter Link 0.3.2.');
  const hooks = readFileSync(new URL('../src-tauri/windows/installer-hooks.nsh', import.meta.url), 'utf8');
  assert.match(hooks, /Software\\\$\{MANUFACTURER\}\\Orbit/);
  assert.match(hooks, /LOCALAPPDATA\\Orbiter/);
  assert.match(hooks, /RMDir "\$LOCALAPPDATA\\Orbiter"/);
  assert.doesNotMatch(hooks, /Orbiter\\\*\.\*/);
  assert.match(hooks, /Orbit\$\{MANUFACTURER\}/);
  assert.doesNotMatch(hooks, /Delete "\$INSTDIR\\Orbit\.exe"/);
  assert.doesNotMatch(hooks, /ExecWait '\$R4'/);
  assert.match(hooks, /msiexec\.exe \/x "\$R6" \$R1 \/norestart/);
  assert.match(hooks, /SetRebootFlag true/);
  assert.match(hooks, /msiexec \$R3/);
  const renameAt = hooks.indexOf('Rename "$INSTDIR" "$LOCALAPPDATA\\Orbiter"');
  const leaveAt = hooks.lastIndexOf('SetOutPath $PLUGINSDIR', renameAt);
  const cwdAt = hooks.lastIndexOf('kernel32::SetCurrentDirectory(t "$PLUGINSDIR")', renameAt);
  const restoreAt = hooks.indexOf('SetOutPath $INSTDIR', renameAt);
  assert.ok(leaveAt !== -1 && leaveAt < renameAt, 'rename while the installer still uses the old folder');
  assert.ok(cwdAt !== -1 && cwdAt < renameAt, 'working directory still inside the folder being renamed');
  assert.ok(restoreAt > renameAt, 'output path not restored after the rename');
  const sh = readFileSync(new URL('../scripts/install.sh', import.meta.url), 'utf8');
  const ps1 = readFileSync(new URL('../scripts/install.ps1', import.meta.url), 'utf8');
  assert.match(sh, /Orbiter\.app/);
  assert.match(sh, /Orbit\.app/);
  assert.match(sh, /Contents\/MacOS\/orbit/);
  assert.match(ps1, /LOCALAPPDATA\\Orbiter\\orbit\.exe/);
  assert.match(ps1, /LOCALAPPDATA\\Orbit\\orbit\.exe/);
  const service = readFileSync(new URL('../src-tauri/src/service.rs', import.meta.url), 'utf8');
  const probe = readFileSync(new URL('../browser-extension/orbit.js', import.meta.url), 'utf8');
  assert.match(service, /"orbit": true/);
  assert.match(probe, /orbit === true/);
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const main = readFileSync(new URL('../src-tauri/src/main.rs', import.meta.url), 'utf8');
  assert.match(app, /orbiter-backup\.json/);
  assert.match(app, /orbit-backup\.json/);
  assert.match(main, /orbiter-backup\.json/);
  assert.match(main, /orbit-backup\.json/);
});

test('an older tag does not replace a newer updater feed', () => {
  assert.equal(updaterFeedAction('0.3.0-alpha.4', '0.3.0-alpha.3'), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.4', '0.3.0-alpha.4'), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.4', ''), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.4', null), 'replace');
  assert.equal(updaterFeedAction('0.3.0', '0.3.0-alpha.10'), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.10', '0.3.0-alpha.4'), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.3', '0.3.0-alpha.4'), 'keep');
  assert.equal(updaterFeedAction('0.3.0-alpha.4', '0.3.0'), 'keep');
  assert.throws(() => updaterFeedAction('', '0.3.0-alpha.4'), /candidate/);
});

test('a dispatch of an older tag uploads that release and leaves a newer feed', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dispatch-'));
  const manifest = join(root, 'latest.json');
  writeFileSync(manifest, `${JSON.stringify({ version: '0.3.0-alpha.3' })}\n`);
  const calls = [];
  const action = publishUpdaterFeed({
    tag: 'v0.3.0-alpha.3',
    manifestPath: manifest,
    gh(args) {
      calls.push(args);
      if (args[1] === 'download') {
        const dir = args[args.indexOf('--dir') + 1];
        writeFileSync(join(dir, 'latest.json'), `${JSON.stringify({ version: '0.3.0-alpha.4' })}\n`);
      }
    },
  });
  assert.equal(action, 'keep');
  assert.deepEqual(calls.map(args => args.slice(0, 3).join(' ')), [
    'release upload v0.3.0-alpha.3',
    'release view updater',
    'release edit updater',
    'release download updater',
  ]);
  const edit = calls.find(args => args[1] === 'edit');
  assert.equal(edit[edit.indexOf('--title') + 1], UPDATER_TITLE);
  assert.equal(/\bOrbit update manifest\b/.test(edit[edit.indexOf('--title') + 1]), false);
  const releaseYml = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  const manifestJob = releaseYml.slice(releaseYml.indexOf('  manifest:'));
  assert.match(manifestJob, /node scripts\/publish-updater-feed\.mjs "\$RELEASE_TAG" latest\.json/);
  assert.doesNotMatch(manifestJob, /gh release upload updater/);
});

test('a missing updater release is created with the Orbiter title', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dispatch-'));
  const manifest = join(root, 'latest.json');
  writeFileSync(manifest, `${JSON.stringify({ version: '0.3.0-alpha.4' })}\n`);
  const calls = [];
  const action = publishUpdaterFeed({
    tag: 'v0.3.0-alpha.4',
    manifestPath: manifest,
    gh(args) {
      calls.push(args);
      if (args[1] === 'view') {
        const error = new Error('not found');
        error.status = 1;
        throw error;
      }
    },
  });
  assert.equal(action, 'create');
  const create = calls.find(args => args[1] === 'create');
  assert.equal(create[create.indexOf('--title') + 1], UPDATER_TITLE);
  assert.match(create[create.indexOf('--notes') + 1], /Orbiter's update check/);
  assert.equal(calls.some(args => args[1] === 'edit'), false);
});

test('a dispatch replaces the feed when the tag is current, and stops if the feed moves ahead', () => {
  function publish(tag, version, feeds) {
    const root = mkdtempSync(join(tmpdir(), 'orbit-dispatch-'));
    const manifest = join(root, 'latest.json');
    writeFileSync(manifest, `${JSON.stringify({ version })}\n`);
    const calls = [];
    let reads = 0;
    const action = publishUpdaterFeed({
      tag,
      manifestPath: manifest,
      gh(args) {
        calls.push(args);
        if (args[1] === 'download') {
          const dir = args[args.indexOf('--dir') + 1];
          writeFileSync(join(dir, 'latest.json'), `${JSON.stringify({ version: feeds[reads] })}\n`);
          reads += 1;
        }
      },
    });
    return { action, calls };
  }
  const forward = publish('v0.3.0-alpha.4', '0.3.0-alpha.4', ['0.3.0-alpha.3', '0.3.0-alpha.3']);
  assert.equal(forward.action, 'replace');
  assert.equal(forward.calls.filter(args => args[1] === 'upload' && args[2] === 'updater').length, 1);
  assert.equal(forward.calls.filter(args => args[1] === 'edit' && args[2] === 'updater').length, 1);
  const repair = publish('v0.3.0-alpha.4', '0.3.0-alpha.4', ['0.3.0-alpha.4', '0.3.0-alpha.4']);
  assert.equal(repair.action, 'replace');
  const moved = publish('v0.3.0-alpha.4', '0.3.0-alpha.4', ['0.3.0-alpha.3', '0.3.0-alpha.5']);
  assert.equal(moved.action, 'keep');
  assert.equal(moved.calls.some(args => args[1] === 'upload' && args[2] === 'updater'), false);
  assert.equal(moved.calls.some(args => args[1] === 'upload' && args[2] === 'v0.3.0-alpha.4'), true);
});

test('the manifest is refused until every platform has signed', () => {
  const one = platform => ({
    version: '0.3.0-alpha.3',
    platforms: { [platform]: { signature: 'c2ln', url: `https://example.invalid/${{
      'linux-x86_64': 'Orbit_0.3.0-alpha.3_amd64.AppImage',
      'windows-x86_64': 'Orbit_0.3.0-alpha.3_x64-setup.exe',
      'darwin-aarch64': 'Orbit_aarch64.app.tar.gz',
      'darwin-x86_64': 'Orbit_x64.app.tar.gz',
    }[platform]}` } },
  });
  assert.throws(() => assembleManifest([one('linux-x86_64')], { extensionVersion: '0.3.1', pubDate: '2026-12-06T00:00:00Z' }), /missing windows-x86_64/);
  const manifest = assembleManifest(UPDATE_PLATFORMS.map(one), { extensionVersion: '0.3.1', pubDate: '2026-12-06T00:00:00Z' });
  assert.equal(manifest.version, '0.3.0-alpha.3');
  assert.equal(manifest.extensionVersion, '0.3.1');
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...UPDATE_PLATFORMS].sort());
});
