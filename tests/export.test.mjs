import assert from 'node:assert/strict';
import test from 'node:test';
import { readSource } from './_source.mjs';
import { csvCell, exportCsv, exportIndex, exportJson, exportMarkdown, markdownText, parseBackup, restoreItems, restoreNotice } from '../src/export.mjs';

const sample = {
  items: [
    {
      id: 'p1', type: 'project', title: 'Plan *now*', provider: 'claude', url: 'https://claude.ai/project/p1',
      folder: '/tmp/plan', note: 'ship', pinned: true, updated: 1_700_000_000_000, projectId: '',
      tags: ['work'], accountId: 'org-a',
    },
    {
      id: 'c1', type: 'chat', title: 'Quote " and, comma', provider: 'claude', url: 'https://claude.ai/chat/c1',
      folder: '', note: 'line\nbreak', pinned: true, updated: 1_700_000_000_100, projectId: 'p1',
      tags: ['finance'], accountId: 'org-a',
    },
  ],
  settings: { grok: true },
};

const lf = text => text.replace(/\r\n/g, '\n');

test('JSON, CSV and Markdown keep notes, tags, pins, accounts and timestamps', () => {
  const json = JSON.parse(exportJson(sample, 99));
  assert.equal(json.format, 'orbiter-backup');
  assert.equal(json.version, 1);
  assert.equal(json.items[1].note, 'line\nbreak');
  assert.equal(json.items[1].pinned, true);
  assert.deepEqual(json.items[1].tags, ['finance']);
  assert.equal(json.items[1].accountId, 'org-a');
  assert.equal(json.items[1].updated, 1_700_000_000_100);
  assert.equal(json.settings.grok, true);

  const csv = lf(exportCsv(sample));
  assert.match(csv, /^id,type,title,provider,url,folder,note,pinned,updated,updatedIso,projectId,accountId,tags\n/);
  assert.equal(csv.includes('\r'), false);
  assert.ok(csv.includes('"Quote "" and, comma"'));
  assert.ok(csv.includes('"line\nbreak"'));
  assert.ok(csv.includes('org-a'));
  assert.ok(csv.includes('finance'));

  const markdown = lf(exportMarkdown(sample, 1_700_000_000_000));
  assert.equal(markdown.includes('\r'), false);
  assert.ok(markdown.includes('Plan \\*now\\*'));
  assert.ok(markdown.includes('account `org-a`'));
  assert.ok(markdown.includes('pinned'));
  assert.ok(markdown.includes('Tags: finance'));
  assert.ok(markdown.includes('Message text is not included.'));
});

test('export escaping refuses to split a CSV row or a Markdown link', () => {
  assert.equal(csvCell('a,b'), '"a,b"');
  assert.equal(csvCell('say "hi"'), '"say ""hi"""');
  assert.equal(markdownText('a[b](c)'), 'a\\[b\\]\\(c\\)');
  assert.equal(exportIndex(sample, 'csv').name, 'orbiter-index.csv');
  assert.equal(exportIndex(sample, 'markdown').name, 'orbiter-index.md');
  assert.equal(exportIndex(sample, 'json').name, 'orbiter-backup.json');
  assert.throws(() => exportIndex(sample, 'html'), /Markdown, CSV or JSON/);
});

test('restore into an empty index reproduces every row, and a live index keeps what the backup omitted', () => {
  const backup = parseBackup(exportJson(sample, 1));
  const clean = restoreItems([], backup);
  assert.equal(clean.added, 2);
  assert.equal(clean.items.find(item => item.id === 'c1').note, 'line\nbreak');
  assert.equal(clean.items.find(item => item.id === 'c1').accountId, 'org-a');
  assert.deepEqual(clean.items.find(item => item.id === 'p1').tags, ['work']);

  const live = [{
    id: 'keep', type: 'chat', title: 'Keep', provider: 'claude', url: 'https://claude.ai/chat/keep',
    folder: '', note: 'mine', pinned: false, updated: 1, projectId: '', accountId: 'org-b',
  }];
  const merged = restoreItems(live, backup);
  assert.equal(merged.added, 2);
  assert.equal(merged.items.some(item => item.id === 'keep' && item.note === 'mine'), true);
});

