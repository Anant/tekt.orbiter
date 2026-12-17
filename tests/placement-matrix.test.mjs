// Regression matrix for the low-resolution and Windows placement fixes (#108, #131, #148).
// Logical pixels for `place`; Tauri physical pixels for `placePill`, which is what Windows
// reports. A closed window may hang past a side by its transparent margin so the robot can
// reach the edge; the open panel and a moved pill may not.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { anchorOf, fittedOpenSize, place, placePill, placeTarget, restorePhysical, restorePosition, PILL_PLACES } from '../src/placement.mjs';
import { DESIGN, FOOTPRINT, MIN, WINDOW_MIN, footprint } from '../src/footprint.mjs';

const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
const mainWindow = tauri.app.windows.find(item => item.label === 'main');
const PAD = 8;
const TASKBAR = 40;
const PANELS = [
  { name: '1280x720', width: 1280, height: 720 },
  { name: '1366x768', width: 1366, height: 768 },
  { name: '1440x900', width: 1440, height: 900 },
  { name: '1920x1080', width: 1920, height: 1080 },
];
const SCALES = [1, 1.25, 1.5, 1.75];
const BARS = ['bottom', 'left', 'top'];

function monitor(panel, scale, bar, originX = 0, originY = 0) {
  const barPhys = Math.round(TASKBAR * scale);
  const bounds = { x: originX, y: originY, width: panel.width, height: panel.height };
  const work = { x: originX, y: originY, width: panel.width, height: panel.height };
  if (bar === 'bottom') work.height -= barPhys;
  else if (bar === 'top') { work.y += barPhys; work.height -= barPhys; }
  else if (bar === 'left') { work.x += barPhys; work.width -= barPhys; }
  else throw new Error(`unknown taskbar side ${bar}`);
  return {
    panel, scale, bar, bounds, work,
    area: {
      left: work.x / scale,
      top: work.y / scale,
      right: (work.x + work.width) / scale,
      bottom: (work.y + work.height) / scale,
    },
  };
}

function matrix() {
  const found = [];
  for (const panel of PANELS) {
    for (const scale of SCALES) {
      for (const bar of BARS) {
        const mon = monitor(panel, scale, bar);
        found.push({ ...mon, id: `${panel.name} @ ${scale * 100}% taskbar ${bar}` });
      }
    }
  }
  return found;
}

function spots(area) {
  const midX = (area.left + area.right) / 2;
  const midY = (area.top + area.bottom) / 2;
  return [
    ['centre', midX, midY],
    ['top-left', area.left + 4, area.top + 4],
    ['top-right', area.right - 4, area.top + 4],
    ['bottom-left', area.left + 4, area.bottom - 4],
    ['bottom-right', area.right - 4, area.bottom - 4],
    ['past-bottom', midX, area.bottom + 80],
    ['past-top', midX, area.top - 120],
    ['past-left', area.left - 80, midY],
    ['past-right', area.right + 80, midY],
  ];
}

// Positive means that edge is outside the work area.
function overflow(x, y, width, height, area) {
  return {
    left: area.left - x,
    top: area.top - y,
    right: x + width - area.right,
    bottom: y + height - area.bottom,
  };
}

function assertInside(x, y, width, height, area, label, slack = 0.51) {
  const over = overflow(x, y, width, height, area);
  const workW = area.right - area.left;
  const workH = area.bottom - area.top;
  if (width <= workW) assert.ok(over.left <= slack && over.right <= slack, `${label} leaves the work area horizontally ${JSON.stringify(over)}`);
  else {
    assert.ok(over.left <= slack, `${label} is not pinned to the left of the work area`);
    assert.ok(over.right <= width - workW + slack, `${label} hangs further off than its minimum width requires`);
  }
  if (height <= workH) assert.ok(over.top <= slack && over.bottom <= slack, `${label} leaves the work area vertically ${JSON.stringify(over)}`);
  else {
    // A request under the window minimum is refused, so the floor stands and the window
    // pins to the near edge instead of shrinking.
    assert.ok(over.top <= slack, `${label} is not pinned to the top of the work area`);
    assert.ok(over.bottom <= height - workH + slack, `${label} hangs further off than its minimum height requires`);
  }
}

