import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { PAIR_BADGE_LABEL, PAIR_BADGE_SECTION, isPaired, pairBadgeTarget, pairBadgeVisible } from '../src/pair-badge.mjs';
import { frameHeightAfterResize, nativeFrameHeight, nativeFrameStyle, panelMounted, shellHeight } from '../src/native-frame.mjs';
import { RESIZE_GRIPS, resizeDirection } from '../src/resize-grips.mjs';
import { nextHome, screenKey, savedSize } from '../src/settings-frame.mjs';


test('resize grips cover every edge and corner, and the corner people look for is labelled', () => {
  const directions = ['East', 'North', 'NorthEast', 'NorthWest', 'South', 'SouthEast', 'SouthWest', 'West'];
  assert.deepEqual(RESIZE_GRIPS.map(grip => grip.direction).sort(), [...directions].sort());
  const corner = RESIZE_GRIPS.find(grip => grip.direction === 'SouthEast');
  assert.equal(corner.corner, true);
  assert.match(corner.label, /corner/i);
  for (const grip of RESIZE_GRIPS) {
    assert.equal(resizeDirection(grip.direction), grip.direction);
    assert.ok(grip.label.length > 8, grip.edge);
    assert.ok(grip.edge);
  }
  assert.equal(resizeDirection('SouthEastWest'), null);
  assert.equal(resizeDirection(''), null);
  const caps = JSON.parse(readFileSync(new URL('../src-tauri/capabilities/default.json', import.meta.url), 'utf8'));
  assert.equal(caps.permissions.includes('core:window:allow-start-resize-dragging'), true);
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  assert.equal(app.includes('startResizeDragging'), true);
  assert.equal(app.includes('RESIZE_GRIPS.map'), true);
});

test('the pair bubble waits until pairing is known, then shows Pair only while unpaired', () => {
  assert.equal(PAIR_BADGE_LABEL, 'Pair');
  assert.equal(PAIR_BADGE_SECTION, 'pairing');
  assert.equal(pairBadgeVisible({ known: false, clients: [] }), false);
  assert.equal(pairBadgeVisible({ known: false, clients: [{ origin: 'chrome', label: 'Chrome' }] }), false);
  assert.equal(pairBadgeVisible({ known: true, clients: [] }), true);
  assert.equal(pairBadgeVisible({ known: true, clients: null }), true);
  assert.equal(pairBadgeVisible({ known: true, clients: [{}, null] }), true);
  assert.equal(isPaired([{ origin: 'moz-extension://orbiter', label: '' }]), true);
  assert.equal(pairBadgeVisible({ known: true, clients: [{ origin: 'moz-extension://orbiter', label: 'Firefox' }] }), false);
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  assert.equal(app.includes('pair-badge-bot'), true);
  assert.equal(app.includes('pair-badge-pill'), false);
  assert.equal(app.includes('pairBadgeTarget'), true);
  assert.equal(app.includes('setSettle(n=>n+1)'), true);
});

test('clicking Pair expands Settings onto Pairing', () => {
  assert.deepEqual(pairBadgeTarget(), { view: 'settings', expanded: true, section: 'pairing' });
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  assert.match(app, /setView\(next\.view as View\);setExpanded\(next\.expanded\)/);
  assert.equal(app.includes('askPair'), true);
});

