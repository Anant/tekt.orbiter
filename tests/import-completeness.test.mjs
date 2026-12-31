// Issue 96: an import must not finish while chats the provider still lists are missing from it.
// The #174 fixtures are one short page each. Here their rows are repeated into lists long enough to
// page, and the real import runs over them, so what is checked is what Orbiter was sent.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { importOne } from './providers/_helpers.mjs';

const load = path => JSON.parse(readSource(new URL(`./fixtures/providers/${path}`, import.meta.url)));
const PAGE = 100;
const CLAUDE_ORG = '11111111-1111-4111-8111-111111111111';

const chatgpt = {
  session: load('chatgpt/session.json'),
  projects: load('chatgpt/projects.json'),
  bots: load('chatgpt/bots.json'),
  projectChats: load('chatgpt/project-chats.json'),
  row: load('chatgpt/chats.json').items.at(-1),
};
const claude = {
  organizations: load('claude/organizations.json'),
  projects: load('claude/projects.json'),
  coordinators: load('claude/coordinators.json'),
  row: load('claude/chats.json').at(-1),
};
const grok = {
  user: load('grok/user.json'),
  workspaces: load('grok/workspaces.json'),
  shared: load('grok/shared.json'),
  row: load('grok/chats.json').conversations[0],
};

const uuid = at => `99999999-9999-4999-8999-${String(at).padStart(12, '0')}`;
const chatgptRows = count => Array.from({ length: count }, (_, at) => ({ ...chatgpt.row, id: `fixture-long-${at}` }));
const claudeRows = count => Array.from({ length: count }, (_, at) => ({ ...claude.row, uuid: uuid(at) }));
const offsetOf = href => Number(new URL(href).searchParams.get('offset'));

/** ChatGPT's fixtures, with `list` answering the chat list. It is told the offset and which read this is. */
function chatgptSite(list) {
  let read = 0;
  return href => {
    const { pathname } = new URL(href);
    if (pathname === '/api/auth/session') return { body: chatgpt.session };
    if (pathname === '/backend-api/gizmos/snorlax/sidebar') return { body: chatgpt.projects };
    if (pathname === '/backend-api/gizmos/discovery/mine') return { body: chatgpt.bots };
    if (pathname.startsWith('/backend-api/gizmos/')) return { body: chatgpt.projectChats };
    if (pathname !== '/backend-api/conversations') return { status: 404 };
    const offset = offsetOf(href);
    if (offset === 0) read += 1;
    return list(offset, read);
  };
}

function claudeSite({ chats = [], projects = claude.projects }) {
  return href => {
    const { pathname } = new URL(href);
    const page = rows => ({ body: rows.slice(offsetOf(href), offsetOf(href) + PAGE) });
    if (pathname === '/api/organizations') return { body: claude.organizations };
    if (pathname === '/v1/code/channels') return { body: claude.coordinators };
    if (pathname === `/api/organizations/${CLAUDE_ORG}/projects`) return page(projects);
    if (pathname === `/api/organizations/${CLAUDE_ORG}/chat_conversations`) return page(chats);
    return { status: 403 };
  };
}

const run = (provider, site) => importOne(provider, { worker: site, inTab: site });
const savedLong = saved => new Set(saved.map(item => item.id).filter(id => id.startsWith('chatgpt-fixture-long-'))).size;
const sessionRow = (state, provider = 'chatgpt') => state.report.rows.find(row => row.provider === provider && row.account === 'signed-in session');

test('a page the provider emptied does not end the chat list before its own total', async () => {
  const rows = chatgptRows(250);
  const { saved, state } = await run('chatgpt', chatgptSite(offset => ({
    body: { items: offset === 100 ? [] : rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset },
  })));
  assert.equal(savedLong(saved), 150, 'the chats after the empty page were not imported');
  assert.equal(sessionRow(state).retry, false);
});

