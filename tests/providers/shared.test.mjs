import { MARKS as sharedMarks } from '../../browser-extension/providers/marks.js';
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { IMPORT_EPOCH, MARKS, NEW_CHATS, NOT_INDEXED, SCANNERS, SCAN_ORIGINS, accountKey, agreedChatSweep, rowsOf, asker as makeAsker, coverImport, findProviders, hasOrgGap, held, importSummary, markIncomplete, markOrgGap, scanOrigins, scannersFor, upgradeImportPending, upgradeImportStamp } from '../../browser-extension/providers.js';
import { scanner } from './_helpers.mjs';

test('an HTTP status becomes advice, and every request is recorded', async () => {
  const signIn = 'Open claude.ai, sign in, and try again.';
  const answers = { 401: /sign in, and try again/, 403: /sign in, and try again/, 429: /slow down/, 500: /came back as 500/ };
  for (const [status, expected] of Object.entries(answers)) {
    const trace = [];
    const ask = makeAsker(async () => ({ status: Number(status), data: {} }), trace, signIn);
    await assert.rejects(() => ask('https://claude.ai/api/organizations'), expected);
    assert.deepEqual(trace, [{ url: '/api/organizations', status: Number(status), held: 'empty object' }]);
  }
  // A page of HTML where JSON was expected is the shape a signed-out or challenged request takes.
  const trace = [];
  const html = makeAsker(async () => ({ status: 200, data: undefined }), trace, 'sign in');
  await assert.rejects(() => html('https://chatgpt.com/backend-api/conversations'), /did not return JSON/);
  assert.equal(trace[0].held, 'not JSON');
});

test('a report names the shape of what came back', () => {
  assert.equal(held({ items: [], total: 0 }), 'items|total');
  assert.equal(held([1, 2, 3]), 'array(3)');
  assert.equal(held(undefined), 'not JSON');
  assert.equal(held({}), 'empty object');
  assert.equal(held(null), 'null');
});

test('the extension can be granted every origin a scanner reads', () => {
  const manifest = JSON.parse(readFileSync(new URL('../../browser-extension/manifest.json', import.meta.url), 'utf8'));
  for (const origin of SCAN_ORIGINS) {
    assert.ok(manifest.optional_host_permissions.includes(origin), origin);
  }
});

test('an app that is off is not scanned, and a missing choice scans every app', () => {
  assert.deepEqual(scannersFor({ claude: true, chatgpt: true, grok: false }).map(entry => entry.id), [
    'claude-projects', 'claude-chats', 'chatgpt-projects', 'chatgpt-chats', 'gemini-gems', 'gemini-chats', 'copilot-agents', 'copilot-chats',
  ]);
  assert.deepEqual(scannersFor(null).map(entry => entry.id), SCANNERS.map(entry => entry.id));
  assert.equal(SCANNERS.every(entry => ['claude', 'chatgpt', 'grok', 'gemini', 'copilot'].includes(entry.provider)), true);
  assert.deepEqual(scanOrigins({ claude: true, chatgpt: true, grok: false, gemini: false, copilot: false }), [
    'https://claude.ai/*',
    'https://chatgpt.com/*',
  ]);
  assert.ok(scanOrigins(null).includes('wss://grok.com/*'));
  assert.deepEqual(findProviders({ claude: true, chatgpt: true, grok: false }, []).map(provider => provider.id), ['claude', 'chatgpt', 'gemini', 'copilot']);
  assert.deepEqual(findProviders({ claude: true, chatgpt: true, grok: false }, ['grok']).map(provider => provider.id), ['claude', 'chatgpt', 'gemini', 'copilot', 'grok']);
});