test('collapsed or dismissed, the panel is gone and the shell is not an open sliver', () => {
  // #286: idle/collapsed shows no panel. #277: Pair must not leave that panel as a dark bar.
  assert.equal(panelMounted(false), false);
  assert.equal(panelMounted(true), true);
  const frames = { collapsed: 205, open: 592, settingsHeight: 688 };
  assert.equal(shellHeight({ expanded: false, settings: false, nativeHeight: 205, ...frames }), 205);
  assert.equal(shellHeight({ expanded: true, settings: true, nativeHeight: 205, ...frames }), 688);
  assert.equal(shellHeight({ expanded: true, settings: false, nativeHeight: 205, ...frames }), 592);
  assert.equal(shellHeight({ expanded: true, settings: true, nativeHeight: 640, ...frames }), 640);
  assert.ok(shellHeight({ expanded: true, settings: true, nativeHeight: 205, collapsed: 0, open: 0, settingsHeight: 0 }) >= 400);
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.equal(app.includes('panelMounted(expanded)'), true);
  assert.equal(app.includes('{expanded&&<section className="panel"'), false);
  assert.match(css, /\.companion\.collapsed \.panel,\.native \.companion\.collapsed \.panel\{display:none;height:0/);
});

test('the native shell keeps the asked open height when the viewport is still collapsed', () => {
  assert.equal(nativeFrameHeight(688, 205), 688);
  assert.equal(nativeFrameHeight(null, 205), 205);
  assert.equal(nativeFrameHeight(0, 0), null);
  assert.deepEqual(nativeFrameStyle(688), { height: '688px' });
  assert.equal(nativeFrameStyle(null), undefined);
  // Pair opens Settings from the collapsed window. The viewport can still report 205.
  assert.equal(frameHeightAfterResize({ asked: 688, inner: 205, expanded: true }), 688);
  assert.equal(frameHeightAfterResize({ asked: 205, inner: 205, expanded: true }), 400);
  // Once the viewport catches up, and when the user drags the open panel, the inner height wins.
  assert.equal(frameHeightAfterResize({ asked: 688, inner: 688, expanded: true }), 688);
  assert.equal(frameHeightAfterResize({ asked: 688, inner: 640, expanded: true }), 640);
  // Collapsed, the inner height is the one on screen.
  assert.equal(frameHeightAfterResize({ asked: 205, inner: 205, expanded: false }), 205);
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.equal(app.includes('nativeFrameHeight'), true);
  assert.equal(app.includes('useLayoutEffect'), true);
  assert.equal(app.includes('--native-frame-height'), true);
  assert.match(css, /\.native\{height:var\(--native-frame-height,100vh\)/);
});

test('dedicated Settings window starts hidden and restores a clamped size per screen and state', () => {
  const {app} = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json',import.meta.url)));
  const settings = app.windows.find(w=>w.label==='settings');
  assert.equal(settings.visible,false);
  assert.equal(settings.resizable,true);
  const monitor={name:'Laptop',position:{x:0,y:0},scaleFactor:1};
  const key=screenKey(monitor,'open');
  assert.notEqual(key,screenKey(monitor,'collapsed'));
  assert.notEqual(key,screenKey({...monitor,name:'Desk'},'open'));
  assert.deepEqual(savedSize(key,settings,1280,680,{getItem:()=>null}),{width:780,height:560});
  const storage={getItem:()=>JSON.stringify({width:800,height:700})};
  assert.deepEqual(savedSize(key,settings,768,580,storage),{width:720,height:500});
  assert.deepEqual(savedSize(key,settings,1920,1080,storage),{width:800,height:700});
});

test('a drag before Settings is the place collapse returns to', () => {
  const home = { x: 100, y: 200, shift: 0, above: false, opened: { x: 80, y: 40 } };
  const stayed = nextHome({ expanded: true, home, here: { x: 80, y: 40, shift: 0, above: false }, opened: { x: 70, y: 20 } });
  assert.equal(stayed.x, 100);
  assert.deepEqual(stayed.opened, { x: 70, y: 20 });
  const dragged = nextHome({
    expanded: true, home, here: { x: 400, y: 300, shift: 4, above: true }, opened: { x: 390, y: 280 },
    kept: { x: 420, y: 510, shift: 4, above: true },
  });
  assert.equal(dragged.x, 420);
  assert.equal(dragged.y, 510);
  assert.deepEqual(dragged.opened, { x: 390, y: 280 });
  assert.equal(nextHome({ expanded: false, home, here: { x: 1, y: 2 }, opened: { x: 3, y: 4 } }), null);
});

test('provider apps sit under the saved list', () => {
  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const find = app.indexOf('className="search-box"');
  const results = app.indexOf('className="results"', find);
  const apps = app.indexOf('className="apps-section"', find);
  const filters = app.indexOf('aria-label="Apps"', find);
  assert.ok(find > 0 && results > find && apps > results && filters > apps);
  assert.equal(app.includes('APPS'), true);
});

test('Find keeps the Apps chips on screen by letting the saved list shrink', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.match(css, /\.native \.panel-body:has\(\.panel-tail\)\{[^}]*display:flex;[^}]*flex-direction:column;[^}]*overflow-x:hidden;overflow-y:auto/);
  assert.match(css, /\.native \.panel-body:has\(\.panel-tail\)>:not\(\.results\):not\(\.panel-tail\)\{flex-shrink:0\}/);
  assert.match(css, /\.native \.panel-body:has\(\.panel-tail\) \.results\{flex:1 1 0;min-height:24px;overflow:auto\}/);
  assert.match(css, /\.native \.panel-body:has\(\.panel-tail\) \.panel-tail\{flex-shrink:0\}/);
  assert.match(css, /\.native\.compact \.apps-section \.filters\{[^}]*flex-wrap:nowrap/);
  assert.match(css, /\.native \.panel-tail \.account-note\{display:none\}/);
  assert.equal(css.includes('min-height:88px'), false);
});