test('a full page of archived projects does not hide the projects after it', async () => {
  const archived = claude.projects.find(row => row.archived_at);
  const live = claude.projects.find(row => row.name === 'Fixture project 1');
  const projects = [...Array.from({ length: PAGE }, (_, at) => ({ ...archived, uuid: uuid(at) })), live];
  const { saved } = await run('claude', claudeSite({ projects, chats: claudeRows(1) }));
  assert.ok(saved.some(item => item.title === live.name), 'the live project after the archived page was not imported');
});

test('a chat list that repeats its first page says it was not read to the end', async () => {
  const rows = chatgptRows(PAGE);
  const { saved, state } = await run('chatgpt', chatgptSite(offset => ({ body: { items: rows, total: 250, limit: PAGE, offset } })));
  assert.equal(savedLong(saved), PAGE);
  assert.equal(sessionRow(state).retry, true, 'the import reported a finished list');
  assert.match(sessionRow(state).reason, /same page again/);
});

test('a chat the second read missed is still imported', async () => {
  // The list is ordered by activity, so a chat used between two pages pushes another one over the edge.
  const rows = chatgptRows(150);
  const { saved, state } = await run('chatgpt', chatgptSite((offset, read) => {
    const list = read === 2 ? rows.filter((_, at) => at !== 100) : rows;
    return { body: { items: list.slice(offset, offset + PAGE), total: list.length, limit: PAGE, offset } };
  }));
  assert.equal(savedLong(saved), 150, 'a chat the first read listed was dropped');
  assert.match(sessionRow(state).reason, /changed between two reads/);
});

test('a second read that is cut short does not discard what the first one listed', async () => {
  const rows = chatgptRows(250);
  const { saved } = await run('chatgpt', chatgptSite((offset, read) => (read === 2 && offset >= PAGE
    ? { body: { items: rows.slice(0, PAGE), total: 250, limit: PAGE, offset } }
    : { body: { items: rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset } })));
  assert.equal(savedLong(saved), 250);
});

for (const [status, throttle] of [[500, false], [429, true]]) {
  test(`ChatGPT pages read before a ${status} are imported, and the rest is reported`, async () => {
    const rows = chatgptRows(250);
    const { saved, state } = await run('chatgpt', chatgptSite(offset => (offset === 200
      ? { status }
      : { body: { items: rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset } })));
    assert.equal(savedLong(saved), 200, 'the pages already read were thrown away');
    assert.equal(sessionRow(state).retry, true);
    assert.equal(sessionRow(state).throttle, throttle);
    assert.match(sessionRow(state).reason, /later chats were not indexed/);
  });

  test(`Grok pages read before a ${status} are imported, and the rest is reported`, async () => {
    const { saved, state } = await run('grok', href => {
      const { pathname, searchParams } = new URL(href);
      if (pathname === '/rest/auth/get-user') return { body: grok.user };
      if (pathname === '/rest/workspaces') return { body: grok.workspaces };
      if (pathname === '/rest/workspaces/shared') return { body: grok.shared };
      if (pathname !== '/rest/app-chat/conversations') return { status: 404 };
      if (searchParams.get('workspaceId')) return { body: { conversations: [] } };
      return searchParams.get('pageToken') ? { status } : { body: { conversations: [grok.row], nextPageToken: 'second' } };
    });
    assert.ok(saved.some(item => item.title === grok.row.title), 'the page already read was thrown away');
    assert.equal(sessionRow(state, 'grok').retry, true);
    assert.equal(sessionRow(state, 'grok').throttle, throttle);
    assert.match(sessionRow(state, 'grok').reason, /later chats were not indexed/);
  });
}

test('a signed-in tab that reaches the end replaces the pages a failed worker read kept', async () => {
  const rows = chatgptRows(250);
  const page = offset => ({ body: { items: rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset } });
  const { saved, state } = await importOne('chatgpt', {
    worker: chatgptSite(offset => (offset === 200 ? { status: 500 } : page(offset))),
    inTab: chatgptSite(page),
  });
  assert.equal(savedLong(saved), 250);
  assert.equal(sessionRow(state).retry, false);
});

