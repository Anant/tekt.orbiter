import { build } from 'vite';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { readSource } from './_source.mjs';
import { tmpdir } from 'node:os';
import { join, posix } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import { auditSourceManifest, chromiumManifest, firefoxManifest, packageExtension } from '../scripts/package-extension.mjs';
import { readZip, writeZip } from '../scripts/zip-store.mjs';

const repo = fileURLToPath(new URL('..', import.meta.url));
const manifestPath = new URL('../browser-extension/manifest.json', import.meta.url);
const sourceManifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
const sourceText = readFileSync(manifestPath, 'utf8');

function zipFiles(zip) {
  return readZip(readFileSync(zip));
}

function zipText(zip, name) {
  const data = zipFiles(zip).get(name);
  assert.ok(data, `${name} is missing from ${zip}`);
  return data.toString('utf8');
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
  assert.equal(chrome.sidebar_action, undefined);
  assert.equal(chrome.side_panel.default_path, 'panel.html');
  assert.equal(chrome.chrome_url_overrides.newtab, 'search.html');
  const firefox = firefoxManifest(sourceManifest);
  assert.equal(firefox.side_panel, undefined);
  assert.equal(firefox.permissions.includes('sidePanel'), false);
  assert.equal(firefox.sidebar_action.default_panel, 'panel.html');
  assert.equal(firefox.chrome_url_overrides.newtab, 'search.html');
});

test('packaging refuses a manifest that lost the docked panel or the popup behind it', () => {
  const without = change => {
    const manifest = structuredClone(sourceManifest);
    change(manifest);
    return () => auditSourceManifest(manifest);
  };
  assert.throws(without(m => { delete m.side_panel; }), /side_panel/);
  assert.throws(without(m => { delete m.sidebar_action; }), /sidebar_action/);
  assert.throws(without(m => { delete m.sidebar_action.open_at_install; }), /open_at_install/);
  assert.throws(without(m => { m.permissions = ['activeTab', 'alarms', 'scripting', 'storage']; }), /sidePanel/);
  assert.throws(without(m => { delete m.action.default_popup; }), /default_popup/);
  assert.throws(without(m => { delete m.commands; }), /_execute_action/);
  assert.throws(without(m => { delete m.chrome_url_overrides; }), /chrome_url_overrides/);
});

test('a deflated zip round-trips names, text, and bytes', () => {
  const png = readFileSync(new URL('../browser-extension/icons/16.png', import.meta.url));
  const archive = writeZip([
    { name: 'manifest.json', data: '{"name":"Orbiter Link"}\n' },
    { name: 'icons/16.png', data: png },
  ]);
  const files = readZip(archive);
  assert.deepEqual([...files.keys()], ['manifest.json', 'icons/16.png']);
  assert.equal(files.get('manifest.json').toString('utf8'), '{"name":"Orbiter Link"}\n');
  assert.equal(files.get('icons/16.png').equals(png), true);
  assert.throws(() => writeZip([{ name: '../secret', data: 'no' }]), /relative path/);
});

