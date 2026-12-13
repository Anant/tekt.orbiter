import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { NEW_CHATS, NOT_INDEXED, SCANNERS, isIncomplete, notesOf } from '../browser-extension/providers.js';
import { UNSUPPORTED, buildImportReport, claudeAccount, formatImportReport, visibleImportLines } from '../browser-extension/background/import-report.js';
import { scanner, nothing, asker, CHAT_ORG, API_ORG } from './providers/_helpers.mjs';

const providers = NEW_CHATS.map(provider => ({ id: provider.id, name: provider.name }));
const scanners = SCANNERS.map(scanner => ({ id: scanner.id, provider: scanner.provider, label: scanner.label }));

function catchUpExcept(ids) {
  return scanners
    .filter(scanner => !ids.includes(scanner.id))
    .map(scanner => ({ id: scanner.id, reason: 'skipped: not in this catch-up run' }));
}

function report(outcomes, skips) {
  const ran = new Set(outcomes.map(outcome => outcome.id));
  return buildImportReport({
    scanners,
    providers,
    outcomes,
    skips: skips ?? catchUpExcept([...ran]),
  });
}

function row(rows, provider, account) {
  const found = rows.filter(item => item.provider === provider && item.account === account);
  assert.equal(found.length, 1, `${provider} · ${account}`);
  return found[0];
}

test('a finished provider row names added, filed, skipped and failed', () => {
  const built = report([
    { id: 'claude-projects', added: 1, filed: 0, skipped: 4, failed: 0 },
    { id: 'claude-chats', added: 3, filed: 2, skipped: 6, failed: 0 },
  ]);
  const session = row(built.rows, 'claude', 'signed-in session');
  assert.equal(session.added, 4);
  assert.equal(session.filed, 2);
  assert.equal(session.skipped, 10);
  assert.equal(session.failed, 0);
  assert.equal(session.reason, 'Read finished.');
  assert.equal(session.retry, false);
  assert.equal(built.retry, false);
  assert.equal(built.hint, '');
  const line = formatImportReport(built).find(item => item.startsWith('Claude · signed-in session'));
  assert.match(line, /added 4, filed 2, skipped 10 \(already saved\), failed 0\. Read finished\./);
});

test('a list that stopped early names the gap and asks for a retry', () => {
  const built = report([
    {
      id: 'chatgpt-chats',
      added: 5,
      filed: 1,
      skipped: 2,
      failed: 0,
      incomplete: true,
      reason: 'a read stopped before the list ended, so nothing was removed.',
    },
    { id: 'chatgpt-projects', added: 0, filed: 0, skipped: 1, failed: 0 },
  ]);
  const session = row(built.rows, 'chatgpt', 'signed-in session');
  assert.equal(session.added, 5);
  assert.equal(session.filed, 1);
  assert.equal(session.skipped, 3);
  assert.equal(session.failed, 0);
  assert.equal(session.retry, true);
  assert.match(session.reason, /stopped before the list ended/);
  assert.match(built.hint, /^Retry the import\. ChatGPT · signed-in session was not fully read\.$/);
  assert.equal(built.rows.some(item => item.provider === 'chatgpt' && item.unsupported), false);
});

test('a withheld sweep that still saved the list does not ask for a retry', () => {
  const built = report([
    {
      id: 'chatgpt-chats',
      added: 2,
      filed: 0,
      skipped: 2,
      failed: 0,
      reason: 'The chat list changed between two reads, so nothing was removed.',
    },
  ]);
  const session = row(built.rows, 'chatgpt', 'signed-in session');
  assert.equal(session.retry, false);
  assert.equal(built.hint, '');
});

test('a refused sweep is a retry, because the list was short', () => {
  const built = report([
    {
      id: 'claude-projects',
      added: 2,
      filed: 0,
      skipped: 0,
      failed: 0,
      refused: true,
      reason: 'Orbiter refused that sweep: the list read short.',
    },
  ]);
  const session = row(built.rows, 'claude', 'signed-in session');
  assert.equal(session.retry, true);
  assert.match(session.reason, /list read short/);
  assert.match(built.hint, /Retry the import/);
});

