import test, { mock } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { readSource } from './_source.mjs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  APP_CHECK_MS,
  APP_VERSION,
  BUNDLED_EXTENSION_VERSION,
  LATEST_RELEASE_PAGE,
  MANIFEST_CHECK_MS,
  DEV_UPDATE_ENDPOINT,
  UPDATE_ENDPOINT,
  UPDATE_INTERVAL_MS,
  UpdateFeedError,
  UpdateManifestError,
  UpdateTimeoutError,
  compareSemver,
  devVersionFollowing,
  explicitUpdateFailure,
  extensionOffer,
  fetchUpdateManifest,
  isDevVersion,
  isPublishedDevVersion,
  isVersion,
  releaseChannel,
  updateChannel,
  updateEndpoint,
  updateFailure,
  validateUpdateManifest,
  withTimeout,
  isMissingUpdaterPlatform,
} from '../src/updates.mjs';
import { DEV_FEED_TAG, DEV_RELEASE_TAG, publishDevUpdaterFeed, readDevFeedVersion } from '../scripts/publish-dev-updater-feed.mjs';
import { publishedDevVersion } from '../scripts/stamp-release-version.mjs';
import { devReleaseAction } from '../scripts/dev-release-gate.mjs';
import { stagedDevAssetName } from '../scripts/stage-dev-release-assets.mjs';
import { newestAppleSiliconVersion, pruneDevAssetAction, pruneDevReleaseAssets } from '../scripts/prune-dev-release-assets.mjs';
import { macBundleCheck, macFragmentCheck } from '../scripts/dev-macos-artifacts.mjs';
import { UpdateSignatureError, signedVersion, verifyUpdateManifest } from '../scripts/verify-update-signatures.mjs';
import { assembleFromDirectory, readFragments } from '../scripts/assemble-update-manifest.mjs';
import { publishUpdaterFeed, UPDATER_TITLE } from '../scripts/publish-updater-feed.mjs';
import { latestReleaseAction, promoteLatestRelease } from '../scripts/promote-latest-release.mjs';
import { updaterFeedAction } from '../scripts/updater-feed.mjs';
import {
  DEV_CORE_UPDATE_PLATFORMS,
  DEV_UPDATE_PLATFORMS,
  UPDATE_PLATFORMS,
  assembleManifest,
  fragmentFromSignatures,
  platformOf,
  releaseAssetName,
  signatureField,
  wixVersion,
} from '../scripts/updater-manifest.mjs';

const tauri = JSON.parse(readSource(new URL('../src-tauri/tauri.conf.json', import.meta.url)));
const extension = JSON.parse(readSource(new URL('../browser-extension/manifest.json', import.meta.url)));

test('a prerelease is older than the next prerelease, and older than the release', () => {
  assert.ok(compareSemver('0.3.0-alpha.3', '0.3.0-alpha.2') > 0);
  assert.ok(compareSemver('0.3.0-alpha.10', '0.3.0-alpha.3') > 0);
  assert.ok(compareSemver('0.3.0', '0.3.0-alpha.10') > 0);
  assert.equal(compareSemver('0.3.0-alpha.3', '0.3.0-alpha.3'), 0);
  assert.ok(compareSemver('0.3.0-alpha.3+3', '0.3.0-alpha.4+4') < 0);
});

test('the extension notice is only for a newer zip', () => {
  assert.equal(extensionOffer({ extensionVersion: '0.3.6' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.5' }), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.7' }), '0.3.7');
  assert.equal(extensionOffer({}), '');
  assert.equal(BUNDLED_EXTENSION_VERSION, extension.version);
});

test('a missed network check stays quiet and a bad signature does not', () => {
  assert.equal(updateFailure(Error('error sending request for url (https://github.com)')), '');
  assert.equal(
    updateFailure(Error('Could not fetch a valid release JSON from the remote')),
    'Could not fetch a valid release JSON from the remote',
  );
  assert.match(updateFailure(Error('The signature abc could not be decoded')), /signature/);
  assert.match(updateFailure(Error('The update was signed for version 0.3.0 but the update endpoint announced version 0.3.0-alpha.4. tampered')), /tampered/);
});

test('the app asks again every six hours and reads the prerelease manifest', () => {
  assert.equal(UPDATE_INTERVAL_MS, 6 * 60 * 60 * 1000);
  assert.equal(tauri.plugins.updater.endpoints[0], UPDATE_ENDPOINT);
  assert.equal(tauri.plugins.updater.endpoints.some(url => url.includes('/releases/latest/')), false);
  assert.equal(tauri.plugins.updater.endpoints.some(url => url.includes('updater-dev')), false);
  assert.equal(tauri.plugins.updater.requireSignedVersion, true);
  assert.equal(tauri.plugins.updater.windows.installMode, 'quiet');
  assert.equal(tauri.bundle.createUpdaterArtifacts, true);
  assert.equal(tauri.bundle.windows.nsis.installMode, 'currentUser');
  assert.equal(
    tauri.plugins.updater.pubkey,
    'dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI0NTM2QUIyRjMzQjU2Q0QKUldUTlZqdnpzbXBUSkp4ZmxWZHN5OXdxR2djZEVYb2o3NzM3UHpzdVlDZ25aTFNyRUdGWjA5b2QK',
  );
});

test('MSI gets a numeric build and the app version keeps the prerelease', () => {
  assert.equal(wixVersion('0.3.0-alpha.3'), '0.3.0.3');
  assert.equal(wixVersion('0.3.0-alpha.10'), '0.3.0.10');
  assert.equal(wixVersion('0.3.0-alpha.6.dev'), '0.3.0.6');
  assert.equal(wixVersion('0.3.0-dev'), '0.3.0.0');
  assert.equal(wixVersion('0.3.0-dev.12'), '0.3.0.12');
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
  const hooks = readSource(new URL('../src-tauri/windows/installer-hooks.nsh', import.meta.url));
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
  const sh = readSource(new URL('../scripts/install.sh', import.meta.url));
  const ps1 = readSource(new URL('../scripts/install.ps1', import.meta.url));
  assert.match(sh, /Orbiter\.app/);
  assert.match(sh, /Orbit\.app/);
  assert.match(sh, /Contents\/MacOS\/orbit/);
  // Setup updates an alpha.3 copy where it is, whatever folder it was given, and records that folder.
  assert.match(ps1, /Join-Path \$appDir 'orbit\.exe'/);
  assert.match(ps1, /HKCU:\\Software\\Tekt\\Orbiter/);
  assert.match(ps1, /Join-Path \$recorded 'orbit\.exe'/);
  const service = readSource(new URL('../src-tauri/src/service.rs', import.meta.url));
  const probe = readSource(new URL('../browser-extension/orbit.js', import.meta.url));
  assert.match(service, /"orbit": true/);
  assert.match(probe, /orbit === true/);
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  const main = readSource(new URL('../src-tauri/src/main.rs', import.meta.url));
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
  assert.ok(edit.includes('--latest=false'), 'the updater release must not become Latest');
  assert.equal(edit[edit.indexOf('--title') + 1], UPDATER_TITLE);
  assert.equal(/\bOrbit update manifest\b/.test(edit[edit.indexOf('--title') + 1]), false);
  const releaseYml = readSource(new URL('../.github/workflows/release.yml', import.meta.url));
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
  assert.ok(create.includes('--prerelease'));
  assert.ok(create.includes('--latest=false'), 'a new updater release must not become Latest');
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

test('a Dev feed may omit darwin-x86_64; a tagged release may not', () => {
  const fragment = platform => ({
    version: '0.3.0-dev.12',
    platforms: { [platform]: { signature: 'c2ln', url: `https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/${{
      'linux-x86_64': 'Orbiter_0.3.0-dev.12_amd64.AppImage',
      'windows-x86_64': 'Orbiter_0.3.0-dev.12_x64-setup.exe',
      'darwin-aarch64': 'Orbiter_0.3.0-dev.12_aarch64.app.tar.gz',
      'darwin-x86_64': 'Orbiter_0.3.0-dev.12_x64.app.tar.gz',
    }[platform]}` } },
  });
  const withoutIntel = DEV_UPDATE_PLATFORMS.map(fragment);
  assert.throws(
    () => assembleManifest(withoutIntel, { extensionVersion: '0.3.5', pubDate: '2026-12-21T00:00:00Z' }),
    /missing darwin-x86_64/,
  );
  const manifest = assembleManifest(withoutIntel, {
    extensionVersion: '0.3.5',
    pubDate: '2026-12-21T00:00:00Z',
    platforms: DEV_UPDATE_PLATFORMS,
  });
  assert.equal(manifest.platforms['darwin-x86_64'], undefined);
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...DEV_UPDATE_PLATFORMS].sort());
  assert.throws(
    () => assembleManifest(withoutIntel.filter(item => !item.platforms['darwin-aarch64']), {
      extensionVersion: '0.3.5',
      pubDate: '2026-12-21T00:00:00Z',
      platforms: DEV_UPDATE_PLATFORMS,
    }),
    /missing darwin-aarch64/,
  );
  const linuxAndWindows = withoutIntel.filter(item => !item.platforms['darwin-aarch64']);
  const partial = assembleManifest(linuxAndWindows, {
    extensionVersion: '0.3.5',
    pubDate: '2026-12-21T00:00:00Z',
    platforms: DEV_CORE_UPDATE_PLATFORMS,
  });
  assert.equal(partial.platforms['darwin-aarch64'], undefined);
  assert.equal(partial.platforms['darwin-x86_64'], undefined);
  assert.deepEqual(Object.keys(partial.platforms).sort(), [...DEV_CORE_UPDATE_PLATFORMS].sort());
  assert.throws(
    () => assembleManifest(linuxAndWindows.filter(item => !item.platforms['windows-x86_64']), {
      extensionVersion: '0.3.5',
      pubDate: '2026-12-21T00:00:00Z',
      platforms: DEV_CORE_UPDATE_PLATFORMS,
    }),
    /missing windows-x86_64/,
  );
});

