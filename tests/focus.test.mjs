import test from 'node:test';
import assert from 'node:assert/strict';
import { filterWantsFocus, focusFilter } from '../src/focus.mjs';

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

test('focusFilter ignores a missing box', () => {
  assert.doesNotThrow(() => focusFilter(null));
});