function keptOnScreen(placed, width, stage, keep, area, label) {
  const robot = anchorOf({ x: placed.x, y: placed.y, width, height: placed.height, stage, shift: placed.shift, above: placed.above, pad: PAD });
  const overlap = Math.min(robot.top + stage, area.bottom) - Math.max(robot.top, area.top);
  assert.ok(overlap >= keep - 1, `${label} keeps ${overlap}px of the robot on screen, wanted ${keep}`);
}

test('fitted size stays at or above the floor on every low-resolution Windows work area', () => {
  assert.equal(mainWindow.resizable, true);
  assert.equal(mainWindow.minWidth, WINDOW_MIN.width);
  assert.equal(mainWindow.minHeight, WINDOW_MIN.height);
  for (const mon of matrix()) {
    const workWidth = mon.area.right - mon.area.left;
    const workHeight = mon.area.bottom - mon.area.top;
    const fitted = fittedOpenSize({
      workWidth, workHeight,
      designWidth: DESIGN.width, designHeight: DESIGN.height,
      footprint: FOOTPRINT, minWidth: MIN.width, minHeight: MIN.height,
    });
    const fit = footprint({ workWidth, workHeight });
    assert.deepEqual(fitted, fit.open, mon.id);
    assert.ok(fitted.width >= MIN.width && fitted.height >= MIN.height, mon.id);
    assert.ok(fitted.width >= mainWindow.minWidth && fitted.height >= mainWindow.minHeight, mon.id);
    assert.ok(Number.isInteger(fitted.width) && Number.isInteger(fitted.height), mon.id);
    if (workWidth >= MIN.width) assert.ok(fitted.width <= workWidth, `${mon.id} wider than the work area`);
    else assert.equal(fitted.width, MIN.width, mon.id);
    if (workHeight >= MIN.height) assert.ok(fitted.height <= workHeight, `${mon.id} taller than the work area`);
    else assert.equal(fitted.height, MIN.height, mon.id);
    assert.ok(fit.collapsed.width >= mainWindow.minWidth && fit.collapsed.height >= mainWindow.minHeight, mon.id);
  }
});

