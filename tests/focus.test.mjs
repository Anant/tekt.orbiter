import test from 'node:test';
import assert from 'node:assert/strict';
import { dismissEscape, escapeStep, filterWantsFocus, findShortcut, focusFilter, pillIsVisible, searchScopeShortcut } from '../src/focus.mjs';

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

test('Find is ctrl or cmd K, and extra modifiers are a different chord', () => {
  assert.equal(findShortcut({ ctrlKey: true, key: 'k' }), true);
  assert.equal(findShortcut({ metaKey: true, key: 'K' }), true);
  assert.equal(findShortcut({ ctrlKey: true, shiftKey: true, key: 'k' }), false);
  assert.equal(findShortcut({ ctrlKey: true, altKey: true, key: 'k' }), false);
  assert.equal(findShortcut({ metaKey: true, shiftKey: true, key: 'k' }), false);
  assert.equal(findShortcut({ ctrlKey: true, key: 'k', repeat: true }), false);
  assert.equal(findShortcut({ ctrlKey: true, key: 'k' }, true), false);
});

test('ctrl or cmd shift space, c, p, and b choose all, chats, projects, and bots', () => {
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'Space', key: ' ' }), 'all');
  assert.equal(searchScopeShortcut({ metaKey: true, shiftKey: true, code: 'KeyC', key: 'c' }), 'chat');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'KeyP', key: 'P' }), 'project');
  assert.equal(searchScopeShortcut({ metaKey: true, shiftKey: true, code: 'KeyB', key: 'b' }), 'bot');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, altKey: true, code: 'KeyC', key: 'c' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, code: 'KeyC', key: 'c' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'KeyC', key: 'c', repeat: true }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'KeyB', key: 'b', repeat: true }), null);
  assert.equal(searchScopeShortcut(null), null);
});

test('c, p, and b follow the typed letter, and a dialog keeps the chord', () => {
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'C', code: 'KeyI' }), 'chat');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'p', code: 'KeyL' }), 'project');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'B', code: 'KeyN' }), 'bot');
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'j', code: 'KeyC' }), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'c', code: 'KeyC' }, true), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, key: 'b', code: 'KeyB' }, true), null);
  assert.equal(searchScopeShortcut({ ctrlKey: true, shiftKey: true, code: 'Space', key: ' ' }, true), null);
});

test('focusFilter ignores a missing box', () => {
  assert.doesNotThrow(() => focusFilter(null));
});

test('a held Escape is one press, not a walk through every level', () => {
  assert.equal(dismissEscape({ key: 'Escape' }), true);
  assert.equal(dismissEscape({ key: 'Escape', repeat: true }), false);
  assert.equal(dismissEscape({ key: 'Escape', isComposing: true }), false);
  assert.equal(dismissEscape({ key: 'Escape', altKey: true }), false);
  assert.equal(dismissEscape({ key: 'Escape', ctrlKey: true }), false);
  assert.equal(dismissEscape({ key: 'Escape', metaKey: true }), false);
  assert.equal(dismissEscape({ key: 'Enter' }), false);
  assert.equal(dismissEscape(null), false);
});

// The caret is in the search field. That is not its own step: the field is simply open.
const searching = {
  modal: false,
  remove: false,
  project: false,
  searchOpen: true,
  query: 'robot arm',
  panelOpen: true,
  held: false,
  hidden: false,
  native: true,
  hovered: false,
  focused: false,
};

test('escape clears the search, then hides it, then hides the pill', () => {
  const cleared = escapeStep(searching);
  assert.equal(cleared.action, 'clear-search');
  assert.equal(cleared.state.query, '');
  assert.equal(cleared.state.panelOpen, true);
  assert.equal(cleared.state.held, false);

  const searchHidden = escapeStep(cleared.state);
  assert.equal(searchHidden.action, 'hide-search');
  assert.equal(searchHidden.state.panelOpen, false);
  assert.equal(searchHidden.state.searchOpen, false);
  assert.equal(searchHidden.state.held, true);
  assert.equal(pillIsVisible(searchHidden.state), true);

  const pillHidden = escapeStep(searchHidden.state);
  assert.equal(pillHidden.action, 'hide-pill');
  assert.equal(pillHidden.state.held, false);
  assert.equal(pillHidden.state.hidden, true);
  assert.equal(pillIsVisible(pillHidden.state), false);
  assert.equal(pillIsVisible({ ...pillHidden.state, hovered: true }), false);
  assert.equal(escapeStep(pillHidden.state).action, 'none');
});

test('the same order applies while the search field is focused', () => {
  const typed = escapeStep(searching);
  assert.equal(typed.action, 'clear-search');
  const empty = escapeStep({ ...searching, query: '' });
  assert.equal(empty.action, 'hide-search');
  assert.equal(empty.state.held, true);
  assert.notEqual(empty.action, 'hide-pill');
  assert.equal(escapeStep(empty.state).action, 'hide-pill');
});

test('an empty search skips the clear, and a blank query still counts as text', () => {
  assert.equal(escapeStep({ ...searching, query: '' }).action, 'hide-search');
  assert.equal(escapeStep({ ...searching, query: ' ' }).action, 'clear-search');
});

test('a dialog or an open project closes before the search changes', () => {
  const modal = escapeStep({ ...searching, modal: true, remove: true });
  assert.equal(modal.action, 'close-modal');
  assert.equal(modal.state.query, 'robot arm');
  assert.equal(escapeStep({ ...searching, remove: true }).action, 'close-remove');
  const project = escapeStep({ ...searching, project: true, searchOpen: false });
  assert.equal(project.action, 'close-project');
  assert.equal(project.state.query, 'robot arm');
  assert.equal(project.state.panelOpen, true);
  assert.equal(escapeStep({ ...project.state, project: false, searchOpen: true }).action, 'clear-search');
});

test('a query that is not on screen does not take the press', () => {
  const settings = escapeStep({ ...searching, searchOpen: false });
  assert.equal(settings.action, 'hide-search');
  assert.equal(settings.state.query, 'robot arm');
  assert.equal(settings.state.held, true);
});

test('a resting pill stays hidden, and hover or focus shows it again after Escape', () => {
  assert.equal(escapeStep({ ...searching, searchOpen: false, panelOpen: false, query: '' }).action, 'none');
  const hovered = escapeStep({ ...searching, searchOpen: false, panelOpen: false, query: '', hovered: true });
  assert.equal(hovered.action, 'hide-pill');
  assert.equal(pillIsVisible({ ...hovered.state, hovered: true, focused: true }), true);
  assert.equal(pillIsVisible({ ...hovered.state, hidden: false, hovered: true }), true);
  assert.equal(pillIsVisible({ panelOpen: false, held: false, hidden: false, native: false, hovered: false, focused: false }), true);
});