test('a Claude organization that was not read is its own account row', () => {
  const note = 'could not read Team, so what it holds was not indexed';
  assert.deepEqual(claudeAccount(note), { name: 'Team', retry: true });
  const built = report([
    {
      id: 'claude-chats',
      added: 8,
      filed: 1,
      skipped: 3,
      failed: 0,
      notes: [
        note,
        'could not read Team (came back as 403), so what it holds was not indexed',
        'could not read Team after switching the active organization, so what it holds was not indexed',
      ],
    },
    {
      id: 'claude-projects',
      added: 1,
      filed: 0,
      skipped: 0,
      failed: 0,
      notes: [note],
    },
  ]);
  const session = row(built.rows, 'claude', 'signed-in session');
  assert.equal(session.added, 9);
  assert.equal(session.filed, 1);
  assert.equal(session.skipped, 3);
  assert.equal(session.failed, 0);
  assert.equal(session.retry, false);
  const team = row(built.rows, 'claude', 'Team');
  assert.equal(team.added, 0);
  assert.equal(team.filed, 0);
  assert.equal(team.skipped, 0);
  assert.equal(team.failed, 2);
  assert.match(team.reason, /Could not read Team, so what it holds was not indexed/);
  assert.match(team.reason, /after switching the active organization/);
  assert.equal(team.retry, true);
  assert.match(built.hint, /Claude · Team was not fully read/);
  assert.doesNotMatch(built.hint, /signed-in session/);
});

test('an organization with no claude.ai chats is named and is not a retry', () => {
  const built = report([
    {
      id: 'claude-chats',
      added: 2,
      filed: 0,
      skipped: 0,
      failed: 0,
      notes: ['Console has no claude.ai chats, so it was not indexed'],
    },
  ]);
  const consoleOrg = row(built.rows, 'claude', 'Console');
  assert.equal(consoleOrg.failed, 0);
  assert.equal(consoleOrg.retry, false);
  assert.match(consoleOrg.reason, /no claude\.ai chats/);
  assert.equal(built.hint, '');
});

test('a throw that names organizations does not pretend the session finished', () => {
  const built = report([
    { id: 'claude-chats', added: 0, filed: 0, skipped: 0, failed: 0, reason: 'could not read Team, Work.' },
    { id: 'claude-projects', added: 0, filed: 0, skipped: 0, failed: 0, reason: 'Personal, Console have no claude.ai chats.' },
  ]);
  assert.equal(built.rows.some(item => item.provider === 'claude' && item.account === 'signed-in session'), false);
  const team = row(built.rows, 'claude', 'Team');
  const work = row(built.rows, 'claude', 'Work');
  assert.equal(team.failed, 1);
  assert.equal(work.failed, 1);
  assert.equal(team.retry, true);
  const personal = row(built.rows, 'claude', 'Personal');
  const consoleOrg = row(built.rows, 'claude', 'Console');
  assert.equal(personal.failed, 0);
  assert.equal(personal.retry, false);
  assert.equal(consoleOrg.retry, false);
  assert.match(built.hint, /Claude · Team/);
  assert.match(built.hint, /Claude · Work/);
  assert.doesNotMatch(built.hint, /Personal/);
});

test('parenthesized organization names stay distinct, including a comma in a label', () => {
  const parenthetical = 'could not read Acme (US) (came back as 403), so what it holds was not indexed';
  assert.equal(claudeAccount(parenthetical)?.name, 'Acme (US)');
  const built = report([
    {
      id: 'claude-chats',
      added: 3,
      filed: 0,
      skipped: 1,
      failed: 0,
      accounts: [
        { name: 'Acme', retry: true },
        { name: 'Acme (US)', retry: true },
        { name: 'Acme, Inc', retry: true },
      ],
      notes: [
        'could not read Acme, so what it holds was not indexed',
        parenthetical,
        'could not read Acme, Inc (came back as 403), so what it holds was not indexed',
      ],
    },
  ]);
  for (const name of ['Acme', 'Acme (US)', 'Acme, Inc']) {
    const account = row(built.rows, 'claude', name);
    assert.equal(account.retry, true);
    assert.equal(account.failed, 1);
  }
  assert.equal(
    built.hint,
    'Retry the import. Claude · Acme; Claude · Acme (US); Claude · Acme, Inc were not fully read.',
  );
});