test('the open window stays on the work area, and a closed robot stays fully inside it', () => {
  const buttonHalf = { normal: 115, compact: 83, tiny: 66 };
  for (const mon of matrix()) {
    const workWidth = mon.area.right - mon.area.left;
    const workHeight = mon.area.bottom - mon.area.top;
    const fit = footprint({ workWidth, workHeight });
    const reach = buttonHalf[fit.layout];
    for (const [spot, cx, top] of spots(mon.area)) {
      const anchor = { cx, top };
      const opened = place({
        anchor, pad: PAD, width: fit.open.width, height: fit.open.height, minHeight: MIN.height,
        stage: fit.stage, expanded: true, area: mon.area, reach,
      });
      const openLabel = `${mon.id} open ${spot}`;
      assert.ok(opened.height >= MIN.height, openLabel);
      assert.ok(opened.height >= mainWindow.minHeight && fit.open.width >= mainWindow.minWidth, openLabel);
      assertInside(opened.x, opened.y, fit.open.width, opened.height, mon.area, openLabel);

      const closed = place({
        anchor, pad: PAD, width: fit.collapsed.width, height: fit.collapsed.height,
        stage: fit.stage, expanded: false, area: mon.area, reach,
      });
      const closedLabel = `${mon.id} closed ${spot}`;
      assert.equal(closed.height, fit.collapsed.height, closedLabel);
      assert.equal(closed.shift, 0, closedLabel);
      assert.ok(closed.height >= mainWindow.minHeight && fit.collapsed.width >= mainWindow.minWidth, closedLabel);
      const drawn = anchorOf({ ...closed, width: fit.collapsed.width, stage: fit.stage, pad: PAD });
      assert.ok(drawn.cx - reach >= mon.area.left, `${closedLabel} left past work area`);
      assert.ok(drawn.cx + reach <= mon.area.right, `${closedLabel} right past work area`);
      assert.ok(drawn.top >= mon.area.top, `${closedLabel} top past work area`);
      assert.ok(drawn.top + fit.stage <= mon.area.bottom, `${closedLabel} bottom past work area`);
      keptOnScreen(closed, fit.collapsed.width, fit.stage, fit.stage, mon.area, closedLabel);
      if (spot === 'centre') assertInside(closed.x, closed.y, fit.collapsed.width, closed.height, mon.area, closedLabel);
    }

    if (workWidth >= fit.open.width && workHeight >= fit.open.height) {
      const anchor = { cx: (mon.area.left + mon.area.right) / 2, top: mon.area.top + Math.min(PAD, workHeight - fit.open.height) };
      const opened = place({
        anchor, pad: PAD, width: fit.open.width, height: fit.open.height, minHeight: MIN.height,
        stage: fit.stage, expanded: true, area: mon.area, reach,
      });
      const back = anchorOf({ ...opened, width: fit.open.width, stage: fit.stage, pad: PAD });
      assert.ok(Math.abs(back.cx - anchor.cx) <= 1 && Math.abs(back.top - anchor.top) <= 1, `${mon.id} moved the robot to open`);
      const home = place({
        anchor: back, pad: PAD, width: fit.collapsed.width, height: fit.collapsed.height,
        stage: fit.stage, expanded: false, area: mon.area, reach,
      });
      const robot = anchorOf({ ...home, width: fit.collapsed.width, stage: fit.stage, pad: PAD });
      assert.ok(Math.abs(robot.cx - back.cx) <= 1 && Math.abs(robot.top - back.top) <= 1, `${mon.id} did not return the robot on close`);
    }
  }
});

function taskbarPoint(mon) {
  if (mon.bar === 'bottom') return { x: mon.bounds.x + mon.bounds.width / 2, y: mon.bounds.y + mon.bounds.height - 2 };
  if (mon.bar === 'top') return { x: mon.bounds.x + mon.bounds.width / 2, y: mon.bounds.y + 2 };
  return { x: mon.bounds.x + 2, y: mon.bounds.y + mon.bounds.height / 2 };
}

function workPoint(mon, fx, fy) {
  return { x: mon.work.x + mon.work.width * fx, y: mon.work.y + mon.work.height * fy };
}

function assertPill(at, mon, win, label) {
  assert.ok(at, `${label} did not place`);
  const physW = win.width * mon.scale;
  const physH = win.height * mon.scale;
  const right = mon.work.x + mon.work.width;
  const bottom = mon.work.y + mon.work.height;
  if (physW <= mon.work.width) {
    assert.ok(at.x >= mon.work.x, `${label} under the left edge`);
    assert.ok(at.x + physW <= right + 1e-6, `${label} past the right edge (${at.x + physW} > ${right})`);
  } else assert.ok(Math.abs(at.x - Math.round(mon.work.x)) <= 1, `${label} not pinned to the work area`);
  if (physH <= mon.work.height) {
    assert.ok(at.y >= mon.work.y, `${label} under the top edge`);
    assert.ok(at.y + physH <= bottom + 1e-6, `${label} past the bottom edge (${at.y + physH} > ${bottom})`);
  } else assert.ok(Math.abs(at.y - Math.round(mon.work.y)) <= 1, `${label} not pinned to the work area`);
  assert.equal(at.scale, mon.scale, label);
  assert.ok(Math.abs(at.logicalX * mon.scale - at.x) < 1e-6, label);
  assert.ok(Math.abs(at.logicalY * mon.scale - at.y) < 1e-6, label);
  assert.deepEqual(placeTarget(at, 'windows'), { physical: true, x: at.x, y: at.y }, label);
  assert.ok(win.width >= mainWindow.minWidth && win.height >= mainWindow.minHeight, label);
  if (mon.work.x < 0) assert.ok(at.area.left < 0, `${label} dropped the negative origin`);
  if (mon.work.y < 0) assert.ok(at.area.top < 0, `${label} dropped the negative origin`);
}

