import test from 'node:test';
import assert from 'node:assert/strict';
import { anchorOf, fittedOpenSize, pillPlace, place, placePill, placeTarget, positionFits, restorePhysical, restorePosition } from '../src/placement.mjs';

const area = { left: 0, top: 0, right: 1280, bottom: 680 };
const open = { width: 330, height: 529, stage: 126, expanded: true, reach: 83 };
const closed = { ...open, height: 205, expanded: false };
const at = (cx, top) => ({ cx, top });

test('opens below when there is room, leaving the robot where it was', () => {
  assert.deepEqual(place({ ...open, anchor: at(640, 100), area }), { x: 475, y: 100, above: false, shift: 0, height: 529 });
});

test('opens above near the bottom edge, with the robot still in place', () => {
  const p = place({ ...open, anchor: at(640, 500), area });
  assert.equal(p.above, true);
  assert.equal(p.y + 529 - 126, 500);
  assert.deepEqual(anchorOf({ ...p, width: 330, height: 529, stage: 126 }), at(640, 500));
});

test('collapsing after opening above puts the window back on the robot', () => {
  const opened = place({ ...open, anchor: at(640, 500), area });
  const anchor = anchorOf({ ...opened, width: 330, height: 529, stage: 126 });
  assert.deepEqual(place({ ...closed, anchor, area }), { x: 475, y: 421, above: true, shift: 0, height: 205 });
});

test('where neither side fits, the panel shrinks to the larger side and the robot stays put', () => {
  // macOS, 1600x1200 with the menu bar and Dock excluded; the robot dragged to the middle.
  const mac = { left: 0, top: 30, right: 1600, bottom: 1115 };
  const p = place({ width: 465, height: 747, minHeight: 430, stage: 185, expanded: true, reach: 70, anchor: at(796, 484), area: mac });
  assert.equal(p.above, true);
  assert.equal(p.height, 639);
  assert.equal(p.y + p.height - 185, 484);
});

test('the panel never shrinks below its minimum; then the robot gives way', () => {
  const p = place({ ...open, minHeight: 430, anchor: at(640, 250), area: { ...area, bottom: 600 } });
  assert.equal(p.height, 430);
  assert.ok(p.y >= 0 && p.y + 430 <= 600);
});

test('closed near the Dock, the pill moves above the robot and the robot is not pushed up', () => {
  const mac = { left: 0, top: 30, right: 1600, bottom: 1115 };
  const p = place({ width: 465, height: 270, stage: 185, expanded: false, reach: 70, anchor: at(792, 925), area: mac });
  assert.equal(p.above, true);
  assert.equal(p.y + 270 - 185, 925);
});

test('closed with room below, the pill stays under the robot', () => {
  const p = place({ ...closed, anchor: at(640, 300), area });
  assert.equal(p.above, false);
  assert.equal(p.y, 300);
});

test('closed, the robot can sit closer to a side edge than the window is wide', () => {
  const p = place({ ...closed, anchor: at(1180, 100), area });
  assert.equal(p.x + 165 + p.shift, 1180);
  assert.equal(p.shift, 0);
  assert.ok(p.x + 330 > 1280, 'transparent margin past the edge');
  const clamped = place({ ...closed, anchor: at(1250, 100), area });
  assert.equal(clamped.x + 165 + clamped.shift, 1280 - closed.reach);
  assert.equal(clamped.shift, 0);
});

test('near the left edge the window stays on screen and the robot slides toward the edge', () => {
  const p = place({ ...open, anchor: at(100, 100), area });
  assert.equal(p.x, 0);
  assert.equal(p.x + 165 + p.shift, 100);
});

test('in the bottom-right corner the panel opens up and to the left', () => {
  const p = place({ ...open, anchor: at(1150, 500), area });
  assert.equal(p.above, true);
  assert.equal(p.x, 1280 - 330);
  assert.ok(p.shift > 0, 'robot sits right of the window centre');
  assert.equal(p.x + 165 + p.shift, 1150);
});

