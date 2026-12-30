import test from 'node:test';
import assert from 'node:assert/strict';
import { menuActions, menuBox, menuPosition, nextMenuIndex, rowMenu, tabNeighbor } from '../src/row-menu.mjs';

test('a chat offers copy name, copy link, go to source, open in, and pin', () => {
  const actions = rowMenu({ title: 'Robot arm', url: 'https://claude.ai/chat/abc', pinned: false });
  assert.deepEqual(actions.map(action => action.label), ['Copy name', 'Copy link', 'Go to source', 'Prime with…', 'Open in…', 'Use as context', 'Pin']);
  assert.equal(rowMenu({ title: 'Robot arm', url: 'https://claude.ai/chat/abc', pinned: false }, { context: true }).find(action => action.id === 'context').label, 'Remove from context');
  assert.equal(actions[0].text, 'Robot arm');
  assert.equal(actions[1].text, 'https://claude.ai/chat/abc');
  assert.equal(actions[1].disabled, false);
  assert.equal(actions[2].disabled, false);
  assert.equal(actions.find(action => action.id === 'open-in').disabled, false);
});

test('a project without a link cannot copy or open one, and a pin toggles', () => {
  const actions = rowMenu({ title: 'Firmware', url: '', pinned: true });
  assert.equal(actions.find(action => action.id === 'copy-link').disabled, true);
  assert.equal(actions.find(action => action.id === 'open').disabled, true);
  assert.equal(actions.find(action => action.id === 'open-in').disabled, true);
  assert.equal(actions.find(action => action.id === 'pin').label, 'Unpin');
});

test('open in lists the same browsers, and only once the list is open', () => {
  const item = { title: 'Robot arm', url: 'https://claude.ai/chat/abc', pinned: false };
  const options = [
    { id: '', label: 'System default' },
    { id: 'Brave', label: 'Work laptop (Brave)' },
    { id: 'Firefox', label: 'Firefox' },
  ];
  const closed = menuActions(item, { openIn: false, options });
  assert.equal(closed.some(action => action.choice), false);
  const open = menuActions(item, { openIn: true, options });
  assert.deepEqual(open.filter(action => action.choice).map(action => action.label), options.map(option => option.label));
  assert.deepEqual(open.filter(action => action.choice).map(action => action.browser), ['', 'Brave', 'Firefox']);
  assert.equal(open.findIndex(action => action.id === 'open-in') + 1, open.findIndex(action => action.choice));
  const nowhere = menuActions({ title: 'Firmware', url: '', pinned: false }, { openIn: true, options });
  assert.equal(nowhere.some(action => action.choice), false);
  assert.equal(menuBox(5).width, 220);
  assert.ok(menuBox(8).height > menuBox(5).height);
  const capped = menuBox(20, 250);
  assert.equal(capped.height, 234);
  assert.ok(capped.height < menuBox(20).height);
  const preview = menuActions(item, { openIn: true, options, native: false });
  assert.equal(preview.find(action => action.browser === '').disabled, false);
  assert.equal(preview.find(action => action.browser === 'Firefox').disabled, true);
  assert.match(preview.find(action => action.browser === 'Firefox').title, /desktop app/);
});

test('the menu stays inside the window when the click is on the edge', () => {
  assert.deepEqual(menuPosition(900, 700, 400, 300), { x: 212, y: 124 });
  assert.deepEqual(menuPosition(2, 2, 800, 600), { x: 8, y: 8 });
});

test('a menu opened in a wide window is pulled back when the window shrinks', () => {
  const opened = menuPosition(322, 40, 510, 700);
  assert.deepEqual(opened, { x: 322, y: 40 });
  const shrunk = menuPosition(opened.x, opened.y, 330, 700);
  assert.equal(shrunk.x, 142);
  assert.ok(shrunk.x + 180 <= 330 - 8);
});

test('tab moves from the row to the next control and does not land on a menu item', () => {
  const row = { id: 'row' };
  const pin = { id: 'pin' };
  const settings = { id: 'settings' };
  const order = [row, pin, settings];
  assert.equal(tabNeighbor(row, order, false), pin);
  assert.equal(tabNeighbor(pin, order, true), row);
  assert.equal(tabNeighbor(settings, order, false), null);
  assert.equal(tabNeighbor({ id: 'copy' }, order, false), null);
});

test('arrow keys move among enabled actions and skip a missing link', () => {
  const actions = rowMenu({ title: 'Firmware', url: '', pinned: false });
  assert.equal(nextMenuIndex(actions, -1, 'ArrowDown'), 0);
  assert.equal(nextMenuIndex(actions, 0, 'ArrowDown'), 5);
  assert.equal(nextMenuIndex(actions, 5, 'ArrowDown'), 6);
  assert.equal(nextMenuIndex(actions, 6, 'ArrowDown'), 0);
  assert.equal(nextMenuIndex(actions, 0, 'ArrowUp'), 6);
  assert.equal(nextMenuIndex(actions, -1, 'ArrowUp'), 6);
  assert.equal(nextMenuIndex(actions, 6, 'Home'), 0);
  assert.equal(nextMenuIndex(actions, 0, 'End'), 6);
  assert.equal(nextMenuIndex(actions, 0, 'Enter'), null);
});