test('provider marks and the unindexed line stay in step with the desktop', () => {
  assert.equal(MARKS, sharedMarks);
  for (const provider of NEW_CHATS) assert.equal(typeof MARKS[provider.id], 'string');
  assert.equal(typeof MARKS['grok-bot'], 'string');
  assert.doesNotMatch(NOT_INDEXED, /Grok bots/);
  assert.match(NOT_INDEXED, /Project Coordinator/);
  assert.doesNotMatch(NOT_INDEXED, /Claude bots/);
  assert.match(NOT_INDEXED, /Gemini preset gems/);
  assert.match(NOT_INDEXED, /Copilot Pages and notebooks/);
});

test('each service reads its projects before its chats', () => {
  // A chat can only be filed under a project the service already has.
  assert.deepEqual(SCANNERS.map(entry => entry.id), [
    'claude-projects', 'claude-chats', 'chatgpt-projects', 'chatgpt-chats', 'grok-projects', 'grok-bots', 'grok-chats',
    'gemini-gems', 'gemini-chats', 'copilot-agents', 'copilot-chats',
  ]);
  assert.equal(scanner('grok-chats').sweeps, undefined);
  assert.equal(scanner('grok-projects').sweeps, undefined);
  assert.equal(scanner('grok-bots').sweeps, undefined);
  assert.equal(scanner('gemini-chats').sweeps, undefined);
  assert.equal(scanner('gemini-gems').sweeps, undefined);
  assert.equal(scanner('gemini-chats').confirm, undefined);
  assert.ok(SCANNERS.findIndex(entry => entry.id === 'grok-bots') < SCANNERS.findIndex(entry => entry.id === 'grok-chats'));
  assert.equal(scanner('copilot-chats').sweeps, undefined);
  assert.equal(scanner('copilot-chats').confirm, undefined);
  assert.equal(scanner('copilot-agents').sweeps, undefined);
  assert.equal(scanner('copilot-agents').confirm, undefined);
  assert.ok(SCANNERS.findIndex(entry => entry.id === 'copilot-agents') < SCANNERS.findIndex(entry => entry.id === 'copilot-chats'));
});

test('chat lists are swept only when two reads agree', () => {
  assert.equal(scanner('claude-chats').sweeps, undefined);
  assert.equal(scanner('chatgpt-chats').sweeps, undefined);
  assert.equal(scanner('grok-chats').sweeps, undefined);
  assert.equal(scanner('claude-chats').confirm, 'claude');
  assert.equal(scanner('chatgpt-chats').confirm, 'chatgpt');
  assert.equal(scanner('grok-chats').confirm, undefined);
  assert.deepEqual(scanner('claude-projects').sweeps, { provider: 'claude', type: 'project' });

  const capped = [{ id: 'b' }, { id: 'a' }];
  const cappedAgain = [{ id: 'a' }, { id: 'b' }];
  markIncomplete(capped);
  markIncomplete(cappedAgain);
  const stopped = agreedChatSweep('chatgpt', capped, cappedAgain);
  assert.equal(stopped.sweep, null);
  assert.match(stopped.reason, /stopped before the list ended/);
  assert.deepEqual(stopped.items.map(item => item.id), ['a', 'b']);

  const agreed = agreedChatSweep('grok', [{ id: 'b' }, { id: 'a' }], [{ id: 'a' }, { id: 'b' }]);
  assert.deepEqual(agreed.sweep, { provider: 'grok', type: 'chat' });
  assert.equal(agreed.reason, null);
  assert.deepEqual(agreed.items.map(item => item.id), ['a', 'b']);

  const shifted = agreedChatSweep('chatgpt', [{ id: 'a' }, { id: 'b' }], [{ id: 'a' }, { id: 'c' }]);
  assert.equal(shifted.sweep, null);
  assert.match(shifted.reason, /changed between two reads/);
  assert.deepEqual(shifted.items.map(item => item.id), ['a', 'c']);

  const short = agreedChatSweep('claude', [{ id: 'a' }], []);
  assert.equal(short.sweep, null);
  assert.match(short.reason, /empty/);
  assert.deepEqual(short.items.map(item => item.id), ['a']);

  const empty = agreedChatSweep('claude', [], []);
  assert.equal(empty.sweep, null);
  assert.equal(empty.reason, null);
});

