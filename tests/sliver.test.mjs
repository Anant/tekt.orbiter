import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import test from 'node:test';
import { readSource } from './_source.mjs';

const conf = JSON.parse(readSource('src-tauri/tauri.conf.json'));
const [main, sliver] = ['main', 'sliver'].map(label => conf.app.windows.find(item => item.label === label));

test('the edge handle is a small opaque window of its own that cannot take the focus', () => {
  assert.equal(sliver.create, false, 'Rust builds it, and only where a window can stand on an edge');
  assert.deepEqual([sliver.decorations, sliver.transparent, sliver.shadow, sliver.visible], [false, false, false, false]);
  assert.deepEqual([sliver.focus, sliver.focusable, sliver.skipTaskbar, sliver.alwaysOnTop], [false, false, true, true]);
  // A resizable window this thin is all resize border on GTK, and Windows holds it to a minimum.
  assert.equal(sliver.resizable, false);
  assert.ok(sliver.minWidth <= 4 && sliver.minHeight <= 48);
  assert.equal(main.resizable, true);
});

test('the handle\'s page can hear where it stands and nothing else', () => {
  const capability = JSON.parse(readSource('src-tauri/capabilities/sliver.json'));
  assert.deepEqual(capability.windows, ['sliver']);
  assert.deepEqual(capability.permissions, ['core:event:allow-listen']);
  assert.ok(existsSync(new URL(`../${sliver.url}`, import.meta.url)));
  assert.match(readSource('vite.config.ts'), /input: \['index\.html', 'sliver\.html'\]/);
});

test('the handle is the rail\'s slate, border and accent, square, with the flat robot', () => {
  const css = readSource('src/sliver.css');
  for (const colour of ['#182126', '#39484e', '#9be6d5']) assert.ok(css.includes(colour), colour);
  assert.doesNotMatch(css, /radius|shadow|transparent|rgba/);
  assert.match(readSource('src/sliver.ts'), /import \{ ROBOT_GLYPH \} from '\.\.\/browser-extension\/rail\.js'/);
});

test('the handle is on until it is turned off, also in a workspace older than it', async () => {
  const { sanitizeData, emptyData } = await import('../src/storage.ts');
  assert.equal(emptyData.settings.edgeSliver, true);
  assert.equal(sanitizeData({ items: [], settings: {} }).settings.edgeSliver, true);
  assert.equal(sanitizeData({ items: [], settings: { edgeSliver: false } }).settings.edgeSliver, false);
});

test('Escape and the collapse button leave the handle, and X leaves nothing', () => {
  const app = readSource('src/App.tsx');
  assert.match(app, /aria-label="Collapse to the edge"[^>]*onClick=\{\(\)=>hideWindow\('collapse'\)\}/);
  assert.match(app, /aria-label="Hide Orbiter"[^>]*onClick=\{\(\)=>hideWindow\('hide'\)\}/);
  assert.match(app, /else hideWindow\('collapse'\);\};/);
  const rust = readSource('src-tauri/src/main.rs');
  assert.match(rust, /Summon::Hide => hide_companion\(app, Away::Collapse\)/);
  assert.match(rust, /"hide" => hide_companion\(app, Away::Hide\)/);
  // Whichever it is, the room the rail kept on the screen is given back.
  assert.match(rust, /fn hide_companion[\s\S]*?dock::put_away\(app\);\s*match away/);
});
