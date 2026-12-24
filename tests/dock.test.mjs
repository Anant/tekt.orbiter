import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { RAIL_TABS, RAIL_WIDTH } from '../browser-extension/rail.js';
import { controlEnabled } from '../src/preference-groups.mjs';
import { emptyData, sanitizeData } from '../src/storage.ts';
import { chrome, inApp } from './_app.mjs';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const conf = JSON.parse(read('../src-tauri/tauri.conf.json')).app.windows;

test('the dock side is kept across a save, and anything else means the right edge', () => {
  assert.equal(emptyData.settings.dockSide, 'right');
  assert.equal(emptyData.settings.floatingRobot, false);
  // Saved before there was a choice, with a place kept for the window it used to be.
  const old = sanitizeData({ items: [], settings: { robot: true, windowX: 40, windowY: 60 } }).settings;
  assert.deepEqual([old.dockSide, old.floatingRobot, old.windowX, old.windowY], ['right', false, 40, 60]);
  for (const side of ['left', 'right']) {
    assert.equal(sanitizeData(JSON.parse(JSON.stringify({ items: [], settings: { dockSide: side } }))).settings.dockSide, side);
  }
  for (const side of ['Left', 'top', '', null, 1, {}]) {
    assert.equal(sanitizeData({ items: [], settings: { dockSide: side } }).settings.dockSide, 'right', String(side));
  }
});