test('the robot never slides past the window edge', () => {
  const p = place({ ...open, anchor: at(10, 100), area });
  assert.equal(p.shift, -(165 - 83));
});

test('a monitor left of the primary, with negative coordinates', () => {
  const left = { left: -1280, top: 0, right: 0, bottom: 1024 };
  assert.deepEqual(place({ ...open, anchor: at(-640, 100), area: left }), { x: -805, y: 100, above: false, shift: 0, height: 529 });
  const edge = place({ ...open, anchor: at(-20, 100), area: left });
  assert.equal(edge.x, -330);
});

test('a work area that starts below a top bar is respected', () => {
  const p = place({ ...open, anchor: at(640, 10), area: { ...area, top: 32 } });
  assert.equal(p.y, 32);
});

test('the window padding is counted, so flipping the pill does not move the robot', () => {
  const mac = { left: 0, top: 30, right: 1600, bottom: 1160 };
  const anchor = anchorOf({ x: 551, y: 976, width: 480, height: 270, stage: 185, pad: 8 });
  const p = place({ width: 480, height: 270, stage: 185, expanded: false, reach: 70, pad: 8, anchor, area: mac });
  assert.equal(p.above, true);
  assert.equal(anchorOf({ ...p, width: 480, stage: 185, pad: 8 }).top, Math.min(anchor.top, 1160 - 185));
});

// The robot is dropped where the user let go of it. These cover the vertical rule only; the sides
// have always let it hang past the screen edge, and `closed near the Dock` above covers the flip.
const screen = { left: 0, top: 0, right: 2560, bottom: 1360 };
const robot = { width: 510, height: 270, stage: 185, expanded: false, reach: 69, pad: 8, keep: 56 };
const topOf = (p) => anchorOf({ ...p, width: robot.width, stage: robot.stage, pad: robot.pad }).top;

test('a robot dropped over the taskbar stays over the taskbar', () => {
  // 1250 puts the robot's feet 75px below the work area. The old rule capped it at 1175 and sprang
  // it back; nothing about the drop is ambiguous, so it should stay.
  const p = place({ ...robot, anchor: at(2255, 1250), area: screen });
  assert.equal(topOf(p), 1250);
});

test('a robot dropped past the bottom keeps a grabbable slice on screen', () => {
  const p = place({ ...robot, anchor: at(2255, 1400), area: screen });
  assert.equal(topOf(p), 1360 - 56, 'the top 56px of the stage stay inside the work area');
});

test('a robot dropped above the top edge keeps the same slice', () => {
  const p = place({ ...robot, anchor: at(2255, -300), area: screen });
  assert.equal(topOf(p), -(185 - 56), 'the bottom 56px of the stage stay inside the work area');
});

test('the whole stage still has to fit when no slice is named', () => {
  const p = place({ ...robot, keep: undefined, anchor: at(2255, 1250), area: screen });
  assert.equal(topOf(p), 1360 - 185);
});

