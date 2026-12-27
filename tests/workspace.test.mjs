import test from 'node:test';
import assert from 'node:assert/strict';
import { canonical, isToken, mergeWorkspace, previewCaption, sourceCaption, stickBackend, tokenInHash, watchChanges } from '../src/workspace.mjs';

const chat = (id, extra = {}) => ({
  id,
  type: 'chat',
  title: `Title ${id}`,
  provider: 'claude',
  url: `https://claude.ai/chat/${id}`,
  folder: '',
  note: '',
  pinned: false,
  updated: 4,
  projectId: '',
  ...extra,
});

const settings = { grok: true, compact: false, robot: true };

test('a pin is a change even when the title and the time are not', () => {
  const before = { items: [chat('c1')], settings };
  const after = { items: [chat('c1', { pinned: true })], settings };
  const change = watchChanges(before, after);
  assert.equal(change.items.length, 1);
  assert.equal(change.items[0].pinned, true);
  assert.deepEqual(change.removed, []);
  assert.equal(change.settings, undefined);
  assert.notEqual(canonical(before.items[0]), canonical(after.items[0]));
});

test('a deletion is reported when the workspace becomes empty', () => {
  const before = { items: [chat('c1'), chat('c2', { note: 'kept' })], settings };
  const after = { items: [], settings };
  const change = watchChanges(before, after);
  assert.deepEqual(change.items, []);
  assert.deepEqual(change.removed, ['c1', 'c2']);
});

test('a settings change is reported with the entries', () => {
  const before = { items: [chat('c1')], settings };
  const after = { items: [chat('c1')], settings: { ...settings, robot: false } };
  const change = watchChanges(before, after);
  assert.deepEqual(change.items, []);
  assert.equal(change.settings.robot, false);
});

test('an untouched pin on the server is not overwritten by a stale copy', () => {
  const baseline = { items: [chat('c1'), chat('c2')], settings };
  const local = { items: [chat('c1', { note: 'from here' }), chat('c2')], settings };
  const fresh = { items: [chat('c1', { pinned: true }), chat('c2', { folder: 'lab' })], settings: { ...settings, compact: true } };
  const merged = mergeWorkspace(baseline, local, fresh, []);
  assert.equal(merged.items.length, 1);
  assert.equal(merged.items[0].id, 'c1');
  assert.equal(merged.items[0].note, 'from here');
  assert.equal(merged.items[0].pinned, true);
  assert.deepEqual(merged.settings, {});
  assert.deepEqual(merged.removed, []);
});

test('opening a chat the other window deleted does not bring it back', () => {
  const baseline = { items: [chat('keep'), chat('gone')], settings };
  const local = { items: [chat('keep'), chat('gone', { updated: 50, title: 'Renamed' })], settings };
  const fresh = { items: [chat('keep', { pinned: true })], settings };
  const merged = mergeWorkspace(baseline, local, fresh, []);
  assert.deepEqual(merged.items, []);
  assert.deepEqual(merged.removed, []);
});

test('a launcher switch keeps the other window\'s switch', () => {
  const baseApps = { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true };
  const baseline = { items: [], settings: { ...settings, apps: baseApps, defaultApp: '', grok: true } };
  const local = { items: [], settings: { ...settings, apps: { ...baseApps, gemini: false }, defaultApp: '', grok: true } };
  const fresh = { items: [], settings: { ...settings, apps: { ...baseApps, copilot: false }, defaultApp: 'copilot', grok: true } };
  const merged = mergeWorkspace(baseline, local, fresh, []);
  assert.equal(merged.settings.apps.gemini, false);
  assert.equal(merged.settings.apps.copilot, false);
  assert.equal(merged.settings.apps.claude, true);
  assert.equal(merged.settings.grok, true);
  assert.equal(merged.settings.defaultApp, '');
});

test('a new entry is sent, and a changed setting is the only setting sent', () => {
  const baseline = { items: [chat('c1')], settings };
  const created = chat('new', { updated: 9 });
  const local = { items: [chat('c1'), created], settings: { ...settings, robot: false } };
  const fresh = { items: [chat('c1')], settings };
  const merged = mergeWorkspace(baseline, local, fresh, []);
  assert.deepEqual(merged.items.map(item => item.id), ['new']);
  assert.deepEqual(merged.settings, { robot: false });
});

test('the first backend sticks when the service later disappears or appears', () => {
  const access = { port: 41489, token: 'ab'.repeat(32) };
  const http = stickBackend(null, access, false);
  assert.deepEqual(http, { kind: 'http', ...access });
  assert.deepEqual(stickBackend(http, null, false), http);
  assert.deepEqual(stickBackend({ kind: 'browser' }, access, false), { kind: 'browser' });
  assert.deepEqual(stickBackend(null, null, true), { kind: 'ipc' });
  assert.deepEqual(stickBackend(null, null, false), { kind: 'browser' });
});

test('the preview says which store it is using, and leaves a caption someone else wrote', () => {
  assert.equal(sourceCaption('http'), 'Reading the workspace from Orbiter on this computer.');
  assert.match(sourceCaption('browser'), /not running/);
  assert.equal(sourceCaption('ipc'), '');
  const stock = 'The floating companion runs in the desktop app.';
  assert.equal(previewCaption('http', stock), sourceCaption('http'));
  assert.equal(previewCaption('browser', stock), sourceCaption('browser'));
  assert.equal(previewCaption('http', 'A different caption.'), 'A different caption.');
});

test('the preview says when Orbiter is running and it has no token', () => {
  assert.match(sourceCaption('browser', true), /running but this page has no valid token/);
  assert.equal(sourceCaption('http', true), sourceCaption('http'));
});

test('only a whole pairing token is read from the address', () => {
  const token = 'ab'.repeat(32);
  assert.equal(tokenInHash(`#token=${token}`), token);
  for (const hash of ['', '#', '#token=', `#token=${token}ab`, `#${token}`, `#token=${'zz'.repeat(32)}`]) assert.equal(tokenInHash(hash), null, hash);
  assert.equal(isToken(null), false);
});
