import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { COMPACT_WIDTH, LAYOUTS, SHORT_HEIGHT, WINDOW_MIN, footprint, layoutOf } from '../src/footprint.mjs';
import { anchorOf, place } from '../src/placement.mjs';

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
  assert.deepEqual(fit.open, { width: 510, height: 820 });
  assert.deepEqual(fit.collapsed, { width: 354, height: 270 });
  assert.equal(fit.stage, 185);
});

test('a 1080p screen at 100% uses the compact layout', () => {
  const fit = footprint(screens.fullHd);
  assert.equal(fit.layout, 'compact');
  assert.ok(fit.open.width < COMPACT_WIDTH);
  assert.deepEqual(fit.collapsed, { width: 318, height: 205 });
  assert.equal(fit.stage, 126);
});

test('short work areas get the smallest robot, and the open window stays at its floor', () => {
  for (const name of ['fullHdAt125', 'laptop', 'low']) {
    const fit = footprint(screens[name]);
    assert.equal(fit.layout, 'tiny', name);
    assert.equal(fit.stage, 100, name);
    assert.equal(fit.open.width, 330, name);
    assert.ok(fit.open.height <= 460, name);
    assert.deepEqual(fit.collapsed, { width: 318, height: 180 }, name);
  }
  // 1366x768 and 1280x720 were most of the screen at the old 20% before #4; now the open window is
  // the 330x430 floor, and the robot is under a quarter of it instead of nearly a third.
  const low = footprint(screens.low);
  assert.deepEqual(low.open, { width: 330, height: 430 });
  assert.ok(low.stage / low.open.height < 0.25);
});

test('the tiny layout only applies to a narrow open window on a short work area', () => {
  assert.equal(layoutOf(510, 700), 'normal');
  assert.equal(layoutOf(330, SHORT_HEIGHT - 1), 'tiny');
  assert.equal(layoutOf(330, SHORT_HEIGHT), 'compact');
  assert.equal(layoutOf(330, 0), 'compact');
});

test('no monitor keeps the design size', () => {
  const fit = footprint({ workWidth: 0, workHeight: 0 });
  assert.equal(fit.layout, 'normal');
  assert.deepEqual(fit.open, { width: 510, height: 820 });
});

test('with the robot off the stage gives its height back, never below the window floor', () => {
  for (const screen of Object.values(screens)) {
    const on = footprint({ ...screen, robot: true });
    const off = footprint({ ...screen, robot: false });
    assert.equal(off.stage, 84);
    assert.equal(on.open.height - off.open.height, on.stage - off.stage);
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
