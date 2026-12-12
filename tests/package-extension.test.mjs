import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { auditSourceManifest, chromiumManifest, packageExtension } from '../scripts/package-extension.mjs';

const repo = fileURLToPath(new URL('..', import.meta.url));
const manifestPath = new URL('../browser-extension/manifest.json', import.meta.url);
const sourceManifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const sourceText = readFileSync(manifestPath, 'utf8');

function zipEntry(zip, name) {
  return execFileSync('unzip', ['-p', zip, name], { encoding: 'utf8' });
}

function zipList(zip) {
  return execFileSync('unzip', ['-Z1', zip], { encoding: 'utf8' });
}

function walk(dir, suffix, acc = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) walk(path, suffix, acc);
    else if (entry.name.endsWith(suffix)) acc.push(path);
  }
  return acc;
}

test('the source manifest stays Firefox-shaped and store-short', () => {
  auditSourceManifest(sourceManifest);
  assert.equal(sourceManifest.browser_specific_settings.gecko.id, 'orbit@anant.us');
  assert.deepEqual(sourceManifest.background.scripts, ['background.js']);
  assert.equal(sourceManifest.description.length <= 132, true);
  const widened = structuredClone(sourceManifest);
  widened.optional_host_permissions = [...widened.optional_host_permissions, '<all_urls>'];
  assert.throws(() => auditSourceManifest(widened), /<all_urls>/);
  const chrome = chromiumManifest(sourceManifest);
  assert.equal(chrome.browser_specific_settings, undefined);
  assert.equal(chrome.background.scripts, undefined);
  assert.equal(chrome.background.service_worker, 'background.js');
  assert.equal(chrome.name, 'Orbiter Link');
});

test('store zips drop Firefox keys and the Firefox zip keeps them', () => {
  const outDir = mkdtempSync(join(tmpdir(), 'orbiter-link-pkg-'));
  const before = readFileSync(manifestPath);
  const built = packageExtension({ root: repo, outDir });
  assert.equal(readFileSync(manifestPath).equals(before), true);
  assert.equal(built.version, sourceManifest.version);
  assert.match(built.firefoxZip, /Orbiter-Link-[\d.]+\.zip$/);
  assert.match(built.chromeZip, /orbiter-link-chrome-v[\d.]+\.zip$/);
  assert.match(built.edgeZip, /orbiter-link-edge-v[\d.]+\.zip$/);
  assert.equal(readFileSync(built.firefoxXpi).equals(readFileSync(built.firefoxZip)), true);
  assert.equal(readFileSync(built.edgeZip).equals(readFileSync(built.chromeZip)), true);

  const license = readFileSync(new URL('../LICENSE', import.meta.url), 'utf8');
  const notice = readFileSync(new URL('../NOTICE', import.meta.url), 'utf8');
  for (const zip of [built.firefoxZip, built.chromeZip, built.edgeZip]) {
    const listing = zipList(zip);
    assert.match(listing, /^manifest\.json$/m);
    assert.match(listing, /^LICENSE$/m);
    assert.match(listing, /^NOTICE$/m);
    assert.match(listing, /^icons\/128\.png$/m);
    assert.equal(listing.split('\n').some(line => line.startsWith('.')), false);
    assert.equal(zipEntry(zip, 'LICENSE'), license);
    assert.equal(zipEntry(zip, 'NOTICE'), notice);
  }

  const firefox = JSON.parse(zipEntry(built.firefoxZip, 'manifest.json'));
  assert.equal(zipEntry(built.firefoxZip, 'manifest.json'), sourceText);
  assert.equal(firefox.browser_specific_settings.gecko.id, 'orbit@anant.us');
  assert.deepEqual(firefox.background.scripts, ['background.js']);
  assert.equal(firefox.background.service_worker, 'background.js');

  for (const zip of [built.chromeZip, built.edgeZip]) {
    const manifest = JSON.parse(zipEntry(zip, 'manifest.json'));
    assert.equal(Object.hasOwn(manifest, 'browser_specific_settings'), false);
    assert.equal(Object.hasOwn(manifest.background, 'scripts'), false);
    assert.equal(manifest.background.service_worker, 'background.js');
    assert.equal(manifest.background.type, 'module');
    assert.equal(manifest.name, 'Orbiter Link');
  }
});

test('docs and the release workflow do not say Orbit Link', () => {
  const endpoints = readFileSync(new URL('../.knowledge/provider.web.endpoints.md', import.meta.url), 'utf8');
  assert.equal(endpoints.includes('Orbit Link'), false);
  assert.match(endpoints, /Orbiter Link counts queued rows/);
  const bare = /\bOrbit\b/;
  const files = [
    ...walk(join(repo, 'docs'), '.md'),
    ...walk(join(repo, '.github'), '.yml'),
    join(repo, '.knowledge', 'provider.web.endpoints.md'),
  ];
  for (const file of files) {
    const text = readFileSync(file, 'utf8');
    assert.equal(text.includes('Orbit Link'), false, file);
    assert.equal(bare.test(text), false, file);
  }
  const release = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  assert.match(release, /node scripts\/package-extension\.mjs/);
  assert.match(release, /orbiter-link-chrome-v\$version\.zip/);
  assert.match(release, /orbiter-link-edge-v\$version\.zip/);
  assert.match(release, /Orbiter-Link-\$version\.zip/);
  assert.match(release, /Orbiter-Link-\$version\.xpi/);
});