test('closed drag clamp keeps the drawn robot inside the work area on all four corners and edges', () => {
  const pad = 8;
  const spec = { width: 318, height: 205, stage: 126, expanded: false, reach: 83, pad };
  const areas = [
    ['full screen', { left: 0, top: 0, right: 1920, bottom: 1080 }],
    ['bottom taskbar', { left: 0, top: 0, right: 1920, bottom: 1040 }],
    ['top panel', { left: 0, top: 32, right: 1920, bottom: 1080 }],
    ['left dock', { left: 48, top: 0, right: 1920, bottom: 1080 }],
    ['right dock', { left: 0, top: 0, right: 1872, bottom: 1080 }],
    ['left monitor', { left: -1280, top: 0, right: 0, bottom: 1024 }],
    ['scaled HiDPI', { left: 0, top: 0, right: 1366 / 1.75, bottom: (768 - 70) / 1.75 }],
  ];
  for (const [name, work] of areas) {
    const midX = (work.left + work.right) / 2;
    const midY = (work.top + work.bottom) / 2;
    const drags = [
      ['top-left corner', at(work.left - 120, work.top - 120), false],
      ['top-right corner', at(work.right + 120, work.top - 120), false],
      ['bottom-left corner', at(work.left - 120, work.bottom + 120), true],
      ['bottom-right corner', at(work.right + 120, work.bottom + 120), true],
      ['left edge', at(work.left - 120, midY), null],
      ['right edge', at(work.right + 120, midY), null],
      ['top edge', at(midX, work.top - 120), false],
      ['bottom edge', at(midX, work.bottom + 120), true],
    ];
    for (const [spot, anchor, expectAbove] of drags) {
      const p = place({ ...spec, anchor, area: work });
      const drawn = anchorOf({ ...p, width: spec.width, stage: spec.stage, pad });
      const label = `${name} ${spot}`;
      assert.equal(p.shift, 0, label);
      assert.ok(drawn.cx - spec.reach >= work.left, `${label} left ${drawn.cx - spec.reach} < ${work.left}`);
      assert.ok(drawn.cx + spec.reach <= work.right, `${label} right ${drawn.cx + spec.reach} > ${work.right}`);
      assert.ok(drawn.top >= work.top, `${label} top ${drawn.top} < ${work.top}`);
      assert.ok(drawn.top + spec.stage <= work.bottom, `${label} bottom ${drawn.top + spec.stage} > ${work.bottom}`);
      if (expectAbove !== null) assert.equal(p.above, expectAbove, label);
    }
  }
});

const desk = { left: 0, top: 0, right: 1920, bottom: 1080 };
const side = { left: 1920, top: 0, right: 3200, bottom: 1080 };

test('a remembered position that still fits is used as it was', () => {
  const back = restorePosition({ saved: { x: 40, y: 80 }, monitors: [desk], pointer: { x: 10, y: 10 }, width: 330, height: 180 });
  assert.deepEqual(back, { x: 40, y: 80, centred: false });
  assert.equal(positionFits([desk], 40, 80, 330, 180), true);
});

const design = { designWidth: 510, designHeight: 820, footprint: 0.12, minWidth: 330, minHeight: 430 };

test('a work area that cannot hold the floor rectangle uses both floors', () => {
  const fitted = fittedOpenSize({ ...design, workWidth: 1440, workHeight: 768 });
  assert.deepEqual(fitted, { width: 330, height: 430 });
  assert.deepEqual(fittedOpenSize({ ...design, workWidth: 0, workHeight: 0 }), { width: 510, height: 820 });
});

test('a low work area stays at the window floor and inside the screen', () => {
  const fitted = fittedOpenSize({ ...design, workWidth: 1280, workHeight: 680 });
  assert.deepEqual(fitted, { width: 330, height: 430 });
  assert.ok(fitted.width <= 1280 - 24);
  assert.ok(fitted.height <= 680);
  assert.ok(fitted.width * fitted.height > 1280 * 680 * design.footprint);
});

test('a mid-sized work area gives the spare area back after one side hits its floor', () => {
  const fitted = fittedOpenSize({ ...design, workWidth: 1440, workHeight: 860 });
  assert.deepEqual(fitted, { width: 330, height: 450 });
  assert.ok(fitted.height > design.minHeight);
  assert.ok(fitted.width * fitted.height <= 1440 * 860 * design.footprint);
  const tall = fittedOpenSize({ designWidth: 800, designHeight: 400, footprint: 0.12, minWidth: 200, minHeight: 300, workWidth: 1000, workHeight: 900 });
  assert.deepEqual(tall, { width: 360, height: 300 });
  assert.ok(tall.width > 200);
  assert.ok(tall.width * tall.height <= 1000 * 900 * 0.12);
});

test('a 1080p work area is smaller than the design size', () => {
  const fitted = fittedOpenSize({ ...design, workWidth: 1920, workHeight: 1080 });
  assert.deepEqual(fitted, { width: 393, height: 633 });
  assert.ok(fitted.width < 510 && fitted.height < 820);
});

test('a large work area keeps the design size', () => {
  assert.deepEqual(fittedOpenSize({ ...design, workWidth: 3200, workHeight: 2400 }), { width: 510, height: 820 });
});