test('a retired Gemini list is not a retry, and a real failure beside it still is', () => {
  const retired = report([
    {
      id: 'gemini-gems',
      added: 2,
      filed: 0,
      skipped: 0,
      failed: 0,
      notes: ['Gemini said that gem list is retired, so it was not indexed'],
    },
  ]);
  const quiet = row(retired.rows, 'gemini', 'signed-in session');
  assert.match(quiet.reason, /retired/);
  assert.equal(quiet.retry, false);
  assert.equal(retired.hint, '');

  const both = report([
    {
      id: 'gemini-gems',
      added: 2,
      filed: 0,
      skipped: 0,
      failed: 0,
      notes: [
        'Gemini said that gem list is retired, so it was not indexed',
        'could not read every Gemini gem list (came back as 500), so what it holds was not indexed',
      ],
    },
  ]);
  assert.equal(row(both.rows, 'gemini', 'signed-in session').retry, true);
  assert.match(both.hint, /Gemini · signed-in session was not fully read/);
});

test('coordinators saved beside an organization with no chats do not ask for a retry', () => {
  const built = report([
    {
      id: 'claude-projects',
      added: 1,
      filed: 0,
      skipped: 0,
      failed: 0,
      incomplete: true,
      accounts: [{ name: 'Console', retry: false }],
      notes: ['could not read legacy projects (Console has no claude.ai chats.), so they were not indexed'],
    },
  ]);
  const session = row(built.rows, 'claude', 'signed-in session');
  assert.equal(session.added, 1);
  assert.equal(session.retry, false);
  const consoleOrg = row(built.rows, 'claude', 'Console');
  assert.equal(consoleOrg.retry, false);
  assert.equal(consoleOrg.failed, 0);
  assert.match(consoleOrg.reason, /no claude\.ai chats/);
  assert.equal(built.hint, '');
});

test('a scan that saves a coordinator and misses only a Console organization reports that organization', async () => {
  const channel = 'chan_01Rgawp1CD2LUdwrGtzJ3izn';
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
        { uuid: API_ORG, name: 'Console', capabilities: ['api'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: { body: [] },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { status: 403 },
    'https://claude.ai/v1/code/channels': {
      body: { data: [{ id: channel, name: 'Locate', updated_at: '2026-12-02T00:00:00Z' }] },
    },
  });
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Locate']);
  assert.equal(isIncomplete(found), true);
  assert.deepEqual(found.accounts, [{ name: 'Console', retry: false }]);
  const built = report([{
    id: 'claude-projects',
    added: found.length,
    filed: 0,
    skipped: 0,
    failed: 0,
    incomplete: isIncomplete(found),
    notes: notesOf(found),
    accounts: found.accounts,
  }]);
  assert.equal(row(built.rows, 'claude', 'signed-in session').retry, false);
  assert.equal(row(built.rows, 'claude', 'Console').retry, false);
  assert.equal(built.hint, '');
});

test('a Grok or Gemini gap note stays on the signed-in session', () => {
  const bot = 'could not read chats in a bot (came back as 400), so what it holds was not indexed';
  const gems = 'could not read every Gemini gem list (came back as 500), so what it holds was not indexed';
  assert.equal(claudeAccount(bot), null);
  assert.equal(claudeAccount(gems), null);
  const built = report([
    { id: 'grok-chats', added: 4, filed: 0, skipped: 1, failed: 0, incomplete: true, notes: [bot] },
    { id: 'gemini-gems', added: 0, filed: 0, skipped: 0, failed: 0, notes: [gems] },
  ]);
  assert.equal(built.rows.some(item => item.account === 'chats in a bot'), false);
  assert.equal(built.rows.some(item => item.account === 'every Gemini gem list'), false);
  const grok = row(built.rows, 'grok', 'signed-in session');
  assert.match(grok.reason, /chats in a bot/);
  assert.equal(grok.retry, true);
  const gemini = row(built.rows, 'gemini', 'signed-in session');
  assert.match(gemini.reason, /every Gemini gem list/);
  assert.equal(gemini.retry, true);
  assert.match(built.hint, /Gemini · signed-in session/);
});