// ── #45: the update path every local install depends on ──────────────────────────────────────
// The app's own "is this newer" is the updater plugin's semver comparison in Rust. compareSemver
// decides the extension notice and whether a tag may replace the feed, so it must agree with it.

test('alpha.N is offered alpha.N+1, across the 9 to 10 boundary, and every prerelease reaches stable', () => {
  for (let n = 1; n <= 20; n += 1) {
    const installed = `0.3.0-alpha.${n}`;
    const next = `0.3.0-alpha.${n + 1}`;
    assert.ok(compareSemver(next, installed) > 0, `${next} should be newer than ${installed}`);
    assert.ok(compareSemver(installed, next) < 0, `${installed} should be older than ${next}`);
    assert.equal(updaterFeedAction(next, installed), 'replace');
    assert.equal(updaterFeedAction(installed, next), 'keep');
    assert.ok(compareSemver('0.3.0', installed) > 0, `0.3.0 should be newer than ${installed}`);
  }
  const shuffled = ['0.4.0', '0.3.0-alpha.10', '0.3.0', '0.3.1-alpha.1', '0.3.0-rc.1', '0.3.0-alpha.2', '0.3.0-beta.1', '0.3.0-alpha.1', '0.2.9'];
  assert.deepEqual([...shuffled].sort(compareSemver), [
    '0.2.9', '0.3.0-alpha.1', '0.3.0-alpha.2', '0.3.0-alpha.10', '0.3.0-beta.1', '0.3.0-rc.1', '0.3.0', '0.3.1-alpha.1', '0.4.0',
  ]);
  // Someone on the stable build is not offered a prerelease of the version they already have.
  assert.ok(compareSemver('0.3.0-alpha.7', '0.3.0') < 0);
  assert.ok(compareSemver('0.3.1-alpha.1', '0.3.0') > 0);
  assert.equal(compareSemver('v0.3.0-alpha.4', '0.3.0-alpha.4'), 0);
  assert.equal(compareSemver('0.3.0-alpha.4+9', '0.3.0-alpha.4+1'), 0);
  assert.equal(updateChannel('0.3.0-alpha.4'), 'alpha');
  assert.equal(updateChannel('0.3.0'), 'release');
});

test('a version that is not one throws instead of comparing as zero', () => {
  for (const bad of ['', 'latest', '0..1', '.3.0', 'v']) {
    assert.throws(() => compareSemver(bad, '0.3.0'), /Not a version/, JSON.stringify(bad));
  }
  assert.equal(isVersion('0.3.0-alpha.4'), true);
  assert.equal(isVersion('v0.3.0'), true);
  assert.equal(isVersion('0.3.0+7'), true);
  for (const bad of ['', '0.3', '0.3.0-', '03.0.0', 'latest', 3, null]) assert.equal(isVersion(bad), false, JSON.stringify(bad));
});

