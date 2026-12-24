import test from 'node:test';
import assert from 'node:assert/strict';
import { allSearchOpen } from '../src/summon-state.mjs';

const all = { expanded: true, view: 'find', scope: 'all', project: null };

test('a summon leaves All search open, which is the second press that hides', () => {
  assert.equal(allSearchOpen(all), true);
});

test('summon then Projects, Settings, New chat, a project, or another scope is not All search', () => {
  const left = [
    ['Projects', { view: 'projects', scope: 'project' }],
    ['Settings', { view: 'settings' }],
    ['New chat', { view: 'new' }],
    ['an open project', { project: { id: 'firmware' } }],
    ['Chats', { scope: 'chat' }],
    ['Projects scope', { view: 'projects', scope: 'project' }],
    ['Bots', { scope: 'bot' }],
    ['a collapsed panel', { expanded: false }],
    ['an idle voice drawer over Find', { drawer: true }],
  ];
  for (const [name, patch] of left) {
    assert.equal(allSearchOpen({ ...all, ...patch }), false, name);
  }
});

test('a missing screen is not All search', () => {
  assert.equal(allSearchOpen(), false);
  assert.equal(allSearchOpen(null), false);
  assert.equal(allSearchOpen({ expanded: true, view: 'find', scope: 'all' }), true);
});