const pill = { width: 330, height: 270 };
// The pill's center inside a collapsed window: padding, the robot, then half the pill.
const anchor = { x: 165, y: 215 };

test('an unknown place id falls back to under the cursor, and a known one is kept', () => {
  assert.equal(pillPlace(undefined), 'cursor');
  assert.equal(pillPlace('beside'), 'cursor');
  assert.equal(pillPlace('bottom-right'), 'bottom-right');
});

test('the pill centers on the cursor and stays inside the work area', () => {
  const monitors = [{
    scale: 1,
    bounds: { x: 0, y: 0, width: 1920, height: 1080 },
    work: { x: 0, y: 0, width: 1920, height: 1040 },
  }];
  const open = placePill({ place: 'cursor', monitors, pointer: { x: 800, y: 500 }, window: pill, anchor });
  assert.equal(open.x, 800 - 165);
  assert.equal(open.y, 500 - 215);
  assert.equal(open.logicalX, open.x);
  assert.equal(open.place, 'cursor');
  // Cursor in the taskbar, past the work area: the window's bottom sits on the work area, not under the bar.
  const low = placePill({ place: 'cursor', monitors, pointer: { x: 1900, y: 1070 }, window: pill, anchor });
  assert.equal(low.x, 1920 - 330);
  assert.equal(low.y, 1040 - 270);
  assert.equal(low.x + anchor.x <= 1920 && low.y + 270 <= 1040, true);
  // Cursor in the corner of the work area pulls the window flush to that corner.
  const corner = placePill({ place: 'cursor', monitors, pointer: { x: 2, y: 2 }, window: pill, anchor });
  assert.deepEqual({ x: corner.x, y: corner.y }, { x: 0, y: 0 });
});

test('center puts the window in the middle of the work area, not the full screen', () => {
  // Menu bar takes the top 25px. Centering on the full bounds would sit 12px higher.
  const monitors = [{
    scale: 1,
    bounds: { x: 0, y: 0, width: 1440, height: 900 },
    work: { x: 0, y: 25, width: 1440, height: 875 },
  }];
  const at = placePill({ place: 'center', monitors, pointer: { x: 10, y: 10 }, window: pill, anchor });
  assert.equal(at.x, Math.round((1440 - 330) / 2));
  assert.equal(at.y, Math.round(25 + (875 - 270) / 2));
  assert.ok(at.y > Math.round((900 - 270) / 2));
});

test('each corner keeps a margin inside the work area', () => {
  const monitors = [{
    scale: 1,
    bounds: { x: 0, y: 0, width: 1920, height: 1080 },
    work: { x: 0, y: 40, width: 1920, height: 1000 },
  }];
  const margin = 16;
  const at = (place) => placePill({ place, monitors, pointer: { x: 100, y: 100 }, window: pill, anchor, margin });
  assert.deepEqual({ x: at('top-left').x, y: at('top-left').y }, { x: margin, y: 40 + margin });
  assert.deepEqual({ x: at('top-right').x, y: at('top-right').y }, { x: 1920 - 330 - margin, y: 40 + margin });
  assert.deepEqual({ x: at('bottom-left').x, y: at('bottom-left').y }, { x: margin, y: 40 + 1000 - 270 - margin });
  assert.deepEqual({ x: at('bottom-right').x, y: at('bottom-right').y }, { x: 1920 - 330 - margin, y: 40 + 1000 - 270 - margin });
  for (const place of ['top-left', 'top-right', 'bottom-left', 'bottom-right']) {
    const next = at(place);
    assert.ok(next.y >= 40 && next.y + 270 <= 1040, place);
    assert.ok(next.x >= 0 && next.x + 330 <= 1920, place);
  }
});

test('a window that cannot honour the margin still stays inside the work area', () => {
  const monitors = [{ scale: 1, work: { x: 10, y: 20, width: 200, height: 150 } }];
  const huge = { width: 330, height: 270 };
  const at = placePill({ place: 'bottom-right', monitors, pointer: { x: 50, y: 50 }, window: huge, anchor, margin: 16 });
  assert.deepEqual({ x: at.x, y: at.y }, { x: 10, y: 20 });
});