test('the manifest check gives up at exactly eight seconds, and a slow answer under that is read', async () => {
  assert.equal(MANIFEST_CHECK_MS, 8000);
  const flush = () => new Promise(resolve => setImmediate(resolve));
  mock.timers.enable({ apis: ['setTimeout'] });
  try {
    let settled = false;
    const hung = withTimeout(() => new Promise(() => {}), MANIFEST_CHECK_MS);
    hung.catch(() => {}).finally(() => { settled = true; });
    await flush();
    mock.timers.tick(MANIFEST_CHECK_MS - 1);
    await flush();
    assert.equal(settled, false, 'gave up before eight seconds');
    mock.timers.tick(1);
    await assert.rejects(hung, error => error instanceof UpdateTimeoutError && error.ms === 8000 && /did not answer within 8 seconds/.test(error.message) && /Check now to try again/.test(error.message));

    let answer;
    const slow = withTimeout(() => new Promise(resolve => { answer = resolve; }), MANIFEST_CHECK_MS);
    await flush();
    mock.timers.tick(MANIFEST_CHECK_MS - 1);
    answer({ extensionVersion: '0.3.7' });
    assert.equal(extensionOffer(await slow), '0.3.7');
  } finally {
    mock.timers.reset();
  }
  const timeout = new UpdateTimeoutError(MANIFEST_CHECK_MS);
  assert.equal(updateFailure(timeout), '', 'a timeout on the six-hour timer stays quiet');
  assert.match(explicitUpdateFailure(timeout), /within 8 seconds/);
  assert.match(explicitUpdateFailure(timeout), /Check now to try again/);
  assert.match(timeout.message, new RegExp(UPDATE_ENDPOINT.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.match(app, /check_channel_update/);
  assert.match(app, /downloadAndInstall/);
  assert.match(app, /relaunch/);
  assert.doesNotMatch(app, /plugin-opener|openUrl\(|LATEST_RELEASE_PAGE/);
  assert.match(app, /fetchUpdateManifest/);
  assert.match(app, />Retry</);
  assert.equal(APP_CHECK_MS, 15000);
});

// Messages as tauri-plugin-updater 2.14.1, minisign-verify 0.3, reqwest 0.13 and base64 0.22
// print them. The plugin's JS check() rejects with that string.
const FEED = 'https://github.com/Anant/tekt.orbiter/releases/download/updater/latest.json';
const LOUD = [
  'The signature verification failed',
  'The signature was created with a different key than the one provided',
  'Invalid encoding in minisign data',
  'Unexpected signature algorithm',
  'Invalid symbol 45, offset 3.',
  'Invalid padding',
  'The signature abc could not be decoded, please check if it is a valid base64 string. The signature must be the contents of the `.sig` file generated by the Tauri bundler, as a string.',
  'The update was signed for version 0.3.0-alpha.3 but the update endpoint announced version 0.3.0-alpha.4. The endpoint response may have been tampered with to force installing a different release.',
  "The update signature does not specify the version it was signed for, which `requireSignedVersion` requires. Re-sign and re-publish this release, or disable `requireSignedVersion`.",
  `error decoding response body for url (${FEED})`,
  'missing field `platforms` at line 1 column 42',
  'invalid type: integer `3`, expected a string at line 1 column 14',
  'the platform `linux-x86_64` was not found in the response `platforms` object',
  'None of the fallback platforms `["linux-x86_64-appimage"]` were found in the response `platforms` object',
];
const QUIET = [
  `error sending request for url (${FEED})`,
  'error resolving DNS',
  'Load failed',
  'TypeError: Load failed',
  'Failed to fetch',
  'NetworkError when attempting to fetch resource',
  'TypeError',
];

test('a bad signature or a malformed manifest is shown word for word; a missed check is not', () => {
  for (const message of LOUD) {
    assert.equal(updateFailure(message), message, `hidden: ${message}`);
    assert.equal(updateFailure(Error(message)), message);
    assert.equal(explicitUpdateFailure(message), message);
  }
  for (const message of QUIET) {
    assert.equal(updateFailure(message), '', `shown on the timer: ${message}`);
    assert.equal(explicitUpdateFailure(message), 'Could not reach the update source.');
  }
  const named = new UpdateManifestError('latest.json extensionVersion is not a version: "soon".');
  assert.equal(named.name, 'UpdateManifestError');
  assert.equal(updateFailure(named), named.message);
  const feed = new UpdateFeedError(404, FEED);
  assert.equal(feed.status, 404);
  assert.match(updateFailure(feed), /HTTP 404/);
  assert.match(explicitUpdateFailure(feed), new RegExp(FEED.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
  assert.match(explicitUpdateFailure(feed), /Check now to try again/);
  assert.equal(isMissingUpdaterPlatform('the platform `darwin-aarch64` was not found in the response `platforms` object'), true);
  assert.equal(isMissingUpdaterPlatform('None of the fallback platforms `["darwin-aarch64"]` were found in the response `platforms` object'), true);
  assert.equal(isMissingUpdaterPlatform('missing field `platforms` at line 1 column 42'), false);
  assert.equal(isMissingUpdaterPlatform('error decoding response body for url (https://github.com/Anant/tekt.orbiter/releases/download/updater-dev/latest.json)'), false);
  assert.equal(updateFailure('the platform `darwin-aarch64` was not found in the response `platforms` object'), 'the platform `darwin-aarch64` was not found in the response `platforms` object');
  const appCheck = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.match(appCheck, /channel==='dev'&&isMissingUpdaterPlatform\(error\)/);
  assert.equal(updateFailure('Could not fetch a valid release JSON from the remote'), 'Could not fetch a valid release JSON from the remote');
  assert.equal(updateFailure('operation timed out'), '', 'the timer classifier stays quiet; Check now says it');
  assert.match(explicitUpdateFailure('operation timed out'), /within 15 seconds/);
  assert.match(explicitUpdateFailure('operation timed out'), /Check now to try again/);
  for (const text of ['Load failed', 'Failed to fetch', 'NetworkError when attempting to fetch resource']) {
    const err = new TypeError(text);
    assert.equal(updateFailure(err), '', `TypeError(${text}) must stay quiet on background check`);
    assert.equal(explicitUpdateFailure(err), 'Could not reach the update source.');
  }
});

test('fetchUpdateManifest reads through Rust invoke when invokeImpl is provided', async () => {
  const calls = [];
  const manifest = await fetchUpdateManifest(UPDATE_ENDPOINT, {
    timeoutMs: 12000,
    async invokeImpl(cmd, args) {
      calls.push([cmd, args]);
      return { status: 200, url: UPDATE_ENDPOINT, body: JSON.stringify({ version: '0.3.0-alpha.7', extensionVersion: '0.3.7' }) };
    },
  });
  assert.deepEqual(calls, [['fetch_update_manifest', { timeoutMs: 12000, url: UPDATE_ENDPOINT }]]);
  assert.equal(manifest.version, '0.3.0-alpha.7');
  assert.equal(extensionOffer(manifest), '0.3.7');

  await assert.rejects(
    fetchUpdateManifest(UPDATE_ENDPOINT, {
      timeoutMs: 5000,
      async invokeImpl() { return { status: 503, url: UPDATE_ENDPOINT, body: '' }; },
    }),
    error => error instanceof UpdateFeedError && error.status === 503 && error.url === UPDATE_ENDPOINT,
  );

  await assert.rejects(
    fetchUpdateManifest(UPDATE_ENDPOINT, {
      timeoutMs: 5000,
      async invokeImpl() { return { status: 200, url: UPDATE_ENDPOINT, body: '{not json' }; },
    }),
    error => error instanceof UpdateManifestError && /is not JSON/.test(error.message),
  );

  await assert.rejects(
    fetchUpdateManifest(UPDATE_ENDPOINT, {
      timeoutMs: 5000,
      async invokeImpl() { throw 'operation timed out: deadline elapsed'; },
    }),
    error => error instanceof UpdateTimeoutError && error.ms === 5000 && error.url === UPDATE_ENDPOINT,
  );

  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.match(app, /fetchUpdateManifest\(endpoint,\{invokeImpl:invoke,timeoutMs:APP_CHECK_MS\}\)/);
  assert.match(app, /check_channel_update/);
  assert.match(app, /new Update\(metadata\)/);
  assert.match(app, />Retry<\/button>\s*<button type="button" className="text-button" onClick=\{\(\)=>setUpdateError\(''\)\}>Dismiss<\/button>/);
});

function goodManifest(overrides = {}) {
  const base = 'https://github.com/Anant/tekt.orbiter/releases/download/v0.3.0-alpha.4/';
  return {
    version: '0.3.0-alpha.4',
    notes: 'Orbiter 0.3.0-alpha.4. Orbiter Link 0.3.5.',
    pub_date: '2026-12-09T00:00:00Z',
    extensionVersion: '0.3.5',
    platforms: {
      'linux-x86_64': { signature: 'c2ln', url: `${base}Orbiter_0.3.0-alpha.4_amd64.AppImage` },
      'windows-x86_64': { signature: 'c2ln', url: `${base}Orbiter_0.3.0-alpha.4_x64-setup.exe` },
      'darwin-aarch64': { signature: 'c2ln', url: `${base}Orbiter_aarch64.app.tar.gz` },
      'darwin-x86_64': { signature: 'c2ln', url: `${base}Orbiter_x64.app.tar.gz` },
    },
    ...overrides,
  };
}

test('a malformed manifest is refused by name, with the field that moved', () => {
  assert.equal(validateUpdateManifest(goodManifest(), { platforms: UPDATE_PLATFORMS }).version, '0.3.0-alpha.4');
  const linuxOnly = { 'linux-x86_64': goodManifest().platforms['linux-x86_64'] };
  const cases = [
    [null, /is not a JSON object/],
    [[], /is not a JSON object/],
    [goodManifest({ version: undefined }), /version is not a version: undefined/],
    [goodManifest({ version: 'latest' }), /version is not a version: "latest"/],
    [goodManifest({ version: 3 }), /version is not a version: 3/],
    [goodManifest({ platforms: undefined }), /has no platforms object/],
    [goodManifest({ platforms: [] }), /has no platforms object/],
    [goodManifest({ platforms: {} }), /has no platforms\./],
    [goodManifest({ platforms: { 'linux-x86_64': { url: 'https://example.invalid/a' } } }), /linux-x86_64 has no signature/],
    [goodManifest({ platforms: { 'linux-x86_64': { signature: 'c2ln', url: 'http://example.invalid/a' } } }), /linux-x86_64 url is not https/],
    [goodManifest({ extensionVersion: 'soon' }), /extensionVersion is not a version: "soon"/],
  ];
  for (const [manifest, pattern] of cases) {
    assert.throws(() => validateUpdateManifest(manifest), error => error instanceof UpdateManifestError
      && error.name === 'UpdateManifestError' && pattern.test(error.message), String(pattern));
  }
  assert.throws(() => validateUpdateManifest(goodManifest({ platforms: linuxOnly }), { platforms: UPDATE_PLATFORMS }),
    error => error instanceof UpdateManifestError && /is missing windows-x86_64/.test(error.message));
  const assembled = assembleManifest(UPDATE_PLATFORMS.map(platform => ({
    version: '0.3.0-alpha.4',
    platforms: { [platform]: goodManifest().platforms[platform] },
  })), { extensionVersion: '0.3.5', pubDate: '2026-12-09T00:00:00Z' });
  assert.doesNotThrow(() => validateUpdateManifest(assembled, { platforms: UPDATE_PLATFORMS }));
});

test('the Orbiter Link notice offers only a newer version and names a broken one', () => {
  for (const manifest of [null, undefined, 'latest', {}, { extensionVersion: null }, { extensionVersion: '' }]) {
    assert.equal(extensionOffer(manifest), '', JSON.stringify(manifest));
  }
  assert.equal(extensionOffer({ extensionVersion: BUNDLED_EXTENSION_VERSION }), '');
  assert.equal(extensionOffer({ extensionVersion: ' 0.3.7 ' }), '0.3.7');
  assert.equal(extensionOffer({ extensionVersion: 'v0.3.7' }), '0.3.7');
  assert.equal(extensionOffer({ extensionVersion: '0.4.0' }), '0.4.0');
  assert.equal(extensionOffer({ extensionVersion: '0.3.7-beta.1' }), '0.3.7-beta.1');
  assert.equal(extensionOffer({ extensionVersion: '0.3.6-beta.1' }), '', 'a prerelease of the bundled version is older');
  assert.equal(extensionOffer({ extensionVersion: '0.3.7' }, '0.3.7'), '');
  assert.equal(extensionOffer({ extensionVersion: '0.3.7' }, '0.3.4'), '0.3.7');
  assert.equal(extensionOffer({ extensionVersion: 'soon' }), 'unknown/invalid (soon)');
  assert.equal(extensionOffer({ extensionVersion: '  not a version  ' }), 'unknown/invalid (  not a version  )');
  assert.equal(extensionOffer({ extensionVersion: 3 }), 'unknown/invalid (3)');
  assert.equal(extensionOffer({ extensionVersion: { v: 1 } }), 'unknown/invalid ({"v":1})');
});

test('package.json, tauri.conf.json and the bundled APP_VERSION are one version, and the release stamp moves all of them', () => {
  const pkg = JSON.parse(readSource(new URL('../package.json', import.meta.url)));
  assert.equal(APP_VERSION, pkg.version);
  assert.equal(tauri.version, pkg.version);
  assert.equal(tauri.bundle.windows.wix.version, wixVersion(pkg.version));
  assert.ok(isVersion(APP_VERSION));
  // A literal here is what the stamp missed: alpha.4 to alpha.6 bundled '0.3.0-alpha.3'.
  const source = readSource(new URL('../src/updates.mjs', import.meta.url));
  assert.doesNotMatch(source, /APP_VERSION\s*=\s*['"]/);
  assert.match(source, /from '\.\.\/package\.json' with \{ type: 'json' \}/);

  const root = mkdtempSync(join(tmpdir(), 'orbit-stamp-'));
  mkdirSync(join(root, 'src-tauri'));
  copyFileSync(new URL('../package.json', import.meta.url), join(root, 'package.json'));
  copyFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), join(root, 'src-tauri', 'tauri.conf.json'));
  copyFileSync(new URL('../src-tauri/Cargo.toml', import.meta.url), join(root, 'src-tauri', 'Cargo.toml'));
  const script = fileURLToPath(new URL('../scripts/stamp-release-version.mjs', import.meta.url));
  execFileSync(process.execPath, [script, 'v0.3.0-alpha.11'], { cwd: root, stdio: 'pipe' });
  const stampedPkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  const stampedTauri = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'));
  assert.equal(stampedPkg.version, '0.3.0-alpha.11');
  assert.equal(stampedTauri.version, '0.3.0-alpha.11');
  assert.equal(stampedTauri.bundle.windows.wix.version, '0.3.0.11');
  assert.match(readFileSync(join(root, 'src-tauri', 'Cargo.toml'), 'utf8'), /^version = "0\.3\.0-alpha\.11"/m);
  execFileSync(process.execPath, [script, '--dev', 'v0.3.0-alpha.7'], { cwd: root, stdio: 'pipe' });
  const devPkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  const devTauri = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'));
  assert.equal(devPkg.version, '0.3.0-alpha.7.dev');
  assert.equal(devTauri.version, '0.3.0-alpha.7.dev');
  assert.equal(devTauri.bundle.windows.wix.version, '0.3.0.7');
  assert.match(readFileSync(join(root, 'src-tauri', 'Cargo.toml'), 'utf8'), /^version = "0\.3\.0-alpha\.7\.dev"/m);
  assert.equal(tauri.app.windows[0].resizable, true);
});

const fixture = name => new URL(`./fixtures/updater/${name}`, import.meta.url);
const TEST_PUBKEY = readFileSync(fixture('test-key.pub')).toString('base64');
const OTHER_PUBKEY = readFileSync(fixture('other-key.pub')).toString('base64');
const PAYLOAD = 'Orbiter_0.3.0-alpha.4_amd64.AppImage';
const SIGNATURE = readFileSync(fixture(`${PAYLOAD}.sig`)).toString('base64');
const sig = (trusted, untrusted = 'untrusted comment: signature from tauri secret key') =>
  Buffer.from(`${untrusted}\nRUQ=\ntrusted comment: ${trusted}\nAAA=\n`).toString('base64');

test('the signed version is the trusted comment field, so alpha.1 cannot pass as alpha.10', () => {
  assert.equal(signedVersion(readFileSync(fixture(`${PAYLOAD}.sig`), 'utf8')), '0.3.0-alpha.4');
  assert.equal(signedVersion('untrusted comment: x\nRUQ=\ntrusted comment: timestamp:1\tfile:a\n'), '');
  assert.equal(signedVersion('nothing here'), '');
  const manifest = goodManifest({ version: '0.3.0-alpha.1' });
  for (const entry of Object.values(manifest.platforms)) entry.signature = sig('timestamp:1\tfile:a\tversion:0.3.0-alpha.10');
  assert.throws(() => verifyUpdateManifest(manifest, { pubkey: TEST_PUBKEY, download() {}, minisign() {} }),
    error => error instanceof UpdateSignatureError && /signed for 0\.3\.0-alpha\.10, but latest\.json announces 0\.3\.0-alpha\.1/.test(error.message));
});

test('signature verification names the platform and what failed', () => {
  const withSig = signature => {
    const manifest = goodManifest();
    for (const entry of Object.values(manifest.platforms)) entry.signature = signature;
    return manifest;
  };
  const signed = sig('timestamp:1\tfile:a\tversion:0.3.0-alpha.4');
  const ok = { pubkey: TEST_PUBKEY, download() {}, minisign() {} };
  assert.deepEqual(verifyUpdateManifest(withSig(signed), ok), Object.keys(goodManifest().platforms));
  assert.throws(() => verifyUpdateManifest(withSig(signed), { ...ok, pubkey: '' }), UpdateSignatureError);
  assert.throws(() => verifyUpdateManifest(withSig(Buffer.from('raw bytes').toString('base64')), ok),
    error => error instanceof UpdateSignatureError && /linux-x86_64 signature is not the base64 of a minisign \.sig file/.test(error.message));
  assert.throws(() => verifyUpdateManifest(withSig(sig('timestamp:1\tfile:a')), ok),
    error => error instanceof UpdateSignatureError && /names no version/.test(error.message));
  assert.throws(() => verifyUpdateManifest(withSig(signed), { ...ok, minisign() { throw Object.assign(Error('Command failed'), { status: 1 }); } }),
    error => error instanceof UpdateSignatureError && /^linux-x86_64 signature does not verify against the app public key \(minisign 1\)/.test(error.message));
  assert.throws(() => verifyUpdateManifest(withSig(signed), { ...ok, download() { throw Object.assign(Error('curl'), { status: 22 }); } }),
    error => error instanceof UpdateSignatureError && /was not on the release \(curl 22\)/.test(error.message));
  assert.throws(() => verifyUpdateManifest(goodManifest({ version: 'next' }), ok), UpdateManifestError);
  const missing = withSig(signed);
  delete missing.platforms['darwin-x86_64'];
  assert.throws(() => verifyUpdateManifest(missing, ok), error => error instanceof UpdateManifestError && /missing darwin-x86_64/.test(error.message));
  assert.deepEqual(
    verifyUpdateManifest(missing, { ...ok, platforms: DEV_UPDATE_PLATFORMS }),
    DEV_UPDATE_PLATFORMS,
  );
  const withoutMac = withSig(signed);
  delete withoutMac.platforms['darwin-x86_64'];
  delete withoutMac.platforms['darwin-aarch64'];
  assert.throws(
    () => verifyUpdateManifest(withoutMac, { ...ok, platforms: DEV_UPDATE_PLATFORMS }),
    error => error instanceof UpdateManifestError && /missing darwin-aarch64/.test(error.message),
  );
  assert.deepEqual(
    verifyUpdateManifest(withoutMac, { ...ok, platforms: DEV_CORE_UPDATE_PLATFORMS }),
    DEV_CORE_UPDATE_PLATFORMS,
  );
});

const MINISIGN = process.env.MINISIGN || 'minisign';
const hasMinisign = spawnSync(MINISIGN, ['-v']).status === 0;

test('a real minisign accepts the test payload and refuses a tampered one or another key', { skip: !hasMinisign && 'minisign is not on PATH (set MINISIGN to its path)' }, () => {
  const manifest = goodManifest({ platforms: { 'linux-x86_64': { signature: SIGNATURE, url: `https://example.invalid/${PAYLOAD}` } } });
  const minisign = args => execFileSync(MINISIGN, args, { stdio: 'pipe' });
  const serve = bytes => (_url, path) => writeFileSync(path, bytes);
  const real = readFileSync(fixture(PAYLOAD));
  const options = { pubkey: TEST_PUBKEY, platforms: ['linux-x86_64'], minisign, download: serve(real) };
  assert.deepEqual(verifyUpdateManifest(manifest, options), ['linux-x86_64']);
  assert.throws(() => verifyUpdateManifest(manifest, { ...options, download: serve(Buffer.concat([real, Buffer.from('x')])) }),
    error => error instanceof UpdateSignatureError && /linux-x86_64 signature does not verify/.test(error.message));
  assert.throws(() => verifyUpdateManifest(manifest, { ...options, pubkey: OTHER_PUBKEY }),
    error => error instanceof UpdateSignatureError && /does not verify against the app public key/.test(error.message));
});

test('assembly names a fragment that does not parse and checks the result before it is written', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-fragments-'));
  assert.throws(() => assembleFromDirectory(root, { extensionVersion: '0.3.5' }),
    error => error instanceof UpdateManifestError && /No updater fragments/.test(error.message));
  for (const platform of UPDATE_PLATFORMS) {
    mkdirSync(join(root, `updater-${platform}`));
    writeFileSync(join(root, `updater-${platform}`, 'updater-fragment.json'), JSON.stringify({
      version: '0.3.0-alpha.4',
      platforms: { [platform]: goodManifest().platforms[platform] },
    }));
  }
  const manifest = assembleFromDirectory(root, { extensionVersion: '0.3.5', pubDate: '2026-12-09T00:00:00Z' });
  assert.equal(manifest.version, '0.3.0-alpha.4');
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...UPDATE_PLATFORMS].sort());
  assert.throws(() => assembleFromDirectory(root, { extensionVersion: 'soon' }),
    error => error instanceof UpdateManifestError && /extensionVersion is not a version/.test(error.message));
  const broken = join(root, 'updater-linux-x86_64', 'updater-fragment.json');
  writeFileSync(broken, '{"version": "0.3.0-alpha.4", ');
  assert.throws(() => readFragments(root),
    error => error instanceof UpdateManifestError && error.message.includes(broken) && /is not JSON/.test(error.message));
});

test('assembling a Dev feed succeeds without a darwin-x86_64 fragment', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-fragments-'));
  const base = 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/';
  const urls = {
    'linux-x86_64': `${base}Orbiter_0.3.0-dev.12_amd64.AppImage`,
    'windows-x86_64': `${base}Orbiter_0.3.0-dev.12_x64-setup.exe`,
    'darwin-aarch64': `${base}Orbiter_0.3.0-dev.12_aarch64.app.tar.gz`,
  };
  for (const platform of DEV_UPDATE_PLATFORMS) {
    mkdirSync(join(root, `updater-${platform}`));
    writeFileSync(join(root, `updater-${platform}`, 'updater-fragment.json'), JSON.stringify({
      version: '0.3.0-dev.12',
      platforms: { [platform]: { signature: 'c2ln', url: urls[platform] } },
    }));
  }
  assert.throws(() => assembleFromDirectory(root, { extensionVersion: '0.3.5' }), /missing darwin-x86_64/);
  const manifest = assembleFromDirectory(root, {
    extensionVersion: '0.3.5',
    pubDate: '2026-12-21T00:00:00Z',
    platforms: DEV_UPDATE_PLATFORMS,
  });
  assert.equal(manifest.version, '0.3.0-dev.12');
  assert.equal(manifest.platforms['darwin-x86_64'], undefined);
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...DEV_UPDATE_PLATFORMS].sort());
});