test('store zips drop Firefox keys and the Firefox zip keeps them', async () => {
  const outDir = mkdtempSync(join(tmpdir(), 'orbiter-link-pkg-'));
  const extensionDir = join(outDir, 'unpacked');
  await build({
    configFile: join(repo, 'vite.extension.config.ts'),
    build: { outDir: extensionDir },
    logLevel: 'error',
  });
  const keeper = join(outDir, 'Orbiter_0.3.0_amd64.tar.gz');
  writeFileSync(keeper, 'installer-bytes');
  const before = readFileSync(manifestPath);
  const built = packageExtension({ root: repo, outDir, extensionDir });
  assert.equal(readFileSync(keeper, 'utf8'), 'installer-bytes');
  writeFileSync(built.firefoxZip, 'stale-archive');
  packageExtension({ root: repo, outDir, extensionDir });
  assert.equal(readFileSync(keeper, 'utf8'), 'installer-bytes');
  assert.equal(zipFiles(built.firefoxZip).has('manifest.json'), true);
  assert.equal(readFileSync(manifestPath).equals(before), true);
  assert.equal(built.version, sourceManifest.version);
  assert.match(built.firefoxZip, /Orbiter-Link-[\d.]+\.zip$/);
  assert.match(built.chromeZip, /orbiter-link-chrome-v[\d.]+\.zip$/);
  assert.match(built.edgeZip, /orbiter-link-edge-v[\d.]+\.zip$/);
  // The .xpi is the zip with the Firefox manifest. Nothing else may differ.
  const [zipped, addon] = [zipFiles(built.firefoxZip), zipFiles(built.firefoxXpi)];
  assert.deepEqual([...addon.keys()], [...zipped.keys()]);
  for (const [name, bytes] of addon) assert.equal(bytes.equals(zipped.get(name)), name !== 'manifest.json', name);
  assert.deepEqual(JSON.parse(zipText(built.firefoxXpi, 'manifest.json')), firefoxManifest(sourceManifest));
  assert.equal(readFileSync(built.edgeZip).equals(readFileSync(built.chromeZip)), true);

  const license = readFileSync(new URL('../LICENSE', import.meta.url), 'utf8');
  const notice = readFileSync(new URL('../NOTICE', import.meta.url), 'utf8');
  for (const zip of [built.firefoxZip, built.chromeZip, built.edgeZip]) {
    const names = [...zipFiles(zip).keys()];
    const files = zipFiles(zip);
    assert.ok(!files.has('popup.js'));
    const visited = new Set();
    function checkModule(name) {
      if (visited.has(name)) return;
      visited.add(name);
      const source = readFileSync(join(repo, 'browser-extension', name));
      assert.deepEqual(files.get(name), source, name);
      for (const [, specifier] of source.toString().matchAll(/from ['"](\.[^'"]+\.js)['"]/g)) {
        checkModule(posix.join(posix.dirname(name), specifier));
      }
    }
    checkModule('background.js');
    for (const page of ['popup.html', 'panel.html']) {
      assert.match(files.get(page).toString(), /src="\.\/assets\/popup-.*\.js"/, page);
    }
    for (const [name, bytes] of files) {
      if (name.endsWith('.html')) {
        assert.doesNotMatch(bytes.toString(), /https?:\/\/|<script\b(?![^>]*\bsrc=)|\son\w+=/i);
        for (const [, ref] of bytes.toString().matchAll(/(?:href|src)="\.\/([^"]+)"/g)) assert.ok(files.has(ref), ref);
      }
      if (name.endsWith('.css')) assert.doesNotMatch(bytes.toString(), /https?:\/\/|@import/i);
      if (name.endsWith('.js')) assert.doesNotMatch(bytes.toString(), /\beval\s*\(|new Function\s*\(/);
    }
    for (const font of ['dm-sans', 'manrope']) {
      const path = names.find(name => name.startsWith('assets/' + font) && name.endsWith('.woff2'));
      assert.equal(files.get(path)?.toString('ascii', 0, 4), 'wOF2');
      assert.ok(names.some(name => name.endsWith('.css') && files.get(name).toString().includes(path.slice(7))));
    }
    assert.equal(names.includes('manifest.json'), true);
    assert.equal(names.includes('LICENSE'), true);
    assert.equal(names.includes('NOTICE'), true);
    assert.equal(names.includes('THIRD_PARTY_LICENSES/freefall-MIT.txt'), true);
    assert.equal(names.includes('icons/128.png'), true);
    assert.equal(names.some(name => name.startsWith('.')), false);
    assert.equal(zipText(zip, 'LICENSE'), license);
    assert.equal(zipText(zip, 'NOTICE'), notice);
  }

  const firefox = JSON.parse(zipText(built.firefoxZip, 'manifest.json'));
  assert.equal(zipText(built.firefoxZip, 'manifest.json'), sourceText);
  assert.equal(firefox.browser_specific_settings.gecko.id, 'orbit@anant.us');
  assert.deepEqual(firefox.background.scripts, ['background.js']);
  assert.equal(firefox.background.service_worker, 'background.js');
  assert.equal(firefox.chrome_url_overrides.newtab, 'search.html');
  assert.ok(firefox.optional_host_permissions.includes('https://m365.cloud.microsoft/*'));

  // Firefox MV3 does not support world: 'MAIN' in scripting.executeScript (#171).
  const background = readSource(new URL('../browser-extension/background.js', import.meta.url));
  assert.equal(/world\s*:\s*['"]MAIN['"]/.test(background), false);

  for (const zip of [built.chromeZip, built.edgeZip]) {
    const manifest = JSON.parse(zipText(zip, 'manifest.json'));
    assert.equal(Object.hasOwn(manifest, 'browser_specific_settings'), false);
    assert.equal(Object.hasOwn(manifest.background, 'scripts'), false);
    assert.equal(manifest.background.service_worker, 'background.js');
    assert.equal(manifest.background.type, 'module');
    assert.equal(manifest.name, 'Orbiter Link');
    assert.equal(Object.hasOwn(manifest, 'sidebar_action'), false);
    assert.equal(manifest.side_panel.default_path, 'panel.html');
    assert.equal(manifest.chrome_url_overrides.newtab, 'search.html');
  }
});

test('docs and the release workflow do not say Orbit Link', () => {
  const endpoints = readSource(new URL('../.knowledge/provider.web.endpoints.md', import.meta.url));
  assert.equal(endpoints.includes('Orbit Link'), false);
  assert.match(endpoints, /Orbiter Link counts queued rows/);
  const bare = /\bOrbit\b/;
  const files = [
    ...walk(join(repo, 'docs'), '.md'),
    ...walk(join(repo, '.github'), '.yml'),
    join(repo, '.knowledge', 'provider.web.endpoints.md'),
  ];
  for (const file of files) {
    const text = readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
    assert.equal(text.includes('Orbit Link'), false, file);
    assert.equal(bare.test(text), false, file);
  }
  const release = readSource(new URL('../.github/workflows/release.yml', import.meta.url));
  assert.match(release, /node scripts\/package-extension\.mjs/);
  assert.match(release, /orbiter-link-chrome-v\$version\.zip/);
  assert.match(release, /orbiter-link-edge-v\$version\.zip/);
  assert.match(release, /Orbiter-Link-\$version\.zip/);
  assert.match(release, /Orbiter-Link-\$version\.xpi/);
});