test('the native side docks by the shared width, the window minimum and the same default', () => {
  const rust = read('../src-tauri/src/dock.rs');
  const main = conf.find(item => item.label === 'main');
  assert.match(rust, new RegExp(`const RAIL_WIDTH: f64 = ${RAIL_WIDTH}\\.;`));
  assert.match(rust, new RegExp(`const MIN: \\(f64, f64\\) = \\(${main.minWidth}\\., ${main.minHeight}\\.\\);`));
  assert.match(rust, /#\[default\]\s*Right,/);
  // Anything the window cannot do silently would leave the rail where it was.
  assert.equal(main.resizable, true);
  assert.ok(main.minWidth <= RAIL_WIDTH);
});

test('Settings offers the side once the saved data is in, and stays its own window', () => {
  assert.equal(controlEnabled('dock-side', { ready: false }), false);
  assert.equal(controlEnabled('dock-side', { ready: true }), true);
  const preferences = read('../src/Preferences.tsx');
  assert.match(preferences, /aria-label="Docked side"[^\n]*<option value="left">Left edge<\/option><option value="right">Right edge<\/option>/);
  const settings = conf.find(item => item.label === 'settings');
  assert.deepEqual([settings.width, settings.height], [780, 560]);
  assert.match(read('../src-tauri/src/dock.rs'), /window\.label\(\) != "main"/);
});

/** Runs in the page, once for each window: docked, floating, and docked where the window cannot be placed. */
function play() {
  const callbacks = new Map(), listeners = [], calls = [], errors = [];
  const kind = location.hash.slice(1) || 'docked';
  let next = 1, saved = null;
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const size = { width: 1920, height: 1080 }, monitor = { name: 'test', scaleFactor: 1, position: { x: 0, y: 0 }, size, workArea: { position: { x: 0, y: 0 }, size: { width: 1920, height: 1040 } } };
  const settings = { dockSide: 'left', floatingRobot: kind === 'floating', robot: false, microphoneConsent: 'granted', windowX: 700, windowY: 300 };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    'plugin:window|is_visible': () => true,
    'plugin:window|is_minimized': () => false,
    'plugin:window|is_maximized': () => false,
    'plugin:window|is_focused': () => true,
    'plugin:window|scale_factor': () => 1,
    'plugin:window|outer_position': () => ({ x: 0, y: 0 }),
    'plugin:window|outer_size': () => ({ width: 400, height: 1040 }),
    'plugin:window|inner_size': () => ({ width: 400, height: 1040 }),
    'plugin:window|current_monitor': () => monitor,
    'plugin:window|primary_monitor': () => monitor,
    'plugin:window|available_monitors': () => [monitor],
    load_data: () => JSON.stringify({ items: [{ id: 'a', type: 'chat', title: 'Robot camera', provider: 'claude', url: 'https://claude.ai/chat/a' }], settings }),
    save_data: ({ json }) => { saved = JSON.parse(json).settings; },
    capabilities: () => ({ os: 'linux', session: 'x11', docks: kind !== 'unplaced', tray: true, shortcut: true }),
    voice_status: () => ({ consent: 'granted', microphone: true, listening: false, phase: null, error: null, session: 0 }),
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { calls.push([command, args]); return answers[command]?.(args) ?? null; },
  };
  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error(`${kind}: never saw ${what}. Page errors: ${errors.join('\n') || 'none'}`);
  };
  const one = selector => document.querySelector(selector);
  const told = () => calls.filter(([name]) => name === 'set_dock').map(([, { side, floating }]) => `${side}${floating ? ', floating' : ''}`);
  /** Presses each place a drag can start from, and says what was asked for. */
  const drag = (...places) => places.map(selector => {
    const from = calls.length;
    one(selector).dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    return calls.slice(from).map(([name]) => name).filter(name => /drag/.test(name)).join(', ');
  });
  const sized = () => [...new Set(calls.map(([name]) => name).filter(name => /\|(set_size|set_position)$/.test(name)))].sort();
  const look = () => {
    const app = one('.app'), tabs = [...document.querySelectorAll('.rail-tabs > button')];
    return {
      sides: [...app.classList].filter(name => name.startsWith('dock-')), edge: getComputedStyle(app).borderWidth,
      toggle: one('.rail-side')?.getAttribute('aria-label') ?? null, grips: !!one('.resize-grips'),
      header: one('.rail-header')?.offsetHeight ?? null,
      // Beside the work the edge takes one pixel, so the four are equal to within one.
      tabs: tabs.map(tab => tab.textContent), even: tabs.every(tab => Math.abs(tab.offsetWidth - tabs[0].offsetWidth) <= 1 && tab.offsetHeight === 38),
      cut: tabs.filter(tab => [...tab.querySelectorAll('span')].some(span => span.scrollWidth > span.clientWidth || getComputedStyle(span).maxWidth !== 'none')).length,
      here: tabs.filter(tab => tab.getAttribute('aria-current')).map(tab => tab.textContent),
      overflow: document.documentElement.scrollWidth - innerWidth,
    };
  };

  window.addEventListener('load', async () => {
    const seen = JSON.parse(sessionStorage.seen ?? '{}');
    const style = document.createElement('style');
    style.textContent = '#root{width:400px}';
    document.head.append(style);
    try {
      const report = seen[kind] = {};
      await until('the side being told', () => told().length);
      await wait(700);
      // A window that is only focused, or told it moved, is placed by nobody here.
      emit('tauri://focus'); emit('tauri://move', { x: 900, y: 80 });
      await wait(700);
      Object.assign(report, { at: look(), sized: sized(), told: told() });
      if (kind !== 'floating') report.drag = drag('.rail-header strong', '.panel', '.rail-header button');
      if (kind === 'docked') {
        one('.rail-side').click();
        await until('the other side being told', () => told().length > 1);
        await until('the side being saved', () => saved?.dockSide === 'right');
        report.toggled = { ...look(), saved: [saved.dockSide, saved.windowX, saved.windowY] };
        emit('dock-side', 'left');
        await until('the dragged side being saved', () => saved?.dockSide === 'left');
        report.dragged = { sides: look().sides, told: told().slice(1) };
        emit('dock-notice', 'Could not tell which screen you are using.');
        report.notice = !!await until('the notice', () => [...document.querySelectorAll('.toast')].some(toast => /which screen/.test(toast.textContent)));
        [...document.querySelectorAll('.rail-tab')].at(-1).click();
        await wait(100);
        report.projects = look().here;
        one('.rail-header [aria-label="Settings"]').click();
        report.settings = !!await until('the Settings window being asked for', () => calls.some(([name]) => name === 'show_settings'));
        report.sizedAfter = sized();
      }
    } catch (error) { seen.error = String(error?.stack ?? error); }
    const then = { docked: 'unplaced', unplaced: 'floating' }[kind];
    if (then && !seen.error) { sessionStorage.seen = JSON.stringify(seen); location.hash = then; location.reload(); return; }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

test('the docked window draws the shared rail, says its side, and never sizes or places itself', { skip: !chrome && !process.env.CI }, async t => {
  const { error, docked, unplaced, floating } = await inApp(t, play);
  assert.equal(error, undefined);
  const tabs = RAIL_TABS.map(tab => tab.label);
  const rail = { grips: false, header: 44, tabs, even: true, cut: 0, here: ['New chat'], overflow: 0 };
  assert.deepEqual(docked.at, { ...rail, sides: ['dock-left'], edge: '0px 1px 0px 0px', toggle: 'Dock to the right edge' });
  assert.deepEqual(docked.told, ['left']);
  assert.deepEqual(docked.sized, []);
  // The release is watched for before the drag starts, wherever it starts from. A button starts none.
  const followed = 'dock_drag, plugin:window|start_dragging';
  assert.deepEqual(docked.drag, [followed, followed, '']);
  // The place kept for the floating robot survives a change of side.
  assert.deepEqual(docked.toggled, { ...rail, sides: ['dock-right'], edge: '0px 0px 0px 1px', toggle: 'Dock to the left edge', saved: ['right', 700, 300] });
  assert.deepEqual(docked.dragged, { sides: ['dock-left'], told: ['right', 'left'] });
  assert.deepEqual([docked.notice, docked.projects, docked.settings, docked.sizedAfter], [true, ['Projects'], true, []]);
  // No edge is the screen's own there, so the window keeps a line all round.
  assert.deepEqual(unplaced.at, { ...rail, sides: [], edge: '1px', toggle: null });
  assert.deepEqual(unplaced.sized, []);
  assert.deepEqual(unplaced.drag, ['plugin:window|start_dragging', 'plugin:window|start_dragging', '']);

  assert.deepEqual(floating.told, ['left, floating']);
  assert.deepEqual(floating.sized, ['plugin:window|set_position', 'plugin:window|set_size']);
  assert.deepEqual([floating.at.sides, floating.at.toggle, floating.at.grips, floating.at.header], [[], null, true, null]);
});

/** Runs in the page with a window that keeps its place: a laptop, a screen beside it, and the rail docked right on that one. */
function playReturn() {
  const callbacks = new Map(), listeners = [], errors = [];
  const kind = location.hash.slice(1) || 'linux', windows = kind === 'windows', launch = kind === 'launch';
  const saves = [];
  let next = 1, floating = launch, reveals = 0, visible = !launch;
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const screen = (name, scaleFactor, x, width, height) => ({ name, scaleFactor, position: { x, y: 0 }, size: { width, height }, workArea: { position: { x, y: 0 }, size: { width, height: height - 40 } } });
  // Only Windows is reported in one space of pixels whatever the scales, so only there do they differ.
  const laptop = windows ? screen('laptop', 1.5, 0, 2160, 1440) : screen('laptop', 1, 0, 1440, 900);
  const desk = screen('desk', 1, laptop.size.width, 1920, 1080), monitors = [laptop, desk];
  const rail = { x: desk.position.x + 1520, y: 0, width: 400, height: 1040 };
  const at = launch ? { x: desk.position.x + 700, y: 380, width: 354, height: 270 } : { ...rail };
  const on = () => at.x + at.width / 2 < desk.position.x ? laptop : desk;
  const pixels = (value, keys) => { const [unit, given] = Object.entries(JSON.parse(JSON.stringify(value)))[0]; return keys.map(key => Math.round(given[key] * (unit === 'Logical' ? on().scaleFactor : 1))); };
  const left = windows ? { windowX: 600, windowY: 200, windowPhysicalX: 900, windowPhysicalY: 300 } : { windowX: 600, windowY: 200 };
  const settings = { dockSide: 'right', floatingRobot: launch, robot: true, microphoneConsent: 'granted', ...left };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    'plugin:window|is_visible': () => visible,
    'plugin:window|is_minimized': () => false,
    'plugin:window|is_maximized': () => false,
    'plugin:window|is_focused': () => true,
    'plugin:window|scale_factor': () => on().scaleFactor,
    'plugin:window|outer_position': () => ({ x: at.x, y: at.y }),
    // GTK gives a hidden window its new size when it is shown, and reports the old one until then.
    'plugin:window|outer_size': () => visible ? { width: at.width, height: at.height } : { width: 620, height: 540 },
    'plugin:window|inner_size': () => ({ width: at.width, height: at.height }),
    'plugin:window|current_monitor': () => on(),
    'plugin:window|primary_monitor': () => laptop,
    'plugin:window|available_monitors': () => monitors,
    'plugin:window|cursor_position': () => ({ x: desk.position.x + 900, y: 500 }),
    // Windows keeps a window's size in points when it crosses onto a screen of another scale.
    'plugin:window|set_position': ({ value }) => { const was = on().scaleFactor; [at.x, at.y] = pixels(value, ['x', 'y']); const by = on().scaleFactor / was; at.width = Math.round(at.width * by); at.height = Math.round(at.height * by); setTimeout(emit, 5, 'tauri://move', { x: at.x, y: at.y }); },
    'plugin:window|set_size': ({ value }) => { [at.width, at.height] = pixels(value, ['width', 'height']); },
    // What src-tauri/src/dock.rs does with the window.
    set_dock: args => { floating = args.floating; if (!floating) { Object.assign(at, rail); setTimeout(emit, 5, 'tauri://move', { x: at.x, y: at.y }); } },
    reveal_pill: () => { reveals += 1; visible = true; },
    load_data: () => JSON.stringify({ items: [{ id: 'a', type: 'chat', title: 'Robot camera', provider: 'claude', url: 'https://claude.ai/chat/a' }], settings }),
    save_data: ({ json }) => { saves.push(JSON.parse(json).settings); },
    capabilities: () => ({ os: windows ? 'windows' : 'linux', session: windows ? undefined : 'x11', docks: true, tray: true, shortcut: true }),
    voice_status: () => ({ consent: 'granted', microphone: true, listening: false, phase: null, error: null, session: 0 }),
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { await new Promise(done => setTimeout(done, 2)); return answers[command]?.(args) ?? null; },
  };
  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error(`${kind}: never saw ${what}. Page errors: ${errors.join('\n') || 'none'}`);
  };
  const kept = () => [...new Set(saves.map(s => [s.windowX, s.windowY, s.windowPhysicalX, s.windowPhysicalY].filter(Number.isFinite).join()))];
  window.addEventListener('load', async () => {
    const seen = JSON.parse(sessionStorage.seen ?? '{}');
    const settingsWindow = new BroadcastChannel('orbiter-settings');
    const toggle = async to => {
      settingsWindow.postMessage({ name: 'onToggle', args: ['floatingRobot'] });
      await until(`floating ${to}`, () => floating === to);
      // The move listener waits a quarter of a second, and a save half of one.
      await wait(1500);
    };
    const stand = () => ({ place: [at.x, at.y], screen: on().name, closed: at.height < 600, kept: kept(), reveals });
    try {
      const report = seen[kind] = {};
      await until('the app', () => document.querySelector('.rail, .robot-button'));
      await wait(1500);
      if (launch) report.first = stand();
      else {
        await toggle(true); report.first = stand();
        await toggle(false); report.docked = { place: [at.x, at.y], kept: kept() };
        await toggle(true); report.again = stand();
        // Back in place, a drag is remembered as before.
        Object.assign(at, { x: at.x - 90, y: at.y + 45 }); emit('tauri://move', { x: at.x, y: at.y });
        await wait(1500);
        report.dragged = [[at.x, at.y], kept().at(-1)];
      }
      report.errors = errors;
    } catch (error) { seen.error = String(error?.stack ?? error); }
    const then = { linux: 'windows', windows: 'launch' }[kind];
    if (then && !seen.error) { sessionStorage.seen = JSON.stringify(seen); location.hash = then; location.reload(); return; }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

test('the floating robot comes back where it was left, not where the rail stood', { skip: !chrome && !process.env.CI }, async t => {
  const { error, linux, windows, launch } = await inApp(t, playReturn);
  assert.equal(error, undefined);
  const back = { place: [600, 200], screen: 'laptop', closed: true, kept: ['600,200'] };
  // Left on the laptop, with the rail then docked on the other screen: twice over, and never saved from there.
  assert.deepEqual(linux.first, { ...back, reveals: 1 });
  assert.deepEqual(linux.docked, { place: [2960, 0], kept: ['600,200'] });
  assert.deepEqual(linux.again, { ...back, reveals: 2 });
  assert.deepEqual(linux.dragged, [[510, 245], '510,245']);
  // The laptop at 150%, where the corner is kept in pixels as well.
  const physical = { ...back, place: [900, 300], kept: ['600,200,900,300'] };
  assert.deepEqual(windows.first, { ...physical, reveals: 1 });
  assert.deepEqual(windows.docked, { place: [3680, 0], kept: ['600,200,900,300'] });
  assert.deepEqual(windows.again, { ...physical, reveals: 2 });
  assert.deepEqual(windows.dragged, [[810, 345], '540,230,810,345']);
  // Launched as the robot, with the window created in the middle of the other screen.
  assert.deepEqual([launch.first.place, launch.first.screen, launch.first.reveals], [[600, 200], 'laptop', 1]);
  assert.ok(launch.first.kept.every(place => place === '600,200'), launch.first.kept.join(' '));
  for (const { errors } of [linux, windows, launch]) assert.deepEqual(errors, []);
});