test('assembling a Dev feed succeeds with only Linux and Windows fragments', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-partial-fragments-'));
  const base = 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/';
  const urls = {
    'linux-x86_64': `${base}Orbiter_0.3.0-dev.12_amd64.AppImage`,
    'windows-x86_64': `${base}Orbiter_0.3.0-dev.12_x64-setup.exe`,
  };
  for (const platform of DEV_CORE_UPDATE_PLATFORMS) {
    mkdirSync(join(root, `updater-${platform}`));
    writeFileSync(join(root, `updater-${platform}`, 'updater-fragment.json'), JSON.stringify({
      version: '0.3.0-dev.12',
      platforms: { [platform]: { signature: 'c2ln', url: urls[platform] } },
    }));
  }
  assert.throws(() => assembleFromDirectory(root, { extensionVersion: '0.3.5' }), /missing darwin-aarch64/);
  assert.throws(
    () => assembleFromDirectory(root, { extensionVersion: '0.3.5', platforms: DEV_UPDATE_PLATFORMS }),
    /missing darwin-aarch64/,
  );
  const manifest = assembleFromDirectory(root, {
    extensionVersion: '0.3.5',
    pubDate: '2026-12-21T00:00:00Z',
    platforms: DEV_CORE_UPDATE_PLATFORMS,
  });
  assert.equal(manifest.version, '0.3.0-dev.12');
  assert.equal(manifest.platforms['darwin-aarch64'], undefined);
  assert.deepEqual(Object.keys(manifest.platforms).sort(), [...DEV_CORE_UPDATE_PLATFORMS].sort());

  const repo = fileURLToPath(new URL('..', import.meta.url));
  const out = join(mkdtempSync(join(tmpdir(), 'orbit-dev-partial-manifest-')), 'latest.json');
  execFileSync(process.execPath, ['scripts/assemble-update-manifest.mjs', root, out, '--dev'], {
    cwd: repo,
    stdio: 'pipe',
  });
  const written = JSON.parse(readFileSync(out, 'utf8'));
  assert.equal(written.version, '0.3.0-dev.12');
  assert.deepEqual(Object.keys(written.platforms).sort(), [...DEV_CORE_UPDATE_PLATFORMS].sort());
  const tagged = spawnSync(process.execPath, ['scripts/assemble-update-manifest.mjs', root, out], {
    cwd: repo,
    encoding: 'utf8',
  });
  assert.notEqual(tagged.status, 0);
  assert.match(`${tagged.stderr}${tagged.stdout}`, /missing darwin-aarch64/);
});

