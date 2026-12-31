// Builds the Orbiter Link archives for a release.
//
// Orbiter-Link-<version>.zip keeps the source manifest, which every browser loads unpacked.
// It names the docked panel twice: side_panel for Chrome and Edge, sidebar_action for Firefox.
// The .xpi is the Firefox copy, without side_panel and the sidePanel permission. The store zips
// are the Chromium copy, without sidebar_action, browser_specific_settings and
// background.scripts, which Chrome and Edge reject. The two store zips are the same bytes:
// Edge has no separate tree. Nothing here is uploaded to a store.
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { writeZip } from './zip-store.mjs';

export const DESCRIPTION_LIMIT = 132;
/** The docked panel, under whichever name the browser has for it. */
export const PANEL_PAGE = 'panel.html';
export const HOST_PERMISSIONS = [
  'http://127.0.0.1/*',
  'https://claude.ai/*',
  'https://chatgpt.com/*',
  'https://grok.com/*',
  'wss://grok.com/*',
  'https://gemini.google.com/*',
  'https://copilot.microsoft.com/*',
  'https://copilot.com/*',
  'https://m365.cloud.microsoft/*',
];

/**
 * What leaves the browser, in Firefox's words. The desktop app counts as outside the browser, so
 * `none` would be false. Each one has its reason in docs/store/orbiter-link.md.
 */
export const DATA_COLLECTION = ['browsingActivity', 'personallyIdentifyingInfo', 'searchTerms', 'websiteContent'];
/** The first Firefox that shows the declaration at install. An older one would skip the question. */
export const FIREFOX_MIN_VERSION = 140;

function repoRoot() {
  return join(dirname(fileURLToPath(import.meta.url)), '..');
}

export function extensionAssetNames(version) {
  if (!/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?$/.test(String(version))) {
    throw Error(`Extension version "${version}" cannot be used in a package name.`);
  }
  return {
    firefoxZip: `Orbiter-Link-${version}.zip`,
    firefoxXpi: `Orbiter-Link-${version}.xpi`,
    chromeZip: `orbiter-link-chrome-v${version}.zip`,
    edgeZip: `orbiter-link-edge-v${version}.zip`,
  };
}

