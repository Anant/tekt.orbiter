import test from 'node:test';
import assert from 'node:assert/strict';
import { anchorOf, fittedOpenSize, place, positionFits, restorePosition } from '../src/placement.mjs';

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
  const p = place({ ...closed, anchor: at(1250, 100), area });
  assert.equal(p.x + 165 + p.shift, 1250);
  assert.ok(p.x + 330 > 1280, 'transparent margin past the edge');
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

test('an off-screen memory, or none, centres on the monitor under the pointer', () => {
  const lost = restorePosition({ saved: { x: -4000, y: 80 }, monitors: [desk, side], pointer: { x: 2000, y: 100 }, width: 330, height: 180 });
  assert.equal(lost.centred, true);
  assert.equal(lost.x, Math.round(1920 + (1280 - 330) / 2));
  assert.equal(lost.y, Math.round((1080 - 180) / 2));
  const first = restorePosition({ saved: null, monitors: [desk], pointer: null, width: 330, height: 180 });
  assert.equal(first.centred, true);
  assert.equal(first.x, Math.round((1920 - 330) / 2));
});