test('a dev build follows the latest tag and is offered the next one, without replacing the feed', () => {
  assert.equal(APP_VERSION, devVersionFollowing('v0.3.0-alpha.6'));
  assert.equal(isDevVersion(APP_VERSION), true);
  assert.equal(updateChannel(APP_VERSION), 'dev');
  assert.equal(updateChannel('0.3.0-alpha.6'), 'alpha');
  assert.equal(devVersionFollowing('v0.3.0'), '0.3.0-dev');
  assert.equal(devVersionFollowing('v0.3.0-alpha.6.dev'), '0.3.0-alpha.6.dev');
  const followed = '0.3.0-alpha.6';
  const dev = devVersionFollowing(`v${followed}`);
  assert.ok(compareSemver(dev, followed) > 0, 'a dev build is newer than the tag it follows');
  assert.ok(compareSemver('0.3.0-alpha.7', dev) > 0, 'the next tag is an update');
  assert.ok(compareSemver('0.3.0', dev) > 0, 'stable is an update');
  assert.ok(compareSemver(dev, '0.3.0-alpha.3') > 0, 'a dev build is not stuck on alpha.3');
  assert.equal(updaterFeedAction(dev, followed), 'keep');
  assert.equal(updaterFeedAction('0.3.0-alpha.7', followed), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.7', dev), 'replace');
  assert.equal(updaterFeedAction('0.3.0-alpha.5', followed), 'keep');
});

function withFeed(handler, run) {
  const server = createServer(handler);
  return new Promise((resolve, reject) => {
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address();
      Promise.resolve(run(`http://127.0.0.1:${port}/latest.json`)).then(resolve, reject).finally(() => {
        server.closeAllConnections?.();
        server.close();
      });
    });
  });
}