/** The source manifest, before any store zip strips Firefox keys. */
export function auditSourceManifest(manifest) {
  if (manifest?.name !== 'Orbiter Link') {
    throw Error(`Extension name is "${manifest?.name ?? ''}", not Orbiter Link.`);
  }
  const description = String(manifest?.description ?? '');
  if (!description || description.length > DESCRIPTION_LIMIT) {
    throw Error(`Extension description is ${description.length} characters. Chrome Web Store allows ${DESCRIPTION_LIMIT}.`);
  }
  const permissions = Array.isArray(manifest.permissions) ? [...manifest.permissions].sort() : [];
  if (permissions.join(',') !== 'activeTab,alarms,scripting,sidePanel,storage') {
    throw Error(`Extension permissions are ${permissions.join(',') || 'missing'}. Expected activeTab, alarms, scripting, sidePanel, storage.`);
  }
  const hosts = Array.isArray(manifest.optional_host_permissions) ? manifest.optional_host_permissions : [];
  const expected = new Set(HOST_PERMISSIONS);
  const actual = new Set(hosts);
  if (hosts.length !== actual.size) throw Error('A host permission is listed twice.');
  for (const host of actual) {
    if (!expected.has(host)) {
      throw Error(`Unexpected host permission ${host}. A store package cannot gain a host without a written justification.`);
    }
  }
  for (const host of expected) {
    if (!actual.has(host)) throw Error(`Missing host permission ${host}.`);
  }
  if (manifest.browser_specific_settings?.gecko?.id !== 'orbit@anant.us') {
    throw Error('Firefox id is not orbit@anant.us.');
  }
  const { required = [], optional = [] } = manifest.browser_specific_settings.gecko.data_collection_permissions ?? {};
  if ([...required].sort().join(',') !== DATA_COLLECTION.join(',') || optional.length) {
    throw Error(`Firefox data_collection_permissions are ${[...required, ...optional].join(', ') || 'missing'}. Expected required ${DATA_COLLECTION.join(', ')}. The privacy policy and docs/store/orbiter-link.md change with them.`);
  }
  const minimum = manifest.browser_specific_settings.gecko.strict_min_version;
  if (!(Number.parseInt(minimum, 10) >= FIREFOX_MIN_VERSION)) {
    throw Error(`Firefox strict_min_version is ${minimum ?? 'missing'}. Data consent at install needs ${FIREFOX_MIN_VERSION}.`);
  }
  if (manifest.background?.service_worker !== 'background.js') {
    throw Error('background.service_worker is not background.js.');
  }
  const scripts = manifest.background?.scripts;
  if (!Array.isArray(scripts) || scripts.length !== 1 || scripts[0] !== 'background.js') {
    throw Error('Firefox background.scripts is not [background.js].');
  }
  if (manifest.background?.type !== 'module') throw Error('background.type is not module.');
  for (const size of ['16', '32', '48', '128']) {
    if (manifest.icons?.[size] !== `icons/${size}.png`) throw Error(`Icon ${size} is not icons/${size}.png.`);
  }
  if (manifest.side_panel?.default_path !== PANEL_PAGE) throw Error(`side_panel.default_path is not ${PANEL_PAGE}.`);
  if (manifest.sidebar_action?.default_panel !== PANEL_PAGE) throw Error(`sidebar_action.default_panel is not ${PANEL_PAGE}.`);
  // Firefox opens a new sidebar by itself unless it is told not to.
  if (manifest.sidebar_action.open_at_install !== false) throw Error('sidebar_action.open_at_install is not false.');
  if (manifest.action?.default_popup !== 'popup.html') {
    throw Error('action.default_popup is not popup.html, so a browser without a side panel has no window.');
  }
  if (!manifest.commands?._execute_action?.suggested_key?.default) throw Error('The toolbar shortcut (_execute_action) is missing.');
  if (manifest.manifest_version !== 3 || manifest.update_url) {
    throw Error('The extension is not a Manifest V3 package without an update_url.');
  }
  if (manifest.chrome_url_overrides?.newtab !== 'search.html') {
    throw Error('chrome_url_overrides.newtab is not search.html. Orbiter Link replaces the browser new tab.');
  }
  if (manifest.externally_connectable) {
    throw Error('Orbiter Link must not declare externally_connectable. The new tab is this add-on.');
  }
}

/** Firefox package. The sidebar stays and Chromium's panel goes: Firefox warns about a permission it does not know. */
export function firefoxManifest(manifest) {
  const next = structuredClone(manifest);
  delete next.side_panel;
  next.permissions = next.permissions.filter(permission => permission !== 'sidePanel');
  if (next.sidebar_action?.default_panel !== PANEL_PAGE || !next.browser_specific_settings?.gecko?.id) {
    throw Error('Firefox manifest lost sidebar_action or its gecko id.');
  }
  if (next.chrome_url_overrides?.newtab !== 'search.html') {
    throw Error('Firefox manifest lost chrome_url_overrides.newtab.');
  }
  return next;
}

/** Chrome and Edge package. Drops Firefox-only keys and leaves the service worker. */
export function chromiumManifest(manifest) {
  const next = structuredClone(manifest);
  delete next.browser_specific_settings;
  delete next.sidebar_action;
  if (next.background) delete next.background.scripts;
  if (next.browser_specific_settings || next.background?.scripts || next.background?.service_worker !== 'background.js') {
    throw Error('Chromium manifest still has Firefox keys, or it lost background.service_worker.');
  }
  if (next.side_panel?.default_path !== PANEL_PAGE || !next.permissions?.includes('sidePanel')) {
    throw Error('Chromium manifest lost side_panel or the sidePanel permission.');
  }
  if (next.chrome_url_overrides?.newtab !== 'search.html') {
    throw Error('Chromium manifest lost chrome_url_overrides.newtab.');
  }
  return next;
}

function requireFile(path, label) {
  if (!existsSync(path)) throw Error(`${label} is missing (${path}).`);
}

