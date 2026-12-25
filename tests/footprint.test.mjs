import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { COMPACT_WIDTH, LAYOUTS, SHORT_HEIGHT, WINDOW_MIN, footprint, keptClosed, layoutOf, monitorFootprint, restoreAt, windowFor } from '../src/footprint.mjs';
import { anchorOf, place } from '../src/placement.mjs';
import { screenKey } from "../src/settings-frame.mjs";

// Logical work areas: the screen less the taskbar, Dock or panel.
const screens = {
  big: { workWidth: 3200, workHeight: 2400 },
  qhd: { workWidth: 2560, workHeight: 1400 },
  fullHd: { workWidth: 1920, workHeight: 1040 },
  fullHdAt125: { workWidth: 1536, workHeight: 824 },
  laptop: { workWidth: 1366, workHeight: 728 },
  low: { workWidth: 1280, workHeight: 680 },
};

test('a large screen keeps the design size open, and the closed window is only as wide as the pill', () => {
  const fit = footprint(screens.big);
  assert.equal(fit.layout, 'normal');
  assert.deepEqual(fit.open, { width: 620, height: 540 });
  assert.deepEqual(fit.collapsed, { width: 354, height: 270 });
  assert.equal(fit.stage, 185);
});

test('the open target fits laptops through 4K and clamps each axis independently', () => {
  for (const screen of Object.values(screens)) {
    assert.deepEqual(footprint(screen).open, {width:620,height:540});
  }
  assert.deepEqual(footprint({workWidth:600,workHeight:510}).open,{width:552,height:430});
  assert.deepEqual(footprint({workWidth:1000,workHeight:500}).open,{width:620,height:420});
});

test('the tiny layout only applies to a narrow open window on a short work area', () => {
  assert.equal(layoutOf(510, 700), 'normal');
  assert.equal(layoutOf(330, SHORT_HEIGHT - 1), 'tiny');
  assert.equal(layoutOf(330, SHORT_HEIGHT), 'compact');
  assert.equal(layoutOf(330, 0), 'compact');
});

// Devin Review on #357: the layout came from the monitor, before the remembered size was read.
const desk = { name: 'desk', position: { x: 0, y: 0 }, scaleFactor: 1, workArea: { size: { width: 1440, height: 860 } } };
const remembered = (open, monitor = desk) => monitorFootprint(monitor, true, {
  getItem: key => open && key === screenKey(monitor, 'open') ? JSON.stringify(open) : null,
});

test('a remembered open size picks the layout, on a screen that would otherwise use the normal one', () => {
  assert.equal(remembered(null).layout, 'normal');
  const fit = remembered({ width: 330, height: 430 });
  assert.deepEqual(fit.open, { width: 330, height: 430 });
  assert.equal(fit.layout, 'tiny');
  assert.equal(fit.stage, LAYOUTS.tiny.stage);
  assert.equal(fit.pillHalf, LAYOUTS.tiny.pillHalf);
  // Short is enough on its own; tall and wide is not constrained; narrow and tall is compact.
  assert.equal(remembered({ width: 620, height: 430 }).layout, 'tiny');
  assert.equal(remembered({ width: 510, height: 760 }).layout, 'normal');
  assert.equal(remembered({ width: 620, height: 539.6 }).layout, 'normal');
  const tall = { ...desk, workArea: { size: { width: 1920, height: 1040 } } };
  assert.equal(remembered({ width: 330, height: 700 }, tall).layout, 'compact');
});

test('a window resized to the floor reopens and closes around the same robot', () => {
  const fit = remembered({ width: 330, height: 430 });
  assert.deepEqual(fit.collapsed, remembered(null).collapsed);
  const area = { left: 0, top: 0, right: 1440, bottom: 860 };
  for (const y of [100, 550]) {
    const at = { pad: 8, stage: fit.stage, area, reach: 66, preferAbove: true };
    const robot = { cx: 700, top: y };
    const closed = place({ ...at, anchor: robot, ...fit.collapsed, expanded: false });
    const opened = place({ ...at, anchor: anchorOf({ ...closed, width: fit.collapsed.width, stage: fit.stage, pad: 8 }), ...fit.open, expanded: true });
    assert.equal(opened.height, 430);
    assert.deepEqual(anchorOf({ ...opened, width: fit.open.width, stage: fit.stage, pad: 8 }), robot);
  }
});