test('the same URL on two accounts stays two rows, and a matching id fills empty note, tag and pin', () => {
  const live = [{
    id: 'shared', type: 'chat', title: 'A', provider: 'claude', url: 'https://claude.ai/chat/same',
    folder: '', note: '', pinned: false, updated: 1, projectId: '', accountId: 'acct-a',
  }];
  const backup = parseBackup({
    items: [{
      id: 'other', type: 'chat', title: 'B', provider: 'claude', url: 'https://claude.ai/chat/same',
      folder: '', note: 'from b', pinned: true, updated: 2, projectId: '', tags: ['b'], accountId: 'acct-b',
    }, {
      id: 'shared', type: 'chat', title: 'A', provider: 'claude', url: 'https://claude.ai/chat/same',
      folder: '', note: 'filled', pinned: true, updated: 3, projectId: '', tags: ['finance'], accountId: 'acct-a',
    }],
  });
  const merged = restoreItems(live, backup);
  assert.equal(merged.items.length, 2);
  const a = merged.items.find(item => item.id === 'shared');
  const b = merged.items.find(item => item.id === 'other');
  assert.equal(a.accountId, 'acct-a');
  assert.equal(a.note, 'filled');
  assert.equal(a.pinned, true);
  assert.deepEqual(a.tags, ['finance']);
  assert.equal(b.accountId, 'acct-b');
  assert.equal(b.note, 'from b');
  assert.match(restoreNotice(merged), /added 1, filled 1/);
});

test('an older backup without format still parses, and a file that is not a backup is refused', () => {
  assert.equal(parseBackup({ items: sample.items }).items.length, 2);
  assert.throws(() => parseBackup({ nope: true }), /Orbiter backup/);
  assert.throws(() => parseBackup({ format: 'other', items: [] }), /Orbiter backup/);
});

test('Settings offers Markdown, CSV and JSON export, and restore still asks in the panel', () => {
  const panel = readSource(new URL('../src/Preferences.tsx', import.meta.url));
  const sync = panel.slice(panel.indexOf("id === 'sync'"), panel.indexOf("id === 'appearance'"));
  for (const label of ['Export Markdown', 'Export CSV', 'Export JSON', 'Restore']) {
    assert.equal(sync.includes(label), true, label);
  }
  assert.equal(sync.includes('>Backup<'), false);
  const schema = readSource(new URL('../docs/schema.md', import.meta.url));
  for (const table of ['items', 'item_tags', 'tombstones', 'settings', 'items_fts', 'account_id']) {
    assert.equal(schema.includes(table), true, table);
  }
});

test('an imported title is text in a spreadsheet and in a Markdown reader', () => {
  for (const opens of ['=HYPERLINK("https://x.test")', '+1', '-1', '@SUM(A1)', '\tx']) {
    assert.match(csvCell(opens), /^"?'/);
  }
  assert.equal(csvCell('Plan = now'), 'Plan = now');
  assert.equal(csvCell(-5), '-5');
  assert.equal(markdownText('<img src=x>'), '\\<img src=x\\>');
  const linked = { items: [{ id: 'c1', type: 'chat', title: 'Wiki', provider: 'claude', url: 'https://claude.ai/chat/a_(b)', updated: 1 }] };
  assert.ok(exportMarkdown(linked, 1).includes('(https://claude.ai/chat/a_%28b%29)'));
});

test('restore fills the chat with the backup\'s id when two share a link', () => {
  const chat = id => ({ id, type: 'chat', title: id, provider: 'claude', url: 'https://claude.ai/chat/same', note: '', accountId: 'org-a' });
  const merged = restoreItems([chat('first'), chat('second')], { items: [{ ...chat('second'), note: 'for the second' }] });
  assert.deepEqual(merged.items.map(item => item.note), ['', 'for the second']);
});

test('a backup after a failed save is written from the window, not the database', () => {
  const app = readSource('src/App.tsx');
  assert.match(app, /persistFailed\.current&&format==='json'\)\{\s*try\{const path=await invoke<string\|null>\('export_backup',\{json:exportIndex\(dataRef\.current,'json'\)\.body\}\)/);
});