function extensionEntries(extensionDir, manifestText) {
  const entries = [];
  function walk(dir, prefix) {
    const listing = readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name < b.name ? -1 : a.name > b.name ? 1 : 0);
    for (const entry of listing) {
      if (entry.name.startsWith('.')) continue;
      const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
      const full = join(dir, entry.name);
      if (entry.isDirectory()) walk(full, rel);
      else if (rel === 'manifest.json') entries.push({ name: rel, data: Buffer.from(manifestText, 'utf8') });
      else entries.push({ name: rel, data: readFileSync(full) });
    }
  }
  walk(extensionDir, '');
  if (!entries.some(entry => entry.name === 'manifest.json')) {
    throw Error('build-extension/manifest.json was not packaged.');
  }
  return entries;
}

function licenseEntries(root) {
  const dir = join(root, 'THIRD_PARTY_LICENSES');
  if (!existsSync(dir)) throw Error('THIRD_PARTY_LICENSES is missing.');
  const entries = [];
  for (const name of readdirSync(dir).sort()) {
    if (name.startsWith('.')) continue;
    entries.push({ name: `THIRD_PARTY_LICENSES/${name}`, data: readFileSync(join(dir, name)) });
  }
  if (!entries.length) throw Error('THIRD_PARTY_LICENSES is empty.');
  return entries;
}

function archiveEntries(extensionDir, root, manifestText) {
  return [
    ...extensionEntries(extensionDir, manifestText),
    { name: 'LICENSE', data: readFileSync(join(root, 'LICENSE')) },
    { name: 'NOTICE', data: readFileSync(join(root, 'NOTICE')) },
    ...licenseEntries(root),
  ];
}

function writeArchive(path, entries) {
  writeFileSync(path, writeZip(entries));
  if (!existsSync(path)) throw Error(`The archive was not written (${path}).`);
}

export function packageExtension({ root = repoRoot(), outDir, extensionDir = join(root, 'build-extension') } = {}) {
  if (!outDir) throw Error('Pass an output directory for the Orbiter Link packages.');
  const manifestPath = join(extensionDir, 'manifest.json');
  requireFile(join(extensionDir, 'popup.html'), 'Built popup (run pnpm build:extension)');
  requireFile(join(extensionDir, PANEL_PAGE), 'Built side panel (run pnpm build:extension)');
  requireFile(join(extensionDir, 'search.html'), 'Built search page (run pnpm build:extension)');
  requireFile(join(extensionDir, 'theme.css'), 'Built theme (run pnpm build:extension)');
  const manifestText = readFileSync(manifestPath, 'utf8');
  const manifest = JSON.parse(manifestText);
  auditSourceManifest(manifest);
  for (const size of ['16', '32', '48', '128']) requireFile(join(extensionDir, 'icons', `${size}.png`), `Icon ${size}`);
  requireFile(join(root, 'LICENSE'), 'LICENSE');
  requireFile(join(root, 'NOTICE'), 'NOTICE');
  requireFile(join(root, 'THIRD_PARTY_LICENSES'), 'THIRD_PARTY_LICENSES');
  const names = extensionAssetNames(manifest.version);
  mkdirSync(outDir, { recursive: true });
  const firefoxZip = join(outDir, names.firefoxZip);
  const firefoxXpi = join(outDir, names.firefoxXpi);
  const chromeZip = join(outDir, names.chromeZip);
  const edgeZip = join(outDir, names.edgeZip);
  // Only these four. A shared release directory also holds installers.
  for (const file of [firefoxZip, firefoxXpi, chromeZip, edgeZip]) rmSync(file, { force: true });
  const text = value => `${JSON.stringify(value, null, 2)}\n`;
  writeArchive(firefoxZip, archiveEntries(extensionDir, root, manifestText));
  writeArchive(firefoxXpi, archiveEntries(extensionDir, root, text(firefoxManifest(manifest))));
  writeArchive(chromeZip, archiveEntries(extensionDir, root, text(chromiumManifest(manifest))));
  copyFileSync(chromeZip, edgeZip);
  if (readFileSync(manifestPath, 'utf8') !== manifestText) {
    throw Error('Packaging rewrote build-extension/manifest.json.');
  }
  return {
    version: manifest.version,
    outDir,
    firefoxZip,
    firefoxXpi,
    chromeZip,
    edgeZip,
  };
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const outDir = resolve(process.argv[2] || join(repoRoot(), 'dist-extension'));
  const built = packageExtension({ outDir });
  for (const file of [built.firefoxZip, built.firefoxXpi, built.chromeZip, built.edgeZip]) console.log(file);
}