test('no monitor keeps the design size', () => {
  const fit = footprint({ workWidth: 0, workHeight: 0 });
  assert.equal(fit.layout, 'normal');
  assert.deepEqual(fit.open, { width: 620, height: 540 });
});

test('with the robot off the stage gives its height back, never below the window floor', () => {
  for (const screen of Object.values(screens)) {
    const on = footprint({ ...screen, robot: true });
    const off = footprint({ ...screen, robot: false });
    assert.equal(off.stage, 84);
    assert.deepEqual(on.open, off.open);
    assert.ok(off.collapsed.height >= WINDOW_MIN.height);
    assert.ok(off.open.height >= WINDOW_MIN.height);
  }
});

test('every size is one the window will accept, and the closed window holds the pill and the robot', () => {
  for (const [name, screen] of Object.entries(screens)) {
    for (const robot of [true, false]) {
      const fit = footprint({ ...screen, robot });
      const spec = LAYOUTS[fit.layout];
      for (const size of [fit.open, fit.collapsed]) {
        // A request under minWidth/minHeight is refused and a pass that waits for it never settles.
        assert.ok(size.width >= WINDOW_MIN.width && size.height >= WINDOW_MIN.height, `${name} ${robot}`);
        assert.ok(Number.isInteger(size.width) && Number.isInteger(size.height), `${name} ${robot}`);
      }
      assert.ok(fit.collapsed.width <= fit.open.width, name);
      assert.ok(fit.collapsed.width >= 2 * (spec.pillHalf + spec.padX), name);
      assert.ok(fit.collapsed.height >= fit.stage, name);
      assert.ok(fit.open.width <= screen.workWidth && fit.open.height <= screen.workHeight, name);
    }
  }
});

test('opening into a wider window and closing back keeps the robot where it was', () => {
  const fit = footprint(screens.big);
  const area = { left: 0, top: 0, right: 3200, bottom: 2400 };
  const common = { stage: fit.stage, pad: 8, area, reach: 69 };
  const closed = { x: 1000, y: 600, width: fit.collapsed.width, height: fit.collapsed.height };
  const robot = anchorOf({ ...closed, stage: fit.stage, pad: 8 });
  const opened = place({ ...common, anchor: robot, width: fit.open.width, height: fit.open.height, expanded: true });
  assert.deepEqual(anchorOf({ ...opened, width: fit.open.width, height: fit.open.height, stage: fit.stage, pad: 8 }), robot);
  const back = place({ ...common, anchor: robot, width: fit.collapsed.width, height: fit.collapsed.height, expanded: false });
  assert.equal(back.x, 1000);
  assert.equal(back.y, 600);
});

test('the stage heights in styles.css match the layouts', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  const height = selector => {
    const at = css.indexOf(`${selector}{height:`);
    assert.ok(at >= 0, `${selector} has no height in styles.css`);
    return Number(css.slice(at + selector.length).match(/^\{height:(\d+)px/)[1]);
  };
  assert.equal(height('.native .robot-stage'), LAYOUTS.normal.stage);
  assert.equal(height('.native.compact .robot-stage'), LAYOUTS.compact.stage);
  assert.equal(height('.native.tiny .robot-stage'), LAYOUTS.tiny.stage);
});

// Cross-screen moves (Devin Review on #148).
const tinyArea = { left: 2560, top: 0, right: 2560 + 1536, bottom: 824 };
const compactArea = { left: 0, top: 0, right: 1920, bottom: 1040 };
const pad = 8;

test('windowFor puts the robot back where anchorOf read it, panel below or above', () => {
  for (const above of [false, true]) {
    const layout = { width: 386, height: 621, stage: 126, shift: -14, above, pad };
    const at = windowFor({ cx: 700, top: 300 }, layout);
    assert.deepEqual(anchorOf({ ...at, ...layout }), { cx: 700, top: 300 });
  }
});