test('an empty answer from the tab does not erase what the worker listed', async () => {
  const rows = chatgptRows(250);
  const { saved, state } = await importOne('chatgpt', {
    worker: chatgptSite(offset => (offset === 200 ? { status: 500 } : {
      body: { items: rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset },
    })),
    inTab: href => (new URL(href).pathname.endsWith('/conversations')
      ? { body: { items: [], total: 0 } }
      : chatgptSite(() => ({}))(href)),
  });
  assert.equal(savedLong(saved), 200);
  assert.equal(sessionRow(state).retry, true);
});

test('an endpoint that answers with the whole list at once is finished, not a repeat', async () => {
  const { saved, state } = await run('claude', href => (new URL(href).pathname.endsWith('/chat_conversations') && href.includes(CLAUDE_ORG)
    ? { body: claudeRows(150) }
    : claudeSite({})(href)));
  assert.equal(new Set(saved.filter(item => item.type === 'chat').map(item => item.id)).size, 150);
  assert.equal(sessionRow(state, 'claude').retry, false);
});

test('a chat list whose id field moved is named, not reported as empty', async () => {
  const { state } = await run('chatgpt', chatgptSite(() => ({
    body: { items: [{ id_moved: 'fixture', title: 'Fixture' }], total: 1, limit: PAGE, offset: 0 },
  })));
  assert.equal(sessionRow(state).retry, true);
  assert.match(sessionRow(state).reason, /Could not find an id in that response \(it held: id_moved, title\)/);
});

test('a page that repeats up to the advertised total is unfinished, and nothing is swept', async () => {
  const rows = chatgptRows(PAGE);
  for (const [total, first] of [[200, rows], [300, []]]) {
    const { state, sweeps } = await run('chatgpt', chatgptSite(offset => ({
      body: { items: offset === 0 ? first : rows, total, limit: PAGE, offset },
    })));
    assert.deepEqual(sweeps.filter(sweep => sweep.type === 'chat'), [], `swept against ${PAGE} of ${total}`);
    assert.match(sessionRow(state).reason, /same page again/);
  }
});

test('a finished chat list is still swept', async () => {
  const rows = chatgptRows(150);
  const { sweeps } = await run('chatgpt', chatgptSite(offset => ({
    body: { items: rows.slice(offset, offset + PAGE), total: 150, limit: PAGE, offset },
  })));
  assert.equal(sweeps.filter(sweep => sweep.type === 'chat').length, 1);
});

test('a second read cut short keeps the project the first one filed a chat under', async () => {
  const rows = chatgptRows(150);
  const site = chatgptSite((offset, read) => (read === 2 && offset > 0
    ? { status: 429 }
    : { body: { items: rows.slice(offset, offset + PAGE), total: 150, limit: PAGE, offset } }));
  const { saved } = await run('chatgpt', href => (href.includes('/gizmos/g-p-fixtureproj1/')
    ? { body: { items: [rows[0]] } }
    : site(href)));
  assert.equal(saved.find(item => item.id === 'chatgpt-fixture-long-0').projectId, 'chatgpt-g-p-fixtureproj1');
});

test('a tab that is told to slow down stops the import, even when its own list was empty', async () => {
  const rows = chatgptRows(250);
  let reads = 0;
  const { saved, state } = await importOne('chatgpt', {
    worker: chatgptSite(offset => {
      if (offset === 0) reads += 1;
      return offset === 200 ? { status: 500 } : { body: { items: rows.slice(offset, offset + PAGE), total: 250, limit: PAGE, offset } };
    }),
    inTab: href => (href.includes('/gizmos/g-p-fixtureproj1/')
      ? { status: 429 }
      : chatgptSite(() => ({ body: { items: [], total: 0 } }))(href)),
  });
  assert.equal(savedLong(saved), 200);
  assert.equal(reads, 1, 'asked again after the 429');
  assert.equal(sessionRow(state).throttle, true);
});