test('unsupported surfaces are named, and a retry will not index them', () => {
  const built = report([
    { id: 'claude-chats', added: 1, filed: 0, skipped: 0, failed: 0 },
    { id: 'gemini-chats', added: 1, filed: 0, skipped: 0, failed: 0 },
    { id: 'copilot-chats', added: 1, filed: 0, skipped: 0, failed: 0 },
    { id: 'chatgpt-chats', added: 1, filed: 0, skipped: 0, failed: 0 },
    { id: 'grok-chats', added: 1, filed: 0, skipped: 0, failed: 0 },
  ]);
  const text = formatImportReport(built).join('\n');
  for (const surface of UNSUPPORTED) {
    const found = row(built.rows, surface.provider, surface.account);
    assert.equal(found.failed, 0);
    assert.equal(found.retry, false);
    assert.equal(found.unsupported, true);
    assert.match(text, new RegExp(surface.reason.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
  }
  assert.match(text, /the coordinator is catalogued; its threads are not on the chat list/);
  assert.match(text, /Google's catalog, not gems you made/);
  assert.match(text, /no separate Gemini project list has been documented/);
  assert.match(text, /stored in Microsoft 365, not on a copilot\.microsoft\.com list/);
  for (const phrase of [
    'the coordinator is catalogued; its threads are not on the chat list',
    "Google's catalog, not gems you made",
    'No separate Gemini project list has been documented.',
    'stored in Microsoft 365, not on a copilot.microsoft.com list',
  ]) {
    assert.ok(NOT_INDEXED.includes(phrase), phrase);
  }
  assert.equal(built.rows.some(item => item.unsupported && (item.provider === 'chatgpt' || item.provider === 'grok')), false);
  assert.equal(built.hint, '');
});

test('an app that is off, and a catch-up that skipped a provider, do not ask for a retry', () => {
  const built = buildImportReport({
    scanners,
    providers,
    outcomes: [],
    skips: scanners.map(scanner => ({
      id: scanner.id,
      reason: scanner.provider === 'grok'
        ? 'skipped: not in this catch-up run'
        : `skipped: ${providers.find(provider => provider.id === scanner.provider).name} is off`,
    })),
  });
  const claude = row(built.rows, 'claude', 'signed-in session');
  assert.equal(claude.failed, 0);
  assert.equal(claude.retry, false);
  assert.match(claude.reason, /Claude is off, so it was not read/);
  assert.equal(built.rows.some(item => item.provider === 'claude' && item.unsupported), false);
  const grok = row(built.rows, 'grok', 'signed-in session');
  assert.match(grok.reason, /Not in this catch-up run/);
  assert.equal(grok.retry, false);
  assert.equal(built.hint, '');
  assert.deepEqual(built.rows.map(item => item.provider), ['claude', 'chatgpt', 'grok', 'gemini', 'copilot']);
});

test('a missing permission fails those lists and asks for a retry', () => {
  const built = buildImportReport({
    scanners,
    providers,
    outcomes: [{ id: 'claude-chats', added: 1, filed: 0, skipped: 0, failed: 0 }],
    skips: scanners.filter(scanner => scanner.id !== 'claude-chats').map(scanner => ({
      id: scanner.id,
      reason: scanner.provider === 'chatgpt' ? 'skipped: no permission' : 'skipped: not in this catch-up run',
    })),
  });
  const chatgpt = row(built.rows, 'chatgpt', 'signed-in session');
  assert.equal(chatgpt.failed, 2);
  assert.equal(chatgpt.retry, true);
  assert.match(chatgpt.reason, /Permission to read that list was not granted/);
  assert.match(built.hint, /Retry the import\. ChatGPT · signed-in session was not fully read/);
  assert.equal(built.rows.some(item => item.provider === 'chatgpt' && item.unsupported), false);
});

test('a throttle tells the person to wait, including the lists that were not read', () => {
  const built = buildImportReport({
    scanners,
    providers,
    outcomes: [{ id: 'claude-chats', added: 1, filed: 0, skipped: 0, failed: 0, incomplete: true, throttle: true }],
    skips: scanners.filter(scanner => scanner.id !== 'claude-chats').map(scanner => ({
      id: scanner.id,
      reason: 'skipped: an earlier service asked to slow down, so this list was not read.',
    })),
  });
  assert.equal(built.rows.every(item => !item.retry || item.throttle), true);
  assert.equal(built.hint, 'Try again in a minute. The rest of the import was not read.');
  const chatgpt = row(built.rows, 'chatgpt', 'signed-in session');
  assert.equal(chatgpt.failed, 2);
  assert.match(chatgpt.reason, /slow down/);
});

test('a finished empty list is a result, not a silent zero and not a retry', () => {
  const built = report([
    { id: 'gemini-chats', added: 0, filed: 0, skipped: 0, failed: 0, empty: true },
    { id: 'gemini-gems', added: 0, filed: 0, skipped: 0, failed: 0, empty: true },
  ]);
  const session = row(built.rows, 'gemini', 'signed-in session');
  assert.equal(session.failed, 0);
  assert.equal(session.retry, false);
  assert.match(session.reason, /Nothing came back to import/);
  assert.equal(built.hint, '');
});

test('a save that throws is a failed row with that reason', () => {
  const built = report([
    { id: 'copilot-chats', added: 0, filed: 0, skipped: 0, failed: 1, reason: 'Orbiter could not save those chats.' },
  ]);
  const session = row(built.rows, 'copilot', 'signed-in session');
  assert.equal(session.failed, 1);
  assert.equal(session.retry, true);
  assert.match(session.reason, /could not save those chats/);
  assert.match(built.hint, /Retry the import\. Copilot · signed-in session was not fully read/);
});

test('the popup shows the rows, and an older import keeps the previous paragraph', () => {
  const built = report([
    { id: 'grok-chats', added: 2, filed: 0, skipped: 1, failed: 0 },
  ]);
  const lines = visibleImportLines({
    report: built,
    renamed: 3,
    removed: 1,
  });
  assert.ok(lines.some(line => /Grok · signed-in session: added 2, filed 0, skipped 1 \(already saved\), failed 0\./.test(line)));
  assert.ok(lines.includes('Renamed 3.'));
  assert.ok(lines.includes('Removed 1 no longer on the service.'));
  assert.deepEqual(visibleImportLines({ running: true, report: built }), []);
  assert.deepEqual(visibleImportLines({ added: 1, skipped: 2, linked: 0, counts: [] }), []);
  assert.deepEqual(visibleImportLines({ error: 'Orbiter is not running.' }), [
    'Import stopped: Orbiter is not running.',
    'Retry the import. Orbiter is not running.',
  ]);
  assert.deepEqual(visibleImportLines({ error: 'the provider moved a field.' }), [
    'Import stopped: the provider moved a field.',
  ]);
});

test('the popup renders this report and does not grow the provider barrel', () => {
  const popup = readFileSync(new URL('../browser-extension/popup.js', import.meta.url), 'utf8');
  const importer = readFileSync(new URL('../browser-extension/background/import.js', import.meta.url), 'utf8');
  const barrel = readFileSync(new URL('../browser-extension/providers.js', import.meta.url), 'utf8');
  assert.match(popup, /visibleImportLines/);
  assert.match(importer, /buildImportReport/);
  assert.doesNotMatch(barrel, /import-report/);
  assert.equal(formatImportReport(null).length, 0);
});