test('a local feed that hangs, answers non-2xx, or names a bad extension version is shown', async () => {
  const hung = await withFeed(() => {}, url => assert.rejects(
    fetchUpdateManifest(url, { timeoutMs: 1000 }),
    error => error instanceof UpdateTimeoutError && error.ms === 1000 && error.url === url
      && /within 1 second \(/.test(error.message) && error.message.includes(url) && /Check now to try again/.test(error.message),
  ));
  assert.equal(hung, undefined);

  const missing = await withFeed((_req, res) => {
    res.writeHead(503, { 'content-type': 'text/plain' });
    res.end('unavailable');
  }, async url => {
    await assert.rejects(fetchUpdateManifest(url, { timeoutMs: 2000 }), error => {
      assert.ok(error instanceof UpdateFeedError);
      assert.equal(error.status, 503);
      assert.equal(error.url, url);
      assert.match(error.message, /HTTP 503/);
      assert.match(error.message, /Check now to try again/);
      assert.equal(updateFailure(error), error.message);
      return true;
    });
    return url;
  });
  assert.match(missing, /^http:\/\/127\.0\.0\.1:\d+\/latest\.json$/);

  const broken = await withFeed((_req, res) => {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ version: '0.3.0-alpha.7', extensionVersion: 'not-a-version' }));
  }, async url => fetchUpdateManifest(url, { timeoutMs: 2000 }));
  assert.equal(extensionOffer(broken), 'unknown/invalid (not-a-version)');
  assert.equal(broken.version, '0.3.0-alpha.7');

  const next = await withFeed((_req, res) => {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ version: '0.3.0-alpha.7', extensionVersion: '0.3.5' }));
  }, async url => fetchUpdateManifest(url, { timeoutMs: 2000 }));
  const dev = devVersionFollowing('v0.3.0-alpha.6');
  assert.ok(compareSemver(next.version, dev) > 0, `${next.version} should update a ${dev} dev build`);
  assert.equal(updaterFeedAction(next.version, '0.3.0-alpha.6'), 'replace');
  assert.equal(updaterFeedAction(dev, '0.3.0-alpha.6'), 'keep');
});

test('an older tag does not take Latest back, and a newer one does', () => {
  assert.equal(latestReleaseAction('v0.3.0-alpha.7', 'v0.3.0-alpha.8'), 'keep');
  assert.equal(latestReleaseAction('v0.3.0-alpha.8', 'v0.3.0-alpha.7'), 'replace');
  assert.equal(latestReleaseAction('v0.3.0-alpha.8', 'v0.3.0-alpha.8'), 'replace');
  assert.equal(latestReleaseAction('v0.3.0-alpha.8', ''), 'replace');
  assert.equal(latestReleaseAction('v0.3.0-alpha.8', null), 'replace');
  assert.equal(latestReleaseAction('v0.3.0-alpha.8', 'updater'), 'replace');
  assert.equal(latestReleaseAction('v0.3.0', 'v0.3.0-alpha.10'), 'replace');
  assert.equal(latestReleaseAction('v0.3.0-alpha.6.dev', 'v0.3.0-alpha.6'), 'keep');
  assert.throws(() => latestReleaseAction('updater', 'v0.3.0-alpha.6'), /Not a version/);

  const calls = [];
  let reads = 0;
  const tags = ['v0.3.0-alpha.6', 'v0.3.0-alpha.8'];
  const action = promoteLatestRelease({
    tag: 'v0.3.0-alpha.7',
    gh(args) { calls.push(args); },
    readLatest() { return tags[reads++] ?? tags.at(-1); },
  });
  assert.equal(action, 'keep');
  assert.equal(calls.length, 0, 'an older tag must not edit Latest');

  const forward = [];
  promoteLatestRelease({
    tag: 'v0.3.0-alpha.8',
    gh(args) { forward.push(args); },
    readLatest() { return 'v0.3.0-alpha.7'; },
  });
  assert.deepEqual(forward, [['release', 'edit', 'v0.3.0-alpha.8', '--prerelease=false', '--latest']]);
});

test('download pages point at the latest release', () => {
  for (const file of ['README.md', 'INSTALL.md', 'src-tauri/src/install_page.rs', '.github/workflows/release.yml']) {
    const text = readSource(new URL(`../${file}`, import.meta.url));
    assert.match(text, /https:\/\/github\.com\/Anant\/tekt\.orbiter\/releases\/latest/, file);
  }
  const install = readSource(new URL('../INSTALL.md', import.meta.url));
  assert.doesNotMatch(install, /releases\/download\/v0\.3\.0/);
  assert.match(install, /releases\/latest\/download\/install\.sh/);
  assert.match(install, /releases\/latest\/download\/install\.ps1/);
  const release = readSource(new URL('../.github/workflows/release.yml', import.meta.url));
  assert.doesNotMatch(release, /releases\/download\/\$\{\{ github\.ref_name \}\}/);
  assert.match(release, /prerelease:\s*false/);
  assert.doesNotMatch(release, /prerelease:\s*\$\{\{\s*contains\(github\.ref_name,\s*'-'\)\s*\}\}/);
  const prepare = release.slice(release.indexOf('  prepare:'), release.indexOf('  publish:'));
  const publish = release.slice(release.indexOf('  publish:'), release.indexOf('  extension:'));
  const promote = release.slice(release.indexOf('  promote:'));
  assert.match(prepare, /--prerelease=false/);
  assert.match(prepare, /--latest=false/);
  // This job has no checkout, so gh cannot infer the repository from a git remote.
  assert.match(prepare, /GH_REPO:\s*\$\{\{\s*github\.repository\s*\}\}/);
  assert.doesNotMatch(prepare, /actions\/checkout/);
  assert.match(prepare, /--notes "\$RELEASE_NOTES"/);
  assert.match(prepare, /## Download Orbiter/);
  assert.doesNotMatch(prepare, /Building installers/);
  assert.doesNotMatch(publish, /releaseBody:/);
  assert.match(publish, /needs: prepare/);
  assert.doesNotMatch(publish, /gh release edit[^\n]*--latest/);
  assert.match(promote, /needs: \[publish, extension\]/);
  assert.match(promote, /group: orbiter-release-latest/);
  assert.match(promote, /node scripts\/promote-latest-release\.mjs "\$GITHUB_REF_NAME"/);
  const feed = readSource(new URL('../scripts/publish-updater-feed.mjs', import.meta.url));
  assert.match(feed, /--latest=false/);
  assert.doesNotMatch(feed, /--latest(?!=false)/);
  assert.equal(LATEST_RELEASE_PAGE, 'https://github.com/Anant/tekt.orbiter/releases/latest');
  assert.equal(UPDATE_ENDPOINT.includes('/releases/latest/'), false);
});

test('a published 0.3.0-dev.N build is monotonic and defaults to the Dev feed', () => {
  assert.equal(isPublishedDevVersion('0.3.0-dev.12'), true);
  assert.equal(isPublishedDevVersion('0.3.0-alpha.6.dev'), false);
  assert.equal(isDevVersion('0.3.0-dev.12'), true);
  assert.equal(updateChannel('0.3.0-dev.12'), 'dev');
  assert.ok(compareSemver('0.3.0-dev.10', '0.3.0-dev.9') > 0);
  assert.ok(compareSemver('0.3.0-dev.1', '0.3.0-alpha.6') > 0);
  assert.equal(publishedDevVersion('0.3.0-alpha.6.dev', 12), '0.3.0-dev.12');
  assert.equal(releaseChannel('', '0.3.0-dev.12'), 'dev');
  assert.equal(releaseChannel('', '0.3.0-alpha.6.dev'), 'stable');
  assert.equal(releaseChannel('', '0.3.0-alpha.6'), 'stable');
  assert.equal(releaseChannel('dev', '0.3.0-alpha.6'), 'dev');
  assert.equal(releaseChannel('stable', '0.3.0-dev.12'), 'stable');
  assert.equal(updateEndpoint('dev'), DEV_UPDATE_ENDPOINT);
  assert.equal(updateEndpoint('stable'), UPDATE_ENDPOINT);
  assert.equal(updaterFeedAction('0.3.0-dev.12', '0.3.0-alpha.6'), 'keep');
});

test('the rolling dev stamp writes 0.3.0-dev.N without touching a tag', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-stamp-'));
  mkdirSync(join(root, 'src-tauri'));
  copyFileSync(new URL('../package.json', import.meta.url), join(root, 'package.json'));
  copyFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), join(root, 'src-tauri', 'tauri.conf.json'));
  copyFileSync(new URL('../src-tauri/Cargo.toml', import.meta.url), join(root, 'src-tauri', 'Cargo.toml'));
  const script = fileURLToPath(new URL('../scripts/stamp-release-version.mjs', import.meta.url));
  execFileSync(process.execPath, [script, '--dev-channel', '42'], { cwd: root, stdio: 'pipe' });
  const stampedPkg = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
  const stampedTauri = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'));
  assert.equal(stampedPkg.version, '0.3.0-dev.42');
  assert.equal(stampedTauri.version, '0.3.0-dev.42');
  assert.equal(stampedTauri.bundle.windows.wix.version, '0.3.0.42');
  assert.equal(stampedTauri.plugins.updater.windows.installMode, 'quiet');
});