test('a remembered corner on a shorter screen is read at that screen\'s closed size, and the next sizing pass lands on it', () => {
  const big = footprint({ workWidth: 2560, workHeight: 1400 });
  const tiny = footprint({ workWidth: 500, workHeight: 824 });
  assert.notEqual(big.layout, tiny.layout);
  const saved = { x: 3000, y: 300 };
  const current = { width: big.collapsed.width, height: big.collapsed.height, stage: big.stage, shift: 0, above: false };
  const to = restoreAt({ saved, fit: tiny, current, pad });
  // Moving the 354-wide window straight to the corner would have put the robot 18 points right.
  assert.equal(to.x, saved.x - (big.collapsed.width - tiny.collapsed.width) / 2);
  // What the sizing pass then does on the tiny screen: read the robot as drawn, place it at that size.
  const robot = anchorOf({ ...to, ...current, pad });
  const pass = place({ anchor: robot, pad, width: tiny.collapsed.width, height: tiny.collapsed.height, stage: tiny.stage, expanded: false, area: tinyArea, reach: 40, keep: 30 });
  assert.deepEqual({ x: pass.x, y: pass.y }, saved);
});

test('a remembered corner is where the closed window ends up, from any window and however often', () => {
  const fits = [footprint({ workWidth: 2560, workHeight: 1400 }), footprint({ workWidth: 500, workHeight: 824 })];
  const area = { left: 0, top: 30, right: 1536, bottom: 824 };
  for (const fit of fits) for (const from of fits) for (const above of [true, false]) for (const y of [24, 30, 60, 200, 500]) {
    const at = JSON.stringify({ layout: fit.layout, from: from.layout, above, y });
    let saved = { x: 420, y }, current = { ...from.collapsed, stage: from.stage, shift: 0, above };
    for (let launch = 0; launch < 3; launch += 1) {
      const to = restoreAt({ saved, fit, current, pad, top: area.top });
      const pass = place({ anchor: anchorOf({ ...to, ...current, pad }), pad, ...fit.collapsed, stage: fit.stage, expanded: false, preferAbove: true, area, reach: 40 });
      assert.deepEqual({ x: pass.x, y: pass.y }, { x: 420, y }, at);
      saved = { x: pass.x, y: pass.y }; current = { ...fit.collapsed, stage: fit.stage, shift: 0, above: pass.above };
    }
  }
});

test('a remembered corner on the same screen size is left alone', () => {
  const big = footprint({ workWidth: 2560, workHeight: 1400 });
  const current = { width: big.collapsed.width, height: big.collapsed.height, stage: big.stage, shift: 0, above: false };
  assert.deepEqual(restoreAt({ saved: { x: 400, y: 200 }, fit: big, current, pad }), { x: 400, y: 200 });
});

test('moving an open panel that sits above the robot to a tiny screen remembers the robot it draws', () => {
  const compact = footprint({ workWidth: 500, workHeight: 1040 });
  const tiny = footprint({ workWidth: 500, workHeight: 824 });
  assert.equal(compact.stage - tiny.stage, 26);
  // The open compact window, panel above, just moved by the shortcut onto the tiny screen.
  const win = { x: 3000, y: 150, width: compact.open.width, height: compact.open.height };
  const drawnRobot = anchorOf({ ...win, stage: compact.stage, above: true, pad });
  const kept = keptClosed({ window: win, drawn: compact.stage, above: true, fit: tiny, area: tinyArea, pad, reach: 40, keep: 30 });
  // The remembered closed window holds the robot where it is drawn, not 26 points lower.
  const keptRobot = anchorOf({ x: kept.x, y: kept.y, width: tiny.collapsed.width, height: tiny.collapsed.height, stage: tiny.stage, shift: kept.shift, above: kept.above, pad });
  assert.deepEqual(keptRobot, drawnRobot);
  const wrong = anchorOf({ ...win, stage: tiny.stage, above: true, pad });
  assert.equal(wrong.top - drawnRobot.top, 26);
});

