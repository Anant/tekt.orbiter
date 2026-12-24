import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { applySurface, openPanel, panelKind, registerSurface } from '../browser-extension/background/surface.js';
import { trustedPopup } from '../browser-extension/background/voice.js';
import { fieldForTab, tabForKey } from '../browser-extension/panel.js';
import * as rail from '../browser-extension/rail.js';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const settle = () => new Promise(resolve => setTimeout(resolve, 5));

function event() {
  const listeners = [];
  return { addListener: fn => listeners.push(fn), fire: (...args) => listeners.forEach(fn => fn(...args)) };
}

function fakeBrowser(kind, saved = {}) {
  const calls = [];
  const browser = {
    calls,
    saved,
    storage: { local: { get: async key => ({ [key]: saved[key] }) }, onChanged: event() },
    action: { setPopup: async ({ popup }) => { calls.push(['popup', popup]); }, onClicked: event() },
    runtime: { onInstalled: event(), onStartup: event() },
  };
  if (kind === 'sidePanel') {
    browser.sidePanel = {
      setPanelBehavior: async ({ openPanelOnActionClick }) => { calls.push(['behavior', openPanelOnActionClick]); },
      open: async options => { calls.push(['open', options]); },
    };
  }
  if (kind === 'sidebarAction') {
    browser.sidebarAction = {
      open: async () => { calls.push(['open']); },
      toggle: async () => { calls.push(['toggle']); },
    };
  }
  return browser;
}

test('the toolbar icon opens the docked panel where there is one', async () => {
  const chrome = fakeBrowser('sidePanel');
  assert.equal(await applySurface(chrome), 'panel');
  assert.deepEqual(chrome.calls, [['behavior', true], ['popup', '']]);
  const firefox = fakeBrowser('sidebarAction');
  assert.equal(await applySurface(firefox), 'panel');
  assert.deepEqual(firefox.calls, [['popup', '']]);
});

test('the popup stays when there is no panel, when it is chosen, and when the browser refuses', async () => {
  const old = fakeBrowser(null);
  assert.equal(panelKind(old), null);
  assert.equal(await applySurface(old), 'popup');
  assert.deepEqual(old.calls, [['popup', 'popup.html']]);
  await assert.rejects(openPanel(1, old), /no side panel/);

  const chosen = fakeBrowser('sidePanel', { toolbarSurface: 'popup' });
  assert.equal(await applySurface(chosen), 'popup');
  assert.deepEqual(chosen.calls, [['behavior', false], ['popup', 'popup.html']]);

  const refusing = fakeBrowser('sidePanel');
  refusing.sidePanel.setPanelBehavior = async () => { throw Error('policy'); };
  const warn = console.warn;
  const warnings = [];
  console.warn = text => warnings.push(text);
  try {
    assert.equal(await applySurface(refusing), 'popup');
  } finally {
    console.warn = warn;
  }
  assert.deepEqual(refusing.calls, [['popup', 'popup.html']]);
  assert.match(warnings[0], /policy/);
});

test('Firefox toggles from the icon, Chrome does it alone, and a changed choice is applied', async () => {
  const firefox = fakeBrowser('sidebarAction');
  await registerSurface(firefox);
  firefox.calls.length = 0;
  firefox.action.onClicked.fire();
  assert.deepEqual(firefox.calls, [['toggle']]);
  firefox.calls.length = 0;
  firefox.saved.toolbarSurface = 'popup';
  firefox.storage.onChanged.fire({ toolbarSurface: { newValue: 'popup' } }, 'local');
  firefox.storage.onChanged.fire({ token: { newValue: 'x' } }, 'local');
  await settle();
  assert.deepEqual(firefox.calls, [['popup', 'popup.html']]);
  // Firefox forgets setPopup on restart.
  firefox.runtime.onStartup.fire();
  await settle();
  assert.equal(firefox.calls.length, 2);

  const chrome = fakeBrowser('sidePanel');
  await registerSurface(chrome);
  chrome.calls.length = 0;
  chrome.action.onClicked.fire();
  assert.deepEqual(chrome.calls, []);
  await openPanel(7, chrome);
  assert.deepEqual(chrome.calls, [['open', { windowId: 7 }]]);
});

test('New chat puts the prompt mark in the field and takes back an unused one', () => {
  assert.equal(fieldForTab('new', ''), '> ');
  assert.equal(fieldForTab('new', 'budget'), 'budget > ');
  assert.equal(fieldForTab('new', 'budget > compare'), 'budget > compare');
  assert.equal(fieldForTab('find', '> '), '');
  assert.equal(fieldForTab('projects', 'budget > '), 'budget');
  assert.equal(fieldForTab('find', '> a real prompt'), '> a real prompt');
  assert.equal(fieldForTab('find', 'budget'), 'budget');
});

test('arrow keys wrap around the four tabs', () => {
  assert.equal(tabForKey('find', 'ArrowRight'), 'projects');
  assert.equal(tabForKey('projects', 'ArrowRight'), 'voice');
  assert.equal(tabForKey('voice', 'ArrowLeft'), 'projects');
  assert.equal(tabForKey('find', 'Home'), 'voice');
  assert.equal(tabForKey('find', 'End'), 'projects');
  assert.equal(tabForKey('find', 'Enter'), null);
});

test('the panel may ask for voice, and another page of the extension may not', () => {
  const runtime = { id: 'paired', getURL: path => 'chrome-extension://paired/' + path };
  assert.equal(trustedPopup(runtime, { id: 'paired', url: runtime.getURL('panel.html') }), true);
  assert.equal(trustedPopup(runtime, { id: 'paired', url: runtime.getURL('search.html') }), false);
  assert.equal(trustedPopup(runtime, { id: 'other', url: runtime.getURL('panel.html') }), false);
});

test('the shared rail is the approved one, and the desktop imports the same files', () => {
  assert.deepEqual(rail.RAIL_TABS.map(tab => tab.label), ['Voice', 'New chat', 'Find', 'Projects']);
  assert.equal(rail.RAIL_WIDTH, 400);
  const css = read('../browser-extension/rail.css');
  for (const [name, value] of Object.entries({
    width: '400px', canvas: '#10171c', panel: '#182126', line: '#344148', edge: '#39484e', accent: '#9be6d5',
  })) assert.ok(css.includes(`--rail-${name}: ${value};`), name);
  assert.doesNotMatch(css, /backdrop-filter|rgba?\(|border-radius: [^0]/);
  // Nothing outside .rail: the desktop loads this beside its own styles.
  const selectors = css.replace(/\/\*[\s\S]*?\*\//g, '').match(/[^{}]+(?=\{)/g).flatMap(rule => rule.split(/,(?![^(]*\))/));
  for (const selector of selectors) assert.match(selector.trim(), /^\.rail/, selector);
  assert.match(read('../src/ui/rail.css'), /@import '\.\.\/\.\.\/browser-extension\/rail\.css'/);
  assert.match(read('../src/ui/rail.ts'), /from '\.\.\/\.\.\/browser-extension\/rail\.js'/);
});