test('Windows: a 1x screen beside a 1.5x screen, cursor and work areas in one physical space', () => {
  const left = {
    scale: 1,
    bounds: { x: 0, y: 0, width: 1920, height: 1080 },
    work: { x: 0, y: 0, width: 1920, height: 1040 },
  };
  // 1600x900 logical at 1.5 is 2400x1350 physical. The taskbar is the bottom 60 physical pixels.
  const right = {
    scale: 1.5,
    bounds: { x: 1920, y: 0, width: 2400, height: 1350 },
    work: { x: 1920, y: 0, width: 2400, height: 1290 },
  };
  const monitors = [left, right];
  const shared = { x: 1920, y: 80 };
  const onRight = placePill({ place: 'center', monitors, pointer: shared, window: pill, anchor });
  const physicalWidth = 330 * 1.5;
  const physicalHeight = 270 * 1.5;
  assert.equal(onRight.monitorIndex, 1);
  assert.equal(onRight.scale, 1.5);
  assert.equal(onRight.x, Math.round(1920 + (2400 - physicalWidth) / 2));
  assert.equal(onRight.y, Math.round((1290 - physicalHeight) / 2));
  assert.equal(onRight.logicalX, onRight.x / 1.5);
  assert.equal(placeTarget(onRight, 'windows').physical, true);
  assert.equal(placeTarget(onRight, 'windows').x, onRight.x);
  // The shared edge belongs to the screen on the right, not the one that ends there.
  const edge = placePill({ place: 'top-left', monitors, pointer: { x: 1920, y: 10 }, window: pill, anchor, margin: 16 });
  assert.equal(edge.scale, 1.5);
  assert.equal(edge.x, Math.round(1920 + 16 * 1.5));
  assert.equal(edge.y, Math.round(16 * 1.5));
  // Cursor near the left of the 1.5x screen: the pill center wants to hang off, so the window clamps to the work area.
  const clamped = placePill({ place: 'cursor', monitors, pointer: { x: 1930, y: 40 }, window: pill, anchor });
  assert.equal(clamped.x, 1920);
  assert.equal(clamped.y, 0);
  assert.equal(clamped.logicalX, 1920 / 1.5);
  // The other screen is untouched when the pointer is on the left one.
  const onLeft = placePill({ place: 'bottom-right', monitors, pointer: { x: 100, y: 100 }, window: pill, anchor, margin: 16 });
  assert.equal(onLeft.scale, 1);
  assert.equal(onLeft.x, 1920 - 330 - 16);
  assert.equal(onLeft.y, 1040 - 270 - 16);
});

