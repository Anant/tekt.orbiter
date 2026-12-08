import test from 'node:test';
import assert from 'node:assert/strict';
import { menuPosition, rowMenu } from '../src/row-menu.mjs';

test('a chat offers copy name, copy link, go to source, and pin', () => {
  const actions = rowMenu({ title: 'Robot arm', url: 'https://claude.ai/chat/abc', pinned: false });
  assert.deepEqual(actions.map(action => action.label), ['Copy name', 'Copy link', 'Go to source', 'Pin']);
  assert.equal(actions[0].text, 'Robot arm');
  assert.equal(actions[1].text, 'https://claude.ai/chat/abc');
  assert.equal(actions[1].disabled, false);
  assert.equal(actions[2].disabled, false);
});

test('a project without a link cannot copy or open one, and a pin toggles', () => {
  const actions = rowMenu({ title: 'Firmware', url: '', pinned: true });
  assert.equal(actions.find(action => action.id === 'copy-link').disabled, true);
  assert.equal(actions.find(action => action.id === 'open').disabled, true);
  assert.equal(actions.find(action => action.id === 'pin').label, 'Unpin');
});

test('the menu stays inside the window when the click is on the edge', () => {
  assert.deepEqual(menuPosition(900, 700, 400, 300), { x: 212, y: 124 });
  assert.deepEqual(menuPosition(2, 2, 800, 600), { x: 8, y: 8 });
});
