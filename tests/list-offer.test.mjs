import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { emptyDetail, listAdd } from '../src/list-offer.mjs';

test('an empty projects list does not offer to create a project', () => {
  assert.equal(listAdd('projects'), null);
  assert.equal(emptyDetail('projects', false), 'Saved projects show up here.');
  assert.equal(emptyDetail('projects', false).toLowerCase().includes('create'), false);
});

test('a narrowed projects list still has no add action', () => {
  assert.equal(listAdd('projects'), null);
  assert.equal(emptyDetail('projects', true), 'Try a different name or tool.');
});

test('the chat list still offers to save a chat', () => {
  assert.deepEqual(listAdd('find'), { type: 'chat', label: 'Save chat', emptyLabel: 'Save your first chat' });
  assert.equal(emptyDetail('find', false), 'Save a conversation link to find it here later.');
  assert.equal(emptyDetail('find', true), 'Try a different name or tool.');
});

test('the bots filter does not offer to save a chat', () => {
  assert.equal(listAdd('find', 'bot'), null);
  assert.equal(emptyDetail('find', false, 'bot'), 'Saved bots show up here.');
  assert.equal(emptyDetail('find', true, 'bot'), 'Try a different name or tool.');
});

test('the panel never calls showAdd for a project', () => {
  const source = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  assert.equal(/showAdd\(\s*['"]project['"]\s*\)/.test(source), false);
  assert.equal(/showAdd\(\s*view\s*===\s*['"]projects['"]/.test(source), false);
  assert.equal(source.includes('New project'), false);
  assert.equal(source.includes('Create a project and bring its chats together.'), false);
  assert.equal(source.includes('listAdd(view,scope)'), true);
  assert.equal(source.includes('emptyDetail(view,'), true);
  const chats = source.indexOf("['chat','Chats'");
  const projects = source.indexOf("['project','Projects'");
  const bots = source.indexOf("['bot','Bots'");
  assert.ok(chats > 0 && projects > chats && bots > projects);
});