test('the dev updater feed never writes the stable updater release or Latest', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-feed-'));
  const manifest = join(root, 'latest.json');
  writeFileSync(manifest, `${JSON.stringify({ version: '0.3.0-dev.8' })}\n`);
  const calls = [];
  const action = publishDevUpdaterFeed({
    tag: DEV_RELEASE_TAG,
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
  assert.equal(calls.some(args => args.includes('updater') && !args.includes(DEV_FEED_TAG)), false);
  const create = calls.find(args => args[1] === 'create');
  assert.equal(create[2], DEV_FEED_TAG);
  assert.ok(create.includes('--prerelease'));
  assert.ok(create.includes('--latest=false'));
  assert.throws(() => publishDevUpdaterFeed({ tag: 'v0.3.0-alpha.6', manifestPath: manifest, gh() {} }), /dev-latest/);

  const workflow = readSource(new URL('../.github/workflows/dev-release.yml', import.meta.url));
  assert.match(workflow, /branches: \[dev\]/);
  assert.match(workflow, /cancel-in-progress: true/);
  assert.match(workflow, /--prerelease/);
  assert.match(workflow, /--latest=false/);
  assert.doesNotMatch(workflow, /^\s*(tagName|releaseId|GITHUB_TOKEN):/m);
  assert.match(workflow, /publish-dev-updater-feed\.mjs/);
  assert.match(workflow, /dev-release-gate\.mjs/);
  assert.match(workflow, /stage-dev-release-assets\.mjs/);
  assert.match(workflow, /prune-dev-release-assets\.mjs/);
  assert.match(workflow, /verify-windows-authenticode\.ps1 -RequireMsi:\$false/);
  assert.match(workflow, /--bundles nsis/);
  assert.doesNotMatch(workflow, /--bundles nsis,msi/);
  assert.match(workflow, /--bundles app,dmg/);
  assert.doesNotMatch(workflow, /publish-updater-feed\.mjs/);
  assert.doesNotMatch(workflow, /promote-latest-release/);
  assert.doesNotMatch(workflow, /gh release upload updater /);
  assert.match(workflow, /updater-dev\/latest\.json/);
  assert.match(workflow, /needs\.prepare\.outputs\.proceed == 'true'/);
  assert.match(workflow, /publish-macos:/);
  assert.doesNotMatch(workflow, /publish-macos:[\s\S]*?continue-on-error: true[\s\S]*?assets:/);
  assert.match(workflow, /dmg_uploaded:/);
  assert.match(workflow, /fragment_uploaded:/);
  assert.match(workflow, /dev-macos-artifacts\.mjs bundle/);
  assert.match(workflow, /dev-macos-artifacts\.mjs fragment/);
  assert.match(workflow, /needs: \[prepare, publish, publish-macos\]/);
  assert.match(workflow, /always\(\) && !cancelled\(\) && needs\.prepare\.outputs\.proceed == 'true' && needs\.publish\.result == 'success'/);
  assert.match(workflow, /macOS Apple Silicon was omitted from this Dev prerelease|without recording a DMG upload/);
  assert.doesNotMatch(workflow, /matrix:[\s\S]*macOS Apple Silicon[\s\S]*runs-on: \$\{\{ matrix\.os \}\}/);
  const pruneAt = workflow.indexOf('prune-dev-release-assets.mjs');
  const publishAt = workflow.indexOf('publish-dev-updater-feed.mjs');
  assert.ok(publishAt > 0 && pruneAt > publishAt, 'old assets are removed only after the feed is published');
  const fragment = readSource(new URL('../scripts/updater-fragment.mjs', import.meta.url));
  assert.match(fragment, /dev-latest/);
  const release = readSource(new URL('../.github/workflows/release.yml', import.meta.url));
  assert.match(release, /verify-windows-authenticode\.ps1$/m);
  assert.doesNotMatch(release, /RequireMsi/);
  assert.match(release, /macOS Apple Silicon/);
  assert.match(release, /macOS Intel/);
  assert.doesNotMatch(release, /publish-macos/);
  assert.doesNotMatch(release, /DEV_CORE_UPDATE_PLATFORMS/);
});

test('an older or equal dev stamp cannot replace the live feed', () => {
  assert.equal(devReleaseAction('0.3.0-dev.12', ''), 'publish');
  assert.equal(devReleaseAction('0.3.0-dev.12', '0.3.0-dev.11'), 'publish');
  assert.equal(devReleaseAction('0.3.0-dev.12', '0.3.0-dev.12'), 'skip');
  assert.equal(devReleaseAction('0.3.0-dev.11', '0.3.0-dev.12'), 'skip');
});

function installNoisyFakeGh(bin, { liveVersion = '0.3.0-dev.1', missing = false } = {}) {
  mkdirSync(bin, { recursive: true });
  const impl = join(bin, 'fake-gh.mjs');
  writeFileSync(impl, `import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
const args = process.argv.slice(2);
if (args[0] === 'release' && args[1] === 'view' && !args.includes('--json')) {
  if (process.env.FAKE_FEED_MISSING === '1') {
    process.stderr.write('release not found\\n');
    process.exit(1);
  }
  process.stdout.write('title:\\tOrbiter dev update manifest\\ntag:\\tupdater-dev\\n\\nStable address for Orbiter\\'s Dev-channel update check.\\n');
  process.exit(0);
}
if (args.includes('--json')) {
  process.stdout.write(JSON.stringify({ assets: [{ name: 'latest.json' }] }));
  process.exit(0);
}
if (args[0] === 'release' && args[1] === 'download') {
  const dir = args[args.indexOf('--dir') + 1];
  writeFileSync(join(dir, 'latest.json'), JSON.stringify({ version: process.env.FAKE_FEED_VERSION }));
  process.stdout.write('latest.json\\n');
  process.exit(0);
}
process.stderr.write('unexpected gh ' + args.join(' ') + '\\n');
process.exit(1);
`);
  return {
    ...process.env,
    ORBIT_DEV_RELEASE_GH: impl,
    FAKE_FEED_VERSION: liveVersion,
    FAKE_FEED_MISSING: missing ? '1' : '',
  };
}

function runDevReleaseGate(candidate, env) {
  const script = fileURLToPath(new URL('../scripts/dev-release-gate.mjs', import.meta.url));
  return spawnSync(process.execPath, [script, candidate], { encoding: 'utf8', env });
}

test('dev-release-gate stdout stays publish or skip even when gh writes to stdout', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-gate-'));
  const env = installNoisyFakeGh(join(root, 'bin'), { liveVersion: '0.3.0-dev.1' });

  const publish = runDevReleaseGate('0.3.0-dev.11', env);
  assert.equal(publish.status, 0, publish.stderr);
  assert.equal(publish.stdout, 'publish\n');
  assert.match(publish.stderr, /Publishing 0\.3\.0-dev\.11 over 0\.3\.0-dev\.1/);
  assert.match(publish.stderr, /updater-dev/);
  assert.match(publish.stderr, /latest\.json/);

  const skip = runDevReleaseGate('0.3.0-dev.1', env);
  assert.equal(skip.status, 0, skip.stderr);
  assert.equal(skip.stdout, 'skip\n');
  assert.match(skip.stderr, /Leaving dev-latest as it is/);

  const first = runDevReleaseGate('0.3.0-dev.11', installNoisyFakeGh(join(root, 'bin-missing'), { missing: true }));
  assert.equal(first.status, 0, first.stderr);
  assert.equal(first.stdout, 'publish\n');
  assert.match(first.stderr, /Publishing 0\.3\.0-dev\.11 as the first dev feed/);
});