test('macOS: a 2x built-in beside a 1x external, pointer in primary-scale physical pixels', () => {
  // Work areas are points times that monitor's own scale. The pointer is points times the
  // primary scale (2), which is what Tao reports, so a point on the 1x screen is not "2x
  // physical" and must not be compared raw.
  const builtIn = {
    scale: 2,
    bounds: { x: 0, y: 0, width: 6048, height: 3928 },
    work: { x: 0, y: 50, width: 3024, height: 1800 },
  };
  const external = {
    scale: 1,
    bounds: { x: 1512, y: 0, width: 3840, height: 2160 },
    work: { x: 1512, y: 0, width: 1920, height: 1040 },
  };
  const monitors = [builtIn, external];
  // Center of the external in points: (1512 + 960, 520). Reported pointer: those points times 2.
  const pointer = { x: (1512 + 960) * 2, y: 520 * 2 };
  const centered = placePill({ place: 'center', monitors, pointer, window: pill, anchor, pointerScale: 2, macosBounds: true });
  assert.equal(centered.scale, 1);
  assert.equal(centered.logicalX, Math.round(1512 + (1920 - 330) / 2));
  assert.equal(centered.logicalY, Math.round((1040 - 270) / 2));
  assert.equal(centered.x, centered.logicalX);
  assert.equal(placeTarget(centered, 'macos').physical, false);
  assert.equal(placeTarget(centered, 'macos').x, centered.logicalX);
  // The doubled bounds of the built-in would contain this pointer and pick the wrong screen.
  const cursor = placePill({ place: 'cursor', monitors, pointer, window: pill, anchor, pointerScale: 2, macosBounds: true });
  assert.equal(cursor.scale, 1);
  assert.equal(cursor.logicalX, Math.round(1512 + 960 - 165));
  assert.equal(cursor.logicalY, Math.round(520 - 215));
  // Same point already in points (CGEvent), pointerScale 1, same answer.
  const direct = placePill({
    place: 'cursor',
    monitors,
    pointer: { x: 1512 + 960, y: 520 },
    window: pill,
    anchor,
    pointerScale: 1,
    macosBounds: true,
  });
  assert.equal(direct.logicalX, cursor.logicalX);
  assert.equal(direct.logicalY, cursor.logicalY);
  // And the built-in, with the menu bar already out of the work area. A 2x window is 660x540 physical.
  const home = placePill({
    place: 'top-left',
    monitors,
    pointer: { x: 100, y: 100 },
    window: pill,
    anchor,
    margin: 16,
    pointerScale: 2,
    macosBounds: true,
  });
  assert.equal(home.scale, 2);
  assert.equal(home.logicalX, 16);
  assert.equal(home.logicalY, 25 + 16);
  assert.equal(home.x, Math.round(16 * 2));
  assert.equal(home.y, Math.round((25 + 16) * 2));
});

test('a monitor to the left, with its own scale, and a focus fallback when the pointer is missing', () => {
  const side = {
    scale: 2,
    work: { x: -3024, y: 80, width: 3024, height: 1800 },
  };
  const main = {
    scale: 1,
    work: { x: 0, y: 0, width: 1920, height: 1040 },
  };
  const monitors = [main, side];
  // Points already: the side screen is x -1512..0 after dividing the physical work area by 2.
  const at = placePill({
    place: 'bottom-right',
    monitors,
    pointer: { x: -400, y: 200 },
    window: pill,
    anchor,
    margin: 16,
    pointerScale: 1,
  });
  assert.equal(at.scale, 2);
  assert.equal(at.logicalX, Math.round(-1512 + 1512 - 330 - 16));
  assert.equal(at.logicalY, Math.round(40 + 900 - 270 - 16));
  assert.equal(at.x, Math.round(at.logicalX * 2));
  // No pointer: the focused window's point picks the screen. Center does not require a cursor.
  const focused = placePill({
    place: 'center',
    monitors,
    pointer: null,
    focus: { x: 400, y: 400 },
    window: pill,
    anchor,
    pointerScale: 1,
  });
  assert.equal(focused.scale, 1);
  assert.equal(focused.logicalX, Math.round((1920 - 330) / 2));
  // The pointer wins when both exist and they disagree.
  const pointed = placePill({
    place: 'center',
    monitors,
    pointer: { x: -400, y: 200 },
    focus: { x: 400, y: 400 },
    window: pill,
    anchor,
    pointerScale: 1,
  });
  assert.equal(pointed.scale, 2);
  // No pointer: the focused window's screen still gets the pill, at its centre, and that is said.
  const aimed = placePill({ place: 'cursor', monitors, pointer: null, focus: { x: 400, y: 400 }, window: pill, anchor, pointerScale: 1 });
  assert.equal(aimed.fellBack, true);
  assert.equal(aimed.scale, 1);
  assert.equal(aimed.logicalX, Math.round((1920 - 330) / 2));
  assert.equal(placePill({ place: 'cursor', monitors, pointer: null, focus: null, window: pill, anchor, pointerScale: 1 }), null);
  assert.equal(placePill({ place: 'center', monitors: [], pointer: { x: 1, y: 1 }, window: pill, anchor }), null);
  assert.equal(placePill({ place: 'nope', monitors, pointer: { x: 1, y: 1 }, window: pill, anchor, pointerScale: 1 }), null);
});