test('a provider that did not run is still a section of the import report', () => {
  const trace = coverImport(SCANNERS, [
    { scanner: 'claude-chats', requests: [{ status: 200, url: '/api/organizations', held: 'array(1)' }] },
    { scanner: 'grok-chats', requests: [{ status: 200, url: '/rest/app-chat/conversations?pageSize=60', held: 'conversations' }] },
  ], scanner => `${scanner.label} was not called`);
  assert.deepEqual(trace.map(row => row.scanner), SCANNERS.map(entry => entry.id));
  for (const id of ['grok-projects', 'grok-bots', 'gemini-gems', 'gemini-chats', 'copilot-agents', 'copilot-chats']) {
    const section = trace.find(row => row.scanner === id);
    assert.equal(section.requests[0].status, 'skipped');
    assert.equal(section.requests[0].url, 'not called');
    assert.match(section.requests[0].held, /was not called/);
  }
  assert.equal(trace.find(row => row.scanner === 'claude-chats').requests[0].status, 200);
  const gap = [{ id: 'claude-a' }];
  markOrgGap(gap);
  assert.equal(hasOrgGap(gap), true);
  assert.equal(agreedChatSweep('claude', gap, gap).reason, null);
});

test('the import report names how many each list returned', () => {
  assert.equal(importSummary([
    { label: 'Claude chats', found: 12 },
    { label: 'Grok chats', found: 3 },
  ]), 'Claude chats 12, Grok chats 3');
  assert.equal(importSummary([]), '');
});

test('an upgrade catch-up reuses a stored pairing token and does not ask to pair again', () => {
  let saved = { token: 'abc' };
  assert.equal(upgradeImportPending(saved), true);
  assert.equal(upgradeImportPending({ token: 'abc', importEpoch: IMPORT_EPOCH }), false);
  assert.equal(upgradeImportPending({ importEpoch: undefined }), false);
  assert.equal(upgradeImportPending({ token: '' }), false);
  const signedOut = { running: false, grok: 'failed', problems: ['Grok chats: Open grok.com, sign in, and try again.'] };
  assert.equal(upgradeImportStamp(signedOut), false);
  assert.equal(upgradeImportPending(saved), true);
  const denied = { running: false, grok: 'blocked', problems: ['Grok bots: permission to read that list was not granted.'] };
  assert.equal(upgradeImportStamp(denied), false);
  assert.equal(upgradeImportStamp({ running: false, grok: 'off' }), true);
  assert.equal(upgradeImportStamp({ running: false, grok: 'done' }), true);
  saved = { token: 'abc', importEpoch: IMPORT_EPOCH };
  assert.equal(upgradeImportPending(saved), false);
  assert.equal(upgradeImportStamp({ running: false, error: 'Orbiter is not running.' }), false);
  assert.equal(upgradeImportStamp({ running: true, skipped: true }), false);
  assert.equal(upgradeImportStamp({ running: false, added: 1 }), false);
});

test('an account key is a provider id, never an email', () => {
  assert.equal(accountKey('acct-a'), 'acct-a');
  assert.equal(accountKey('user-abc-123'), 'user-abc-123');
  assert.equal(accountKey('owner@example.com'), '');
  assert.equal(accountKey(''), '');
});

test('a list is found wherever these services keep it', () => {
  assert.deepEqual(rowsOf([1]), [1]);
  assert.deepEqual(rowsOf({ items: [1] }), [1]);
  assert.deepEqual(rowsOf({ data: [2] }), [2]);
  assert.deepEqual(rowsOf({ conversations: [3] }), [3]);
  assert.deepEqual(rowsOf({ wrapped: [{ uuid: 'x' }] }), [{ uuid: 'x' }]);
  assert.equal(rowsOf({ detail: 'no' }), null);
  assert.equal(rowsOf(null), null);
});
