import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { canonicalKey, chatsOfShelf, filingMember, groupProjectMatches, virtualShelves } from '../src/virtual-projects.mjs';
import { searchItems } from '../src/providers.mjs';

const project = (id, title, provider, extra = {}) => ({
  id, type: 'project', title, provider, url: '', folder: '', note: '', pinned: false, updated: extra.updated ?? 1, ...extra,
});
const chat = (id, title, provider, projectId, extra = {}) => ({
  id, type: 'chat', title, provider, url: `https://example.test/${id}`, folder: '', note: '', pinned: false, updated: extra.updated ?? 1, projectId, ...extra,
});

test('canonical keys trim, fold case, keep slash paths, and keep a leading-dot shelf', () => {
  assert.equal(canonicalKey('  .Inbox  '), '.inbox');
  assert.equal(canonicalKey('.inbox'), '.inbox');
  assert.equal(canonicalKey('Inbox'), 'inbox');
  assert.notEqual(canonicalKey('Inbox'), canonicalKey('.inbox'));
  assert.equal(canonicalKey('RD / Tekt / Arkitype'), 'rd/tekt/arkitype');
  assert.equal(canonicalKey('rd/tekt/arkitype'), 'rd/tekt/arkitype');
  assert.equal(canonicalKey('Mini bot firmware'), 'mini-bot-firmware');
  assert.equal(canonicalKey('.projects'), '.projects');
  assert.equal(canonicalKey(''), '');
});

test('same canonical name on two providers is one virtual project listing chats from both', () => {
  const items = [
    project('claude-inbox', '.inbox', 'claude', { updated: 2, accountId: 'org-aaaa' }),
    project('chatgpt-inbox', '.Inbox', 'chatgpt', { updated: 3, accountId: 'acct-bbbb' }),
    project('plain', 'Inbox', 'claude', { updated: 1 }),
    chat('c1', 'Standup notes', 'claude', 'claude-inbox', { updated: 4 }),
    chat('c2', 'Vendor mail', 'chatgpt', 'chatgpt-inbox', { updated: 5 }),
    chat('c3', 'Unrelated', 'claude', 'plain', { updated: 6 }),
  ];
  const shelves = virtualShelves(items.filter(item => item.type === 'project'));
  const inbox = shelves.find(shelf => shelf.key === '.inbox');
  assert.ok(inbox, 'leading-dot .inbox is a shelf without a special case');
  assert.deepEqual(inbox.members.map(member => member.id).sort(), ['chatgpt-inbox', 'claude-inbox']);
  assert.deepEqual(inbox.providers.sort(), ['chatgpt', 'claude']);
  assert.equal(shelves.some(shelf => shelf.key === 'inbox'), true);
  assert.equal(shelves.find(shelf => shelf.key === 'inbox').members.length, 1);
  assert.deepEqual(chatsOfShelf(items, inbox).map(item => item.id).sort(), ['c1', 'c2']);
});

test('Find lists chats filed under any member of a matching virtual key', () => {
  const items = [
    project('claude-inbox', '.inbox', 'claude'),
    project('chatgpt-inbox', '.inbox', 'chatgpt'),
    project('plain', 'Inbox', 'claude'),
    chat('c1', 'Standup notes', 'claude', 'claude-inbox'),
    chat('c2', 'Vendor mail', 'chatgpt', 'chatgpt-inbox'),
    chat('c3', 'Unrelated', 'claude', 'plain'),
  ];
  assert.deepEqual(searchItems(items, '.inbox', 'all', 'chat').map(item => item.id).sort(), ['c1', 'c2']);
  assert.equal(searchItems(items, '.inbox', 'all', 'chat').some(item => item.id === 'c3'), false);
  assert.equal(searchItems(items, '.inbox', 'claude', 'chat').map(item => item.id).join(), 'c1');
  assert.equal(virtualShelves(items.filter(item => item.type === 'project')).filter(shelf => shelf.key === '.inbox' || shelf.key === 'inbox').length, 2);
});

test('bots stay off virtual shelves, and a project that exists on one tool still appears', () => {
  const items = [
    project('solo', 'rd/tekt/arkitype', 'claude'),
    project('bot', '.inbox', 'grok', { tags: ['bot'] }),
  ];
  const shelves = virtualShelves(items);
  assert.deepEqual(shelves.map(shelf => shelf.key), ['rd/tekt/arkitype']);
  const grouped = groupProjectMatches([...items, chat('c1', 'Hi', 'claude', 'solo')]);
  assert.equal(grouped.shelves.length, 1);
  assert.equal(grouped.rest[0].id, 'bot');
});

test('a save files under the shelf member only when that choice is unique', () => {
  const shelf = virtualShelves([
    project('claude-inbox', '.inbox', 'claude', { updated: 2 }),
    project('chatgpt-inbox', '.inbox', 'chatgpt', { updated: 3 }),
  ])[0];
  assert.equal(filingMember(shelf, 'all'), null);
  assert.equal(filingMember(shelf, 'chatgpt').id, 'chatgpt-inbox');
  assert.equal(filingMember(shelf, 'claude').id, 'claude-inbox');
  const twoAccounts = virtualShelves([
    project('a', '.inbox', 'chatgpt', { updated: 2, accountId: 'one' }),
    project('b', '.inbox', 'chatgpt', { updated: 3, accountId: 'two' }),
  ])[0];
  assert.equal(filingMember(twoAccounts, 'chatgpt'), null);
});

test('an unpacked Link checkout loads the shelf helper from inside the extension', () => {
  for (const file of ['browser-extension/popup.js', 'browser-extension/search.js']) {
    const source = readSource(file);
    assert.match(source, /from '\.\/virtual-projects\.js'/);
    assert.doesNotMatch(source, /from '\.\.\/src\//);
  }
  assert.match(readSource('src/virtual-projects.mjs'), /browser-extension\/virtual-projects\.js/);
});