test('the Dev prerelease workflow fails when the gate writes neither publish nor skip', () => {
  const workflow = readSource(new URL('../.github/workflows/dev-release.yml', import.meta.url));
  assert.match(workflow, /\[ "\$action" = "publish" \]/);
  assert.match(workflow, /\[ "\$action" = "skip" \]/);
  assert.match(workflow, /The Dev release gate wrote an unexpected action/);
  assert.match(workflow, /exit 1/);
  assert.doesNotMatch(workflow, /stdio: "inherit"/);
  assert.doesNotMatch(workflow, /stdio: 'inherit'/);
});

test('dev-latest Mac updater archives carry the version so a new upload cannot replace the live one', () => {
  const bytes = Buffer.from('untrusted comment: signature\nABC=\n');
  assert.equal(
    releaseAssetName('src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', 'Orbiter.app.tar.gz', '0.3.0-dev.12'),
    'Orbiter_0.3.0-dev.12_aarch64.app.tar.gz',
  );
  assert.equal(
    stagedDevAssetName('bundles/src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz', '0.3.0-dev.12'),
    'Orbiter_0.3.0-dev.12_aarch64.app.tar.gz',
  );
  const built = fragmentFromSignatures({
    version: '0.3.0-dev.12',
    tag: 'dev-latest',
    repo: 'Anant/tekt.orbiter',
    files: [
      { path: 'src-tauri/target/aarch64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', name: 'Orbiter.app.tar.gz', bytes },
      { path: 'src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Orbiter.app.tar.gz.sig', name: 'Orbiter.app.tar.gz', bytes },
    ],
  });
  assert.equal(built.platforms['darwin-aarch64'].url, 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_0.3.0-dev.12_aarch64.app.tar.gz');
  assert.equal(built.platforms['darwin-x86_64'].url, 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_0.3.0-dev.12_x64.app.tar.gz');
  assert.throws(() => assembleManifest([{
    version: '0.3.0-dev.12',
    platforms: {
      'linux-x86_64': { signature: 'c2ln', url: 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_0.3.0-dev.12_amd64.AppImage' },
      'windows-x86_64': { signature: 'c2ln', url: 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_0.3.0-dev.12_x64-setup.exe' },
      'darwin-aarch64': { signature: 'c2ln', url: 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_aarch64.app.tar.gz' },
      'darwin-x86_64': { signature: 'c2ln', url: 'https://github.com/Anant/tekt.orbiter/releases/download/dev-latest/Orbiter_0.3.0-dev.12_x64.app.tar.gz' },
    },
  }], { extensionVersion: '0.3.5', pubDate: '2026-12-21T00:00:00Z' }), /must carry 0\.3\.0-dev\.12/);
});

test('a missing updater-dev latest.json is restored, and a broken read is not treated as missing', () => {
  const root = mkdtempSync(join(tmpdir(), 'orbit-dev-restore-'));
  const manifest = join(root, 'latest.json');
  writeFileSync(manifest, `${JSON.stringify({ version: '0.3.0-dev.13' })}\n`);
  const missing = [];
  const restored = publishDevUpdaterFeed({
    tag: DEV_RELEASE_TAG,
    manifestPath: manifest,
    gh(args) {
      missing.push(args);
      if (args.includes('--json')) return JSON.stringify({ assets: [{ name: 'notes.txt' }] });
      return 0;
    },
  });
  assert.equal(restored, 'restore');
  assert.equal(missing.some(args => args[1] === 'upload' && args[2] === DEV_FEED_TAG), true);

  assert.throws(() => readDevFeedVersion({
    gh(args) {
      if (args[1] === 'view' && !args.includes('--json')) return 0;
      if (args.includes('--json')) return '{not json';
      return 0;
    },
  }), /not JSON/);

  assert.throws(() => readDevFeedVersion({
    gh() {
      throw Error('network down');
    },
  }), /network down/);

  assert.equal(readDevFeedVersion({
    gh(args) {
      if (args[1] === 'view' && !args.includes('--json')) {
        const error = new Error('not found');
        error.status = 1;
        throw error;
      }
      return 0;
    },
  }), '');
});

test('superseded dev assets stay until they are older than the previous published stamp', () => {
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_x64-setup.exe', { current: '0.3.0-dev.12', previous: '0.3.0-dev.11' }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.11_x64-setup.exe', { current: '0.3.0-dev.12', previous: '0.3.0-dev.11' }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.10_x64-setup.exe', { current: '0.3.0-dev.12', previous: '0.3.0-dev.11' }), 'delete');
  assert.equal(pruneDevAssetAction('Orbiter_aarch64.app.tar.gz', { current: '0.3.0-dev.12', previous: '0.3.0-dev.11' }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_aarch64.app.tar.gz', { current: '0.3.0-dev.12', previous: '0.3.0-dev.11' }), 'keep');
});

test('two partial Dev releases keep the last Apple Silicon installer set', () => {
  const assets = [
    'Orbiter_0.3.0-dev.12_aarch64.dmg',
    'Orbiter_0.3.0-dev.12_aarch64.app.tar.gz',
    'Orbiter_0.3.0-dev.12_aarch64.app.tar.gz.sig',
    'Orbiter_0.3.0-dev.12_amd64.AppImage',
    'Orbiter_0.3.0-dev.13_amd64.AppImage',
    'Orbiter_0.3.0-dev.13_x64-setup.exe',
    'Orbiter_0.3.0-dev.14_amd64.AppImage',
    'Orbiter_0.3.0-dev.14_x64-setup.exe',
  ];
  assert.equal(newestAppleSiliconVersion(assets), '0.3.0-dev.12');
  const newestMac = newestAppleSiliconVersion(assets);
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_aarch64.dmg', { current: '0.3.0-dev.14', previous: '0.3.0-dev.13', newestMac }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_aarch64.app.tar.gz', { current: '0.3.0-dev.14', previous: '0.3.0-dev.13', newestMac }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_aarch64.app.tar.gz.sig', { current: '0.3.0-dev.14', previous: '0.3.0-dev.13', newestMac }), 'keep');
  assert.equal(pruneDevAssetAction('Orbiter_0.3.0-dev.12_amd64.AppImage', { current: '0.3.0-dev.14', previous: '0.3.0-dev.13', newestMac }), 'delete');
  const deleted = [];
  pruneDevReleaseAssets({
    current: '0.3.0-dev.14',
    previous: '0.3.0-dev.13',
    assets,
    gh(args) { deleted.push(args[3]); },
  });
  assert.deepEqual(deleted, ['Orbiter_0.3.0-dev.12_amd64.AppImage']);
});

test('a Mac failure before or after the DMG upload does not block a Dev stamp', () => {
  assert.deepEqual(macBundleCheck({ uploaded: '', present: false }), {
    ok: true,
    include: false,
    message: 'macOS Apple Silicon was omitted from this Dev prerelease. Linux x64 and Windows x64 still publish.',
  });
  assert.equal(macBundleCheck({ uploaded: 'true', present: false }).ok, false);
  assert.equal(macBundleCheck({ uploaded: 'true', present: true }).include, true);
  assert.equal(macFragmentCheck({ uploaded: '', present: false }).ok, true);
  assert.equal(macFragmentCheck({ uploaded: 'true', present: false }).ok, false);
  assert.equal(macFragmentCheck({ uploaded: '', present: true }).include, true);
  const before = spawnSync(process.execPath, ['scripts/dev-macos-artifacts.mjs', 'bundle', '', 'no-such-bundles'], {
    cwd: fileURLToPath(new URL('..', import.meta.url)),
    encoding: 'utf8',
  });
  assert.equal(before.status, 0, before.stderr);
  assert.match(`${before.stdout}${before.stderr}`, /omitted from this Dev prerelease/);
});
