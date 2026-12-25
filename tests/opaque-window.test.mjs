import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { keepInside } from '../src/placement.mjs';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const conf = JSON.parse(read('../src-tauri/tauri.conf.json'));
const [main, settings] = ['main', 'settings'].map(label => conf.app.windows.find(item => item.label === label));
const css = ['../src/styles.css', '../src/voice-ui.css', '../src/first-run.css'].map(read).join('\n').replace(/\/\*[\s\S]*?\*\//g, '');
/** Every declaration block whose selector list holds exactly `selector`. */
const rules = selector => [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .filter(([, list]) => list.split(',').some(item => item.trim() === selector))
  .map(([, , body]) => body);

test('the main window is opaque, hidden at launch and never held above other windows', () => {
  assert.equal(main.transparent, false);
  assert.equal(main.backgroundColor, '#10171c');
  assert.equal(main.alwaysOnTop, false);
  assert.equal(main.visible, false);
  assert.equal(main.focus, false);
  assert.equal(main.resizable, true);
  // Raising is on top and straight back to whatever it was. A lone `true` would leave the window over
  // everything; only an open microphone holds it there (`held_on_top`, tested in main.rs).
  const rust = ['main', 'voice_host', 'settings_window'].map(name => read(`../src-tauri/src/${name}.rs`)).join('\n');
  const calls = [...rust.matchAll(/keep_on_top\(&?window, (\w+)\)/g)].map(match => match[1]);
  assert.deepEqual(calls, ['on', 'true', 'held']);
  assert.match(rust, /keep_on_top\(window, true\);\s*let _ = keep_on_top\(window, held\);/);
  // Tauri's own takes the keyboard on Windows, so it is reached only where it does not (#377).
  assert.equal(rust.match(/set_always_on_top\(/g).length, 1);
  assert.match(rust, /#\[cfg\(windows\)\]\s*return quiet\(window\)\?\.set_topmost\(on\);\s*#\[cfg\(not\(windows\)\)\]\s*window\.set_always_on_top\(on\)/);
  assert.doesNotMatch(read('../src/App.tsx'), /setAlwaysOnTop/);
});

test('Settings is its own ordinary window', () => {
  assert.deepEqual([settings.width, settings.height], [780, 560]);
  assert.equal(settings.visible, false);
  assert.equal(settings.resizable, true);
  assert.notEqual(settings.decorations, false);
  assert.equal(settings.parent, undefined, 'an owned window moves, hides and stacks with its owner');
  assert.ok(!settings.alwaysOnTop && !settings.transparent);
});

test('the panel, the pill and toasts are solid and square, and nothing blurs what is behind it', () => {
  assert.doesNotMatch(css, /backdrop-filter/);
  assert.match(read('../src/ui/tokens.css'), /--canvas: #10171c;\s*--panel: #182126;\s*--cyan: #9be6d5;/);
  assert.match(read('../src/ui/tokens.css'), /--border: #39484e;\s*--border-soft: #344148;/);
  for (const selector of ['.panel', '.pill', '.toast']) {
    const [base] = rules(selector);
    assert.match(base, /background:var\(--panel\)/, selector);
    assert.match(base, /border:1px solid var\(--border\)/, selector);
    assert.match(base, /border-radius:0/, selector);
  }
  // A later rule for the same surface must not hand the alpha or the corners back.
  for (const selector of ['.panel', '.native .panel', '.native.compact .panel', '.pill', '.app .companion .pill', '.toast', '.native .toast', '.desktop-settings > .toast']) {
    for (const body of rules(selector)) {
      assert.doesNotMatch(body, /background[^;]*(?:transparent|gradient|#[0-9a-f]{8}\b|rgba)/i, selector);
      assert.doesNotMatch(body, /border-radius:\s*[1-9]/, selector);
    }
  }
  assert.match(rules('.native')[0], /background:var\(--canvas\)/);
  assert.match(rules('body:has(.native)')[0], /background:var\(--canvas\)/);
});

test('the floating robot is opt-in, and a workspace saved before the choice existed has not opted in', async () => {
  const { sanitizeData, emptyData } = await import('../src/storage.ts');
  assert.equal(emptyData.settings.floatingRobot, false);
  assert.equal(sanitizeData({ items: [], settings: { robot: true } }).settings.floatingRobot, false);
  assert.equal(sanitizeData({ items: [], settings: { robot: true, floatingRobot: true } }).settings.floatingRobot, true);
});

test('the flat robot is drawn in the header and in the Voice view', () => {
  const app = read('../src/App.tsx');
  assert.match(app, /\{floating\?<div className="robot-stage"/);
  assert.match(app, /:<header className="rail-header"[^\n]*<RobotGlyph\/>/);
  assert.match(read('../src/VoiceDrawer.tsx'), /className="voice-path"><RobotGlyph/);
});

test('keepInside pulls a window back whole, and pins one that cannot fit to the top left', () => {
  const area = { left: 0, top: 30, right: 1920, bottom: 1040 };
  const size = { width: 620, height: 540 };
  assert.deepEqual(keepInside({ x: 200, y: 100, ...size, area }), { x: 200, y: 100 });
  // Where the small robot used to sit, low and to the right.
  assert.deepEqual(keepInside({ x: 1700, y: 900, ...size, area }), { x: 1300, y: 500 });
  assert.deepEqual(keepInside({ x: -80, y: -10, ...size, area }), { x: 0, y: 30 });
  assert.deepEqual(keepInside({ x: 50, y: 50, width: 620, height: 540, area: { left: 0, top: 0, right: 500, bottom: 400 } }), { x: 0, y: 0 });
});

test('the measures Rust judges the microphone indicator by are the ones the window draws', () => {
  const rust = read('../src-tauri/src/settings_window.rs');
  assert.match(rust, /const HEADER: f64 = 40\.;/);
  assert.match(rules('.rail-header')[0], /height:40px/);
  assert.match(rust, /const VOICE_ROW: f64 = 52\.;/);
  assert.match(read('../src/App.tsx'), /const rowHeight=drawer\.mode\?32:capturing\|\|drawer\.clarify\?52:0;/);
});