function pillCases(mon, win, monitors) {
  const anchor = { x: win.width / 2, y: Math.min(win.height - 20, win.height * 0.6) };
  const pointers = [
    workPoint(mon, 0.5, 0.5),
    workPoint(mon, 0.01, 0.01),
    workPoint(mon, 0.99, 0.01),
    workPoint(mon, 0.01, 0.99),
    workPoint(mon, 0.99, 0.99),
    taskbarPoint(mon),
  ];
  for (const placeId of PILL_PLACES.map(item => item.id)) {
    const samples = placeId === 'cursor' ? pointers : [pointers[0], pointers[pointers.length - 1]];
    for (const pointer of samples) {
      const at = placePill({ place: placeId, monitors, pointer, window: win, anchor });
      const where = `${Math.round(pointer.x)},${Math.round(pointer.y)}`;
      assertPill(at, mon, win, `${mon.id || mon.panel.name} ${placeId} ${win.width}x${win.height} @ ${where}`);
      assert.equal(at.place, placeId);
    }
  }
}

test('a moved pill stays on the work area at 100, 125, 150 and 175 percent', () => {
  for (const mon of matrix()) {
    mon.id = `${mon.panel.name} @ ${mon.scale * 100}% taskbar ${mon.bar}`;
    const fit = footprint({ workWidth: mon.area.right - mon.area.left, workHeight: mon.area.bottom - mon.area.top });
    const monitors = [{ scale: mon.scale, bounds: mon.bounds, work: mon.work }];
    pillCases(mon, fit.collapsed, monitors);
    pillCases(mon, fit.open, monitors);
  }
});