test('a closed window moved to another layout is remembered at the new closed size around the same robot', () => {
  const big = footprint({ workWidth: 2560, workHeight: 1400 });
  const compact = footprint({ workWidth: 500, workHeight: 1040 });
  const win = { x: 600, y: 400, width: big.collapsed.width, height: big.collapsed.height };
  const kept = keptClosed({ window: win, drawn: big.stage, fit: compact, area: compactArea, pad, reach: 50, keep: 38 });
  assert.equal(kept.x + compact.collapsed.width / 2 + kept.shift, win.x + big.collapsed.width / 2);
  assert.equal(kept.y + pad, win.y + pad);
});

test('keptClosed clamps the drawn robot inside the work area on all four corners and edges', () => {
  const areas = [
    ['full screen', { left: 0, top: 0, right: 1920, bottom: 1080 }],
    ['bottom taskbar', { left: 0, top: 0, right: 1920, bottom: 1040 }],
    ['top and left bars', { left: 48, top: 32, right: 1920, bottom: 1080 }],
    ['left monitor', { left: -1280, top: 0, right: 0, bottom: 1024 }],
    ['scaled HiDPI', { left: 0, top: 0, right: 1366 / 1.5, bottom: (768 - 60) / 1.5 }],
  ];
  for (const [name, area] of areas) {
    const fit = footprint({ workWidth: area.right - area.left, workHeight: area.bottom - area.top });
    const reach = fit.layout === 'normal' ? 115 : fit.layout === 'compact' ? 83 : 66;
    const midX = (area.left + area.right) / 2 - fit.collapsed.width / 2;
    const midY = (area.top + area.bottom) / 2 - fit.collapsed.height / 2;
    const positions = [
      ['top-left', area.left - 200, area.top - 200, false],
      ['top-right', area.right + 200, area.top - 200, false],
      ['bottom-left', area.left - 200, area.bottom + 200, true],
      ['bottom-right', area.right + 200, area.bottom + 200, true],
      ['left edge', area.left - 200, midY, null],
      ['right edge', area.right + 200, midY, null],
      ['top edge', midX, area.top - 200, false],
      ['bottom edge', midX, area.bottom + 200, true],
    ];
    for (const [spot, x, y, expectAbove] of positions) {
      const kept = keptClosed({
        window: { x, y, width: fit.collapsed.width, height: fit.collapsed.height },
        drawn: fit.stage, fit, area, pad, reach,
      });
      const drawn = anchorOf({ ...kept, width: fit.collapsed.width, stage: fit.stage, pad });
      const label = `${name} ${spot}`;
      assert.equal(kept.shift, 0, label);
      assert.ok(drawn.cx - reach >= area.left, `${label} left`);
      assert.ok(drawn.cx + reach <= area.right, `${label} right`);
      assert.ok(drawn.top >= area.top, `${label} top`);
      assert.ok(drawn.top + fit.stage <= area.bottom, `${label} bottom`);
      if (expectAbove !== null) assert.equal(kept.above, expectAbove, label);
    }
  }
});

test('restore preserves the resized closed corner on the destination display', () => {
  const monitor = { name: 'right', position: { x: 1920, y: 0 }, scaleFactor: 2,
    workArea: { size: { width: 3840, height: 2080 } } };
  const storage = { getItem: key => key === screenKey(monitor, 'collapsed')
    ? JSON.stringify({ width: 510, height: 300 }) : null };
  const fit = monitorFootprint(monitor, true, storage);
  const initial = monitorFootprint({ ...monitor, name: 'left' }, true, storage);
  const saved = { x: 1100, y: 400 };
  const current = { ...initial.collapsed, stage: initial.stage };
  const start = restoreAt({ saved, fit, current, pad: 8 });
  assert.deepEqual(start, { x: 1178, y: 400 });
  const anchor = anchorOf({ ...start, ...current, pad: 8 });
  assert.deepEqual(windowFor(anchor, { ...fit.collapsed, stage: fit.stage, pad: 8 }), saved);
});