test('a menu bar under another macOS display stays on its own screen', () => {
  // Two 1440x900 point displays, scale 2, stacked. Tao's size is device pixels times the scale
  // again (5760x3600). The lower menu bar is y 900–924 in points. Nearest work area is the upper
  // display, six points away; the bounds say the pointer is on the lower one.
  const upper = {
    scale: 2,
    bounds: { x: 0, y: 0, width: 5760, height: 3600 },
    work: { x: 0, y: 0, width: 2880, height: 1800 },
  };
  const lower = {
    scale: 2,
    bounds: { x: 0, y: 1800, width: 5760, height: 3600 },
    work: { x: 0, y: 1848, width: 2880, height: 1752 },
  };
  const at = placePill({
    place: 'center',
    monitors: [upper, lower],
    pointer: { x: 100, y: 906 },
    window: pill,
    anchor,
    pointerScale: 1,
    macosBounds: true,
  });
  assert.equal(at.logicalY, Math.round(924 + (876 - 270) / 2));
  assert.ok(at.logicalY > 900);
});

test('a Windows physical memory comes back on the 150% screen it was moved to', () => {
  const monitors = [
    { scale: 1, bounds: { x: 0, y: 0, width: 1920, height: 1080 }, work: { x: 0, y: 0, width: 1920, height: 1040 } },
    { scale: 1.5, bounds: { x: 1920, y: 0, width: 2400, height: 1350 }, work: { x: 1920, y: 0, width: 2400, height: 1290 } },
  ];
  // Top left of the 150% work area plus the 16px margin, in physical pixels: 1920 + 24.
  const back = restorePhysical({ saved: { x: 1944, y: 24 }, monitors, width: 330, height: 270 });
  assert.deepEqual(back, { x: 1944, y: 24, physical: true });
  // The logical reading of that corner is 1296. Restoring it on the 100% screen would not be this.
  assert.ok(1944 / 1.5 < 1920);
  assert.equal(restorePhysical({ saved: { x: -8000, y: 24 }, monitors, width: 330, height: 270 }), null);
  // A taskbar that has since taken the top of the screen: the probe sits in the bounds but not
  // the work area, so the physical memory is not used.
  const barred = [{ scale: 1, bounds: { x: 0, y: 0, width: 1920, height: 1080 }, work: { x: 0, y: 80, width: 1920, height: 1000 } }];
  assert.equal(restorePhysical({ saved: { x: 16, y: 16 }, monitors: barred, width: 330, height: 270 }), null);
});

test('rounding a fractional scale does not step back out of the work area', () => {
  const monitors = [{ scale: 1.25, bounds: { x: 0, y: 0, width: 1920, height: 1080 }, work: { x: 0, y: 0, width: 1920, height: 1080 } }];
  const at = placePill({ place: 'top-right', monitors, pointer: { x: 100, y: 100 }, window: { width: 330, height: 200 }, anchor, margin: 0 });
  assert.equal(at.x, Math.floor(1920 - 330 * 1.25));
  assert.ok(at.x + 330 * 1.25 <= 1920);
});

test('Linux uses the logical top-left, like macOS', () => {
  const placed = { x: 3000, y: 400, logicalX: 1500, logicalY: 200, scale: 2, place: 'center' };
  assert.deepEqual(placeTarget(placed, 'linux'), { physical: false, x: 1500, y: 200 });
  assert.deepEqual(placeTarget(placed, 'macos'), { physical: false, x: 1500, y: 200 });
  assert.equal(placeTarget(null, 'windows'), null);
});

test('an off-screen memory, or none, centres on the monitor under the pointer', () => {
  const lost = restorePosition({ saved: { x: -4000, y: 80 }, monitors: [desk, side], pointer: { x: 2000, y: 100 }, width: 330, height: 180 });
  assert.equal(lost.centred, true);
  assert.equal(lost.x, Math.round(1920 + (1280 - 330) / 2));
  assert.equal(lost.y, Math.round((1080 - 180) / 2));
  const first = restorePosition({ saved: null, monitors: [desk], pointer: null, width: 330, height: 180 });
  assert.equal(first.centred, true);
  assert.equal(first.x, Math.round((1920 - 330) / 2));
});