test('a monitor with a negative origin keeps the window on that screen', () => {
  const rigs = [
    {
      name: '1080p beside a 150% screen on the left',
      monitors: [
        monitor(PANELS[3], 1.5, 'bottom', -1920, 0),
        monitor(PANELS[3], 1, 'bottom', 0, 0),
      ],
    },
    {
      name: '1080p at 125% beside a 1366x768 screen on the left',
      monitors: [
        monitor(PANELS[1], 1, 'left', -1366, 0),
        monitor(PANELS[3], 1.25, 'bottom', 0, 0),
      ],
    },
    {
      name: '1440x900 at 125% above a 1080p screen',
      monitors: [
        monitor(PANELS[2], 1.25, 'top', 0, -900),
        monitor(PANELS[3], 1, 'bottom', 0, 0),
      ],
    },
    {
      name: '720p at 125% up and to the left of a 175% 1080p screen',
      monitors: [
        monitor(PANELS[0], 1.25, 'top', -1280, -720),
        monitor(PANELS[3], 1.75, 'left', 0, 0),
      ],
    },
  ];
  for (const rig of rigs) {
    const monitors = rig.monitors.map(mon => ({ scale: mon.scale, bounds: mon.bounds, work: mon.work }));
    const logical = rig.monitors.map(mon => ({ ...mon.area }));
    for (const mon of rig.monitors) {
      mon.id = `${rig.name} / ${mon.panel.name} @ ${mon.scale * 100}%`;
      const fit = footprint({ workWidth: mon.area.right - mon.area.left, workHeight: mon.area.bottom - mon.area.top });
      const keep = Math.round(fit.stage * 0.3);
      const anchor = { cx: (mon.area.left + mon.area.right) / 2, top: (mon.area.top + mon.area.bottom) / 2 };
      const opened = place({
        anchor, pad: PAD, width: fit.open.width, height: fit.open.height, minHeight: MIN.height,
        stage: fit.stage, expanded: true, area: mon.area, reach: fit.open.width * 0.3, keep,
      });
      assert.ok(opened.height >= MIN.height, mon.id);
      assertInside(opened.x, opened.y, fit.open.width, opened.height, mon.area, `${mon.id} open`);
      pillCases(mon, fit.collapsed, monitors);
      const parked = placePill({
        place: 'top-left', monitors, pointer: workPoint(mon, 0.5, 0.5),
        window: fit.collapsed, anchor: { x: fit.collapsed.width / 2, y: 40 }, margin: 16,
      });
      assertPill(parked, mon, fit.collapsed, `${mon.id} restore`);
      const back = restorePhysical({
        saved: { x: parked.x, y: parked.y }, monitors, width: fit.collapsed.width, height: fit.collapsed.height,
      });
      assert.deepEqual(back, { x: parked.x, y: parked.y, physical: true }, mon.id);
      const remembered = restorePosition({
        saved: { x: parked.logicalX, y: parked.logicalY }, monitors: logical,
        pointer: { x: 10, y: 10 }, width: fit.collapsed.width, height: fit.collapsed.height,
      });
      assert.equal(remembered.centred, false, mon.id);
      assertInside(remembered.x, remembered.y, fit.collapsed.width, fit.collapsed.height, mon.area, `${mon.id} remembered`);
    }
    const primary = rig.monitors[rig.monitors.length - 1];
    const other = rig.monitors[0];
    const seam = placePill({
      place: 'center', monitors, pointer: { x: primary.bounds.x, y: primary.bounds.y + 20 },
      window: { width: 318, height: 180 }, anchor: { x: 159, y: 90 },
    });
    assert.equal(seam.scale, primary.scale, `${rig.name} shared edge`);
    const beside = placePill({
      place: 'center', monitors, pointer: { x: primary.bounds.x - 1, y: other.work.y + other.work.height / 2 },
      window: { width: 318, height: 180 }, anchor: { x: 159, y: 90 },
    });
    assert.equal(beside.scale, other.scale, `${rig.name} just off the shared edge`);
    const lost = restorePosition({
      saved: { x: -20000, y: -20000 }, monitors: logical,
      pointer: { x: (other.area.left + other.area.right) / 2, y: (other.area.top + other.area.bottom) / 2 },
      width: 318, height: 180,
    });
    assert.equal(lost.centred, true, rig.name);
    assertInside(lost.x, lost.y, 318, 180, other.area, `${rig.name} recentred`);
  }
});

function codeOf(url) {
  return readFileSync(url, 'utf8').replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
}

test('tauri.conf.json stays resizable, and nothing polls outerSize until it matches', () => {
  assert.equal(mainWindow.resizable, true, 'resizable:false makes every setSize a silent no-op');
  assert.equal(mainWindow.minWidth, 300);
  assert.equal(mainWindow.minHeight, 180);
  const placement = codeOf(new URL('../src/placement.mjs', import.meta.url));
  assert.equal(placement.includes('outerSize'), false);
  const root = new URL('../src/', import.meta.url);
  const polls = [];
  for (const name of readdirSync(root)) {
    if (!/\.(mjs|js|ts|tsx)$/.test(name)) continue;
    const text = codeOf(new URL(name, root));
    assert.doesNotMatch(text, /\bwhile\b[\s\S]{0,400}?outerSize/, `${name} waits on outerSize without a cap`);
    for (const line of text.split('\n')) {
      if (/\b(for|while)\b/.test(line) && line.includes('outerSize')) polls.push({ name, line: line.trim() });
    }
  }
  // The shrink path may wait for the size to land before it moves, or a tall window is pushed
  // back up. The wait is capped: an uncapped compare never comes out equal on GTK, and the
  // window walks. The loop only sleeps; the position is applied whether or not it matched.
  assert.equal(polls.length, 1, polls.map(item => `${item.name}: ${item.line}`).join('\n'));
  assert.equal(polls[0].name, 'App.tsx');
  assert.match(polls[0].line, /\bfor\s*\(/);
  assert.match(polls[0].line, /\bi\s*<\s*15\b/);
  assert.match(polls[0].line, /setTimeout/);
  assert.doesNotMatch(polls[0].line, /setSize|setPosition/);
});
