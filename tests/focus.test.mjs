import test from 'node:test';
import assert from 'node:assert/strict';
import { filterWantsFocus, focusFilter, searchScopeShortcut } from '../src/focus.mjs';

const open = (view, extra = {}) => filterWantsFocus({ expanded: true, view, projectOpen: false, dialogOpen: false, ...extra });

test('Find and Projects want the caret when the panel is open', () => {
  assert.equal(open('find'), true);
  assert.equal(open('projects'), true);
});

test('a collapsed panel, a project, a dialog, or another view does not', () => {
  assert.equal(open('find', { expanded: false }), false);
  assert.equal(open('find', { projectOpen: true }), false);
  assert.equal(open('projects', { dialogOpen: true }), false);
  assert.equal(open('new'), false);
  assert.equal(open('settings'), false);
});

test('an existing filter is selected and an empty one is only focused', () => {
  const calls = [];
  const input = {
    value: 'orbit',
    focus(options) { calls.push(['focus', options]); },
    setSelectionRange(start, end) { calls.push(['select', start, end]); },
  };
  focusFilter(input);
  assert.deepEqual(calls, [['focus', { preventScroll: true }], ['select', 0, 5]]);

  const empty = { value: '', focus() { calls.push('empty'); }, setSelectionRange() { calls.push('nope'); } };
  focusFilter(empty);
  assert.deepEqual(calls.at(-1), 'empty');
  assert.equal(calls.includes('nope'), false);
});

test('ctrl or cmd shift space, c, and p choose all, chats, and projects', () => {
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'Space', key: ' ' }), 'all');
  assert.equal(searchScopeShortcut({ metaKey: true, shiftKey: true, code: 'KeyC', key: 'c' }), 'chat');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'KeyP', key: 'P' }), 'project');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, altKey: true, code: 'KeyC', key: 'c' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, code: 'KeyC', key: 'c' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'KeyC', key: 'c', repeat: true }), null);
  assert.equal(searchScopeShortcut(null), null);
});

test('c and p follow the typed letter, and a dialog keeps the chord', () => {
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'C', code: 'KeyI' }), 'chat');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'p', code: 'KeyL' }), 'project');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'j', code: 'KeyC' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'c', code: 'KeyC' }, true), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'Space', key: ' ' }, true), null);
});

test('focusFilter ignores a missing box', () => {
  assert.doesNotThrow(() => focusFilter(null));
});
