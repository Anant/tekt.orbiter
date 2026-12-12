import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { SETTINGS_GROW, nextSettingsMemory, pairBadge, rebaseSettingsMemory, resizeAffordance, settingsFrame } from '../src/companion-affordance.mjs';
import { WINDOW_MIN, footprint } from '../src/footprint.mjs';

const open = { width: 330, height: 430 };
const mins = { minWidth: WINDOW_MIN.width, minHeight: WINDOW_MIN.height };

test('the resize grip sits on the outer corner, and a closed window has none', () => {
  assert.equal(resizeAffordance({ expanded: false, above: false }), null);
  assert.equal(resizeAffordance({ expanded: false, above: true }), null);
  assert.deepEqual(resizeAffordance({ expanded: true, above: false }), { corner: 'south-east', direction: 'SouthEast' });
  assert.deepEqual(resizeAffordance({ expanded: true, above: true }), { corner: 'north-west', direction: 'NorthWest' });
});

test('Pair shows only once the desktop app knows Orbiter Link is unpaired', () => {
  assert.equal(pairBadge({ native: true, serviceKnown: false, paired: [] }), null);
  assert.equal(pairBadge({ native: false, serviceKnown: true, paired: [] }), null);
  assert.equal(pairBadge({ native: true, serviceKnown: true, paired: [{ label: 'Chrome' }] }), null);
  assert.deepEqual(pairBadge({ native: true, serviceKnown: true, paired: [] }), { label: 'Pair', section: 'connect' });
  assert.deepEqual(pairBadge({ native: true, serviceKnown: true, paired: null }), { label: 'Pair', section: 'connect' });
});

test('Settings grows from the remembered size once, and closes back to it', () => {
  const grown = settingsFrame({ active: true, open, remembered: open, workWidth: 1536, workHeight: 824, ...mins });
  assert.equal(grown.width, open.width + SETTINGS_GROW.width);
  assert.equal(grown.height, open.height + SETTINGS_GROW.height);
  const again = settingsFrame({ active: true, open, remembered: open, workWidth: 1536, workHeight: 824, ...mins });
  assert.deepEqual({ width: again.width, height: again.height }, { width: grown.width, height: grown.height });
  const back = settingsFrame({ active: false, open, remembered: { width: 360, height: 500 }, ...mins });
  assert.deepEqual({ width: back.width, height: back.height }, { width: 360, height: 500 });
});

test('Settings growth stays inside the work area and never under the window minimum', () => {
  const screens = [
    { workWidth: 3200, workHeight: 2400 },
    { workWidth: 1920, workHeight: 1040 },
    { workWidth: 1536, workHeight: 824 },
    { workWidth: 1280, workHeight: 680 },
  ];
  for (const screen of screens) {
    const fit = footprint(screen);
    const frame = settingsFrame({
      active: true, open: fit.open, remembered: fit.open,
      workWidth: screen.workWidth, workHeight: screen.workHeight, ...mins,
    });
    assert.ok(frame.width >= WINDOW_MIN.width && frame.height >= WINDOW_MIN.height, `${screen.workWidth}`);
    assert.ok(frame.width >= fit.open.width && frame.height >= fit.open.height, `${screen.workWidth} shrank`);
    assert.ok(frame.width <= Math.max(fit.open.width, screen.workWidth - 24), `${screen.workWidth} wide`);
    assert.ok(frame.height <= Math.max(fit.open.height, screen.workHeight - 24), `${screen.workWidth} tall`);
  }
  const capped = settingsFrame({
    active: true, open: { width: 400, height: 600 }, remembered: { width: 400, height: 600 },
    workWidth: 420, workHeight: 620, ...mins,
  });
  assert.equal(capped.width, 400);
  assert.equal(capped.height, 600);
  const lifted = settingsFrame({
    active: true, open: { width: 100, height: 100 }, remembered: { width: 100, height: 100 },
    workWidth: 0, workHeight: 0, ...mins, grow: { width: 10, height: 10 },
  });
  assert.ok(lifted.width >= WINDOW_MIN.width && lifted.height >= WINDOW_MIN.height);
});

test('opening Settings from the closed robot does not restore the closed size', () => {
  const entered = nextSettingsMemory({
    expanded: true, settings: true, wasExpanded: false, wasSettings: false,
    memory: null, applied: { width: 318, height: 180 }, open,
  });
  assert.deepEqual(entered.memory, open);
  assert.equal(entered.restore, null);
  const fromOpen = nextSettingsMemory({
    expanded: true, settings: true, wasExpanded: true, wasSettings: false,
    memory: null, applied: { width: 360, height: 470 }, open,
  });
  assert.deepEqual(fromOpen.memory, { width: 360, height: 470 });
  const stay = nextSettingsMemory({
    expanded: true, settings: true, wasExpanded: true, wasSettings: true,
    memory: fromOpen.memory, applied: { width: 408, height: 566 }, open,
  });
  assert.deepEqual(stay.memory, fromOpen.memory);
  const left = nextSettingsMemory({
    expanded: true, settings: false, wasExpanded: true, wasSettings: true,
    memory: stay.memory, applied: { width: 408, height: 566 }, open,
  });
  assert.equal(left.memory, null);
  assert.deepEqual(left.restore, { width: 360, height: 470 });
  const collapsed = nextSettingsMemory({
    expanded: false, settings: false, wasExpanded: true, wasSettings: true,
    memory: { width: 360, height: 470 }, applied: { width: 408, height: 566 }, open,
  });
  assert.equal(collapsed.memory, null);
  assert.equal(collapsed.restore, null);
});

test('a robot toggle while Settings is open follows the footprint unless the size was already changed', () => {
  const previous = { width: 510, height: 820 };
  const next = { width: 510, height: 719 };
  assert.deepEqual(rebaseSettingsMemory(previous, previous, next), next);
  assert.deepEqual(rebaseSettingsMemory({ width: 540, height: 860 }, previous, next), { width: 540, height: 860 });
});

test('the open panel lists saved work before the apps, and the grip and Pair badge are wired', () => {
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const rows = app.lastIndexOf('className="results"');
  const apps = app.indexOf('className="apps-section"');
  const filters = app.indexOf('className="filters"');
  assert.ok(rows > 0 && apps > rows && filters > apps);
  assert.equal(app.includes('aria-label="Resize companion"'), true);
  assert.equal(app.includes('startResizeDragging(grip.direction).catch'), true);
  assert.equal(app.includes('The window refused the drag.'), true);
  assert.equal(app.includes('Pair Orbiter Link'), true);
  assert.equal(app.includes('openPairing'), true);
  const caps = readFileSync(new URL('../src-tauri/capabilities/default.json', import.meta.url), 'utf8');
  assert.equal(caps.includes('core:window:allow-start-resize-dragging'), true);
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.equal(/panel-body:has\(\.apps-section\)\{[^}]*overflow:\s*hidden/.test(css), false);
  assert.equal(css.includes('min-height:80px'), false);
});
