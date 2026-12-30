import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  continueThreads, defersEnter, homeTiles, isNewTabPage,
  keyboardAction, linkTarget, moveProvider, projectNoun, providerOrder, relativeTime, tileRows,
} from '../browser-extension/search-home.js';

const catalog = [
  { id: 'claude', name: 'Claude', url: 'https://claude.ai/new' },
  { id: 'chatgpt', name: 'ChatGPT', url: 'https://chatgpt.com/' },
  { id: 'grok', name: 'Grok', url: 'https://grok.com/' },
  { id: 'gemini', name: 'Gemini', url: 'https://gemini.google.com/app' },
  { id: 'copilot', name: 'Copilot', url: 'https://copilot.com/' },
];

const now = Date.parse('2026-12-29T20:00:00Z');
const ago = minutes => now - minutes * 60_000;

test('tile rows keep four most recently updated items and compact times', () => {
  const rows = tileRows([
    { id: 'a', title: 'Old', updated: ago(90) },
    { id: 'b', title: 'Newest', updated: ago(12) },
    { id: 'c', title: 'Mid', updated: ago(40) },
    { id: 'd', title: 'Hour', updated: ago(60) },
    { id: 'e', title: 'Day', updated: ago(60 * 26) },
  ]);
  assert.deepEqual(rows.map(row => row.id), ['b', 'c', 'd', 'a']);
  assert.equal(relativeTime(ago(12), now, true), '12m');
  assert.equal(relativeTime(ago(12), now, false), '12 min ago');
  assert.equal(relativeTime(ago(180), now, true), '3h');
  assert.equal(projectNoun('gemini'), 'Gems');
  assert.equal(projectNoun('claude'), 'Projects');
});

test('continue is the three most recent chats across providers, not pin order', () => {
  const picked = continueThreads([
    { id: 'p', type: 'project', title: 'Folder', updated: ago(1) },
    { id: 'c1', type: 'chat', title: 'One', provider: 'claude', updated: ago(5) },
    { id: 'c2', type: 'chat', title: 'Two', provider: 'grok', updated: ago(2) },
    { id: 'c3', type: 'chat', title: 'Three', provider: 'gemini', updated: ago(9) },
    { id: 'c4', type: 'chat', title: 'Four', provider: 'copilot', updated: ago(20) },
  ]);
  assert.deepEqual(picked.map(row => row.id), ['c2', 'c1', 'c3']);
});

test('saved order is kept, unknown ids drop, and missing providers append', () => {
  assert.deepEqual(providerOrder(['gemini', 'nope', 'claude'], catalog),
    ['gemini', 'claude', 'chatgpt', 'grok', 'copilot']);
  assert.deepEqual(moveProvider(['claude', 'chatgpt', 'grok'], 'chatgpt', -1),
    ['chatgpt', 'claude', 'grok']);
});

test('home tiles collapse never-connected providers and keep signed-out and indexing ones', () => {
  const model = homeTiles({
    catalog,
    order: ['chatgpt', 'claude', 'grok', 'gemini', 'copilot'],
    chats: {
      claude: [{ id: 'c', type: 'chat', title: 'Onboarding', updated: ago(12), provider: 'claude' }],
      grok: [{ id: 'g', type: 'chat', title: 'Last sync', updated: ago(120), provider: 'grok' }],
    },
    projects: {
      claude: [{ id: 'p', type: 'project', title: 'Lifecycle', updated: ago(180), provider: 'claude' }],
    },
    importState: {
      running: true,
      provider: 'Copilot chats',
      at: ago(8),
      problems: ['Grok chats: Open grok.com, sign in, and try again.'],
    },
    now,
  });
  assert.deepEqual(model.tiles.map(tile => tile.provider.id), ['claude', 'grok', 'copilot']);
  assert.equal(model.tiles[1].signedOut, true);
  assert.equal(model.tiles[2].indexing, true);
  assert.deepEqual(model.disconnected.map(provider => provider.id), ['chatgpt', 'gemini']);
  assert.equal(model.continue[0].id, 'c');
});

test('keyboard focuses, moves, resumes, opens a background tab, clears, and jumps', () => {
  const press = (key, extra = {}) => keyboardAction({ key, ...extra }, {
    mode: extra.mode ?? 'home', inField: extra.inField ?? false, tileCount: 5, resultCount: 3, selected: extra.selected ?? -1,
  });
  assert.deepEqual(press('/'), { type: 'focus' });
  assert.equal(press('/', { inField: true }), null);
  assert.deepEqual(press('Escape'), { type: 'clear' });
  assert.deepEqual(press('ArrowDown', { selected: -1 }), { type: 'move', selected: 0 });
  assert.deepEqual(press('ArrowUp', { selected: 0 }), { type: 'move', selected: 0 });
  assert.deepEqual(press('Enter'), { type: 'resume' });
  assert.deepEqual(press('Enter', { ctrlKey: true }), { type: 'open-background' });
  assert.deepEqual(press('Enter', { metaKey: true }), { type: 'open-background' });
  assert.deepEqual(press('2'), { type: 'jump', index: 1 });
  assert.equal(press('2', { inField: true }), null);
  assert.equal(press('6'), null);
  assert.deepEqual(keyboardAction({ key: 'ArrowDown' }, { mode: 'search', resultCount: 3, selected: 0 }),
    { type: 'move', selected: 1 });
});

test('the browser new tab is search.html, and Open full search stays a separate page', () => {
  const override = { chrome_url_overrides: { newtab: 'search.html' } };
  assert.equal(isNewTabPage({ href: 'chrome-extension://id/search.html' }, override), true);
  assert.equal(isNewTabPage({ href: 'chrome-extension://id/search.html?full=1' }, override), false);
  assert.equal(isNewTabPage({ href: 'chrome-extension://id/search.html?newtab=1' }, { name: 'Orbiter Link' }), true);
  assert.equal(isNewTabPage({ href: 'chrome-extension://id/search.html' }, { name: 'Orbiter Link' }), false);
  assert.equal(linkTarget(true), '_self');
  assert.equal(linkTarget(false), '_blank');
});

test('Enter stays with a focused button or link', () => {
  const field = { tag: 'textarea' };
  assert.equal(defersEnter(field, field), false);
  assert.equal(defersEnter({ tag: 'button' }, field), true);
  assert.equal(defersEnter({ tagName: 'A' }, field), true);
  assert.equal(defersEnter({ tag: 'article' }, field), false);
});

test('Orbiter Link overrides the new tab and does not talk to another add-on', () => {
  const main = JSON.parse(readFileSync(new URL('../browser-extension/manifest.json', import.meta.url)));
  assert.equal(main.chrome_url_overrides.newtab, 'search.html');
  assert.equal(main.externally_connectable, undefined);
  assert.equal(main.name, 'Orbiter Link');
});
