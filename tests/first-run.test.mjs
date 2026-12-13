import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { CONNECT_SECTION, FIND_ACTION, firstRunCue } from '../src/first-run.mjs';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');

test('an empty index says nothing is saved and offers start or import', () => {
  const cue = firstRunCue(0, true);
  assert.equal(cue.ready, true);
  assert.equal(cue.empty, true);
  assert.equal(cue.status, '0 saved conversations yet');
  assert.equal(cue.findLabel, '');
  assert.deepEqual(cue.paths.map(path => path.label), [
    'Start a new chat',
    'Import existing chats with Orbiter Link',
  ]);
  assert.equal(cue.paths[0].view, 'new');
  assert.equal(cue.paths[1].view, 'settings');
  assert.equal(cue.paths[1].section, CONNECT_SECTION);
  assert.equal(cue.paths[1].section, 'pairing');
});

test('a saved index names the count and points at Find', () => {
  const one = firstRunCue(1);
  assert.equal(one.empty, false);
  assert.equal(one.status, '1 saved conversation');
  assert.equal(one.findLabel, `1 saved conversation. ${FIND_ACTION}.`);
  assert.deepEqual(one.paths, []);
  const many = firstRunCue(12, true);
  assert.equal(many.status, '12 saved conversations');
  assert.equal(many.findLabel, '12 saved conversations. Open Find.');
});

test('the cue stays quiet until the index has been read, and a bad count is an error', () => {
  const pending = firstRunCue(0, false);
  assert.equal(pending.ready, false);
  assert.equal(pending.status, '');
  assert.equal(pending.status.includes('0 saved'), false);
  for (const count of [-1, 1.5, Number.NaN, '0']) {
    assert.throws(() => firstRunCue(count, true), /not a whole number/);
  }
  assert.throws(() => firstRunCue(0, 'yes'), /not true or false/);
});

test('New chat renders the cue and keeps the provider grid', () => {
  const app = read('../src/App.tsx');
  assert.equal(app.includes("from './first-run.mjs'"), true);
  assert.equal(app.includes("import './first-run.css'"), true);
  const branch = app.split(":view==='new'?(()=>")[1].split(":view==='settings'")[0];
  assert.match(branch, /firstRunCue\(data\.items\.length,\s*ready\)/);
  assert.match(branch, /className="first-run"/);
  assert.match(branch, /navigate\('settings'\)/);
  assert.match(branch, /navigate\('find'\)/);
  assert.match(branch, /className="provider-grid"/);
  assert.match(branch, /bring\.section/);
  assert.equal(branch.includes('0 saved conversations yet'), false);
});

test('the quickstart is three steps, with the unsigned warning and no terminal on that path', () => {
  const install = read('../INSTALL.md');
  const readme = read('../README.md');
  const installStart = install.split('## Download')[0];
  const readmeStart = readme.split('## Start here')[1].split('## Download')[0];
  for (const start of [installStart, readmeStart]) {
    assert.match(start, /Install the desktop app/);
    assert.match(start, /Connect Orbiter Link/);
    assert.match(start, /Import your existing chats/);
    assert.match(start, /More info/);
    assert.match(start, /Run anyway/);
    assert.match(start, /Open Anyway/);
    assert.match(start, /0 saved conversations yet/);
    assert.match(start, /new-chat-empty\.png/);
    assert.match(start, /new-chat-saved\.png/);
    assert.equal(/```|curl |xattr |iex|powershell/i.test(start), false);
  }
  assert.equal(/[0-9a-f]{64}/.test(install), false);
  assert.equal(/[0-9a-f]{64}/.test(readme), false);
});
