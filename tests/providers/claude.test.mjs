import test from 'node:test';
import assert from 'node:assert/strict';
import { agreedChatSweep, asker as makeAsker, hasOrgGap, isClaudeOrgId, isThrottled, isThrottleError, newContext, notesOf, isIncomplete, projectSweep } from '../../browser-extension/providers.js';
import { scanner, nothing, asker, CHAT_ORG, API_ORG, twoOrganisations } from './_helpers.mjs';

test('a Claude account whose first organization refuses the chat list still imports', async () => {
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${API_ORG}/chat_conversations`]: { status: 403 },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'abc', name: 'Orbit architecture', updated_at: '2026-10-01T00:00:00Z' }],
    },
  });
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.url), ['https://claude.ai/chat/abc']);
  assert.equal(found[0].id, 'claude-abc');
  assert.equal(found[0].title, 'Orbit architecture');
  assert.equal(found[0].type, 'chat');
  assert.equal(found[0].accountId, CHAT_ORG);
  const note = notesOf(found).join(' ');
  assert.match(note, /Console has no claude.ai chats/);
  assert.doesNotMatch(note, /sign in/);
  assert.equal(isIncomplete(found), false);
  assert.equal(hasOrgGap(found), false);
  // The chat-capable organization is asked first, so the usual account costs no wasted refusal.
  assert.ok(ask.seen[1].includes(CHAT_ORG), ask.seen[1]);
  // A finished personal list is safe to sweep. The Console refusal is not "the list stopped early".
  const decision = agreedChatSweep('claude', found, found);
  assert.equal(decision.reason, null);
  assert.deepEqual(decision.sweep, { provider: 'claude', type: 'chat' });
});

test('every Claude organization refusing is reported, not swallowed', async () => {
  const ask = asker({
    ...twoOrganisations,
    'https://claude.ai/api/organizations/': { status: 403 },
  });
  await assert.rejects(() => scanner('claude-chats').scan(ask, nothing), /could not read Personal/);
});

test('a team organization is read after the active organization is switched', async () => {
  const TEAM = '33333333-3333-4333-8333-333333333333';
  let cookie = '';
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
        { uuid: TEAM, name: 'Acme', capabilities: ['chat'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'new', name: 'Recent', updated_at: '2026-12-01T00:00:00Z' }],
    },
    [`https://claude.ai/api/organizations/${TEAM}/chat_conversations`]: (_url, headers) => {
      // The first try is the same request as the personal organization. The header is the retry.
      if (headers?.['x-organization-uuid'] !== TEAM) return { status: 403 };
      if (cookie === TEAM) return { body: [{ uuid: 'old', name: 'Years ago', updated_at: '2020-01-01T00:00:00Z' }] };
      return { status: 403 };
    },
  });
  ask.activateOrg = async uuid => {
    cookie = uuid;
    return true;
  };
  let finished = 0;
  ask.finishOrg = async () => { finished += 1; };
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.id).sort(), ['claude-new', 'claude-old']);
  assert.equal(cookie, TEAM);
  assert.equal(finished, 1);
  assert.equal(isIncomplete(found), false);
  assert.equal(hasOrgGap(found), false);
  assert.equal(notesOf(found).length, 0);
});

test('a team organization the header can read does not switch the active organization', async () => {
  const TEAM = '33333333-3333-4333-8333-333333333333';
  let headerTries = 0;
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
        { uuid: TEAM, name: 'Acme', capabilities: ['chat'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'new', name: 'Recent' }],
    },
    [`https://claude.ai/api/organizations/${TEAM}/chat_conversations`]: (_url, headers) => {
      if (headers?.['x-organization-uuid'] === TEAM) {
        headerTries += 1;
        return { body: [{ uuid: 'old', name: 'Years ago' }] };
      }
      return { status: 403 };
    },
  });
  ask.activateOrg = async () => {
    throw Error('the header already answered');
  };
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.id).sort(), ['claude-new', 'claude-old']);
  assert.equal(headerTries, 1);
  assert.equal(notesOf(found).length, 0);
});

test('a chat organization that still refuses is named and does not stop the other list', async () => {
  const TEAM = '33333333-3333-4333-8333-333333333333';
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
        { uuid: TEAM, name: 'Acme', capabilities: ['chat'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'new', name: 'Recent' }],
    },
    [`https://claude.ai/api/organizations/${TEAM}/chat_conversations`]: { status: 403 },
  });
  ask.activateOrg = async () => true;
  const found = await scanner('claude-chats').scan(ask, nothing);
  const note = notesOf(found).join(' ');
  assert.match(note, /could not read Acme after switching the active organization/);
  assert.doesNotMatch(note, /sign in|stopped early|stopped before/);
  assert.equal(isIncomplete(found), false);
  assert.equal(hasOrgGap(found), true);
  const decision = agreedChatSweep('claude', found, found);
  assert.equal(decision.sweep, null);
  assert.equal(decision.reason, null);
  assert.equal(found[0].id, 'claude-new');
});

test('a refusal on a later Claude page is retried from the start', async () => {
  const TEAM = '33333333-3333-4333-8333-333333333333';
  const page = (prefix, count) => Array.from({ length: count }, (_, index) => ({ uuid: `${prefix}${index}`, name: 'Row' }));
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
        { uuid: TEAM, name: 'Acme', capabilities: ['chat'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'solo', name: 'Solo' }],
    },
    [`https://claude.ai/api/organizations/${TEAM}/chat_conversations`]: (url, headers) => {
      const offset = Number(new URL(url).searchParams.get('offset'));
      if (headers?.['x-organization-uuid'] !== TEAM) {
        if (offset === 0) return { body: page('a', 100) };
        return { status: 403 };
      }
      if (offset === 0) return { body: page('a', 100) };
      return { body: [{ uuid: 'tail', name: 'Tail' }] };
    },
  });
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.equal(found.filter(item => item.id.startsWith('claude-a')).length, 100);
  assert.ok(found.some(item => item.id === 'claude-tail'));
  assert.equal(isIncomplete(found), false);
  assert.equal(hasOrgGap(found), false);
});

test('a later page that still refuses is kept and not swept', async () => {
  const TEAM = '33333333-3333-4333-8333-333333333333';
  const ask = asker({
    'https://claude.ai/api/organizations': {
      body: [{ uuid: TEAM, name: 'Acme', capabilities: ['chat'] }],
    },
    [`https://claude.ai/api/organizations/${TEAM}/projects`]: url => {
      const offset = Number(new URL(url).searchParams.get('offset'));
      if (offset === 0) return { body: Array.from({ length: 100 }, (_, index) => ({ uuid: `a${index}`, name: 'Row' })) };
      return { status: 403 };
    },
  });
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.equal(found.length, 100);
  assert.equal(isIncomplete(found), true);
  assert.equal(projectSweep(scanner('claude-projects').sweeps, found), null);
});

test('a workspace named slow down does not throttle the import', async () => {
  const ask = asker({
    ...twoOrganisations,
    'https://claude.ai/api/organizations': {
      body: [
        { uuid: API_ORG, name: 'slow down studio', capabilities: ['api'] },
        { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] },
      ],
    },
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'abc', name: 'Recent' }],
    },
    [`https://claude.ai/api/organizations/${API_ORG}/chat_conversations`]: { status: 403 },
  });
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.match(notesOf(found).join(' '), /slow down studio has no claude.ai chats/);
  assert.equal(isThrottled(found), false);
  assert.equal(isIncomplete(found), false);
  assert.equal(isThrottleError(Error('could not read slow down studio.')), false);
  assert.equal(isThrottleError(Error('that service asked us to slow down. Try again in a minute.')), true);
});

test('chats from several Claude organizations are gathered together without repeats', async () => {
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/chat_conversations`]: {
      body: [{ uuid: 'a', name: 'One' }, { uuid: 'shared', name: 'Shared' }],
    },
    [`https://claude.ai/api/organizations/${API_ORG}/chat_conversations`]: {
      body: [{ uuid: 'shared', name: 'Shared' }, { uuid: 'b', name: 'Two' }],
    },
  });
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.id), ['claude-a', 'claude-shared', 'claude-b']);
});

test('an endpoint that ignores offset is not paged forever', async () => {
  let calls = 0;
  const ask = asker({
    ...twoOrganisations,
    'https://claude.ai/api/organizations/': () => {
      calls += 1;
      // A full page every time, always the same rows: real paging would move on.
      return { body: Array.from({ length: 100 }, (_, index) => ({ uuid: `c${index}`, name: 'x' })) };
    },
  });
  const found = await scanner('claude-chats').scan(ask, nothing);
  assert.equal(found.length, 100);
  // One page per organization, plus the second page that proved there was nothing new.
  assert.ok(calls <= 4, `paged ${calls} times`);
});

test('a response with no list in it says what did arrive', async () => {
  const ask = asker({
    ...twoOrganisations,
    'https://claude.ai/api/organizations/': { body: { detail: 'nope', code: 7 } },
  });
  await assert.rejects(
    () => scanner('claude-chats').scan(ask, nothing),
    /could not find a list in that response \(it held: detail, code\)/,
  );
});

test('Claude projects become project entries and archived ones are left behind', async () => {
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: {
      body: [
        { uuid: 'p1', name: 'Orbit', updated_at: '2026-10-02T00:00:00Z' },
        { uuid: 'p2', name: 'Old', archived_at: '2026-01-01T00:00:00Z' },
      ],
    },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { status: 403 },
    'https://claude.ai/v1/code/channels': { body: { data: [] } },
  });
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.type, item.title, item.url]), [
    ['project', 'Orbit', 'https://claude.ai/project/p1'],
  ]);
  assert.equal(isIncomplete(found), false);
  assert.equal(hasOrgGap(found), false);
  assert.deepEqual(projectSweep(scanner('claude-projects').sweeps, found), scanner('claude-projects').sweeps);
  assert.match(notesOf(found).join(' '), /Console has no claude.ai chats/);
  assert.doesNotMatch(notesOf(found).join(' '), /sign in/);
});

test('Claude catalogs a legacy project and a Project Coordinator', async () => {
  const channel = 'chan_01Rgawp1CD2LUdwrGtzJ3izn';
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: {
      body: [
        { uuid: 'p1', name: 'Orbit', updated_at: '2026-10-02T00:00:00Z' },
        { uuid: '019b4e60-8a1f-4c2e-9d33-0cabe6a77d2e', name: 'Moved', is_coordinated: true, instructions: 'SECRET PROMPT' },
      ],
    },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { status: 403 },
    'https://claude.ai/v1/code/channels': url => {
      assert.equal(new URL(url).searchParams.get('scope'), 'joined');
      assert.equal(new URL(url).searchParams.get('include_archived'), 'true');
      return {
        body: {
          data: [
            { id: channel, name: 'Locate', updated_at: '2026-12-02T00:00:00Z', channel_session_id: 'cse_secret', topic: 'SECRET GOAL' },
            { id: 'chan_archived00000000000000', name: 'Shelved', archived_at: '2026-01-01T00:00:00Z' },
            { id: 'nope', name: 'Not a channel' },
          ],
        },
      };
    },
  });
  const context = newContext();
  const found = await scanner('claude-projects').scan(ask, nothing, context);
  const moved = 'claude-project-019b4e60-8a1f-4c2e-9d33-0cabe6a77d2e';
  const coordinator = `claude-bot-${channel.replaceAll('_', '-')}`;
  assert.deepEqual(found.map(item => [item.title, item.url, item.tags, item.id]), [
    ['Orbit', 'https://claude.ai/project/p1', undefined, 'claude-project-p1'],
    ['Moved', 'https://claude.ai/project/019b4e60-8a1f-4c2e-9d33-0cabe6a77d2e', ['bot'], moved],
    ['Locate', `https://claude.ai/code/project/${channel}`, ['bot'], coordinator],
  ]);
  for (const item of found) assert.ok(item.id.length <= 64 && /^[A-Za-z0-9-]+$/.test(item.id), item.id);
  assert.equal(context.bots.has(coordinator), true);
  assert.equal(context.bots.has(moved), true);
  assert.equal(isIncomplete(found), false);
  assert.equal(ask.seen.some(url => url.includes('/timeline') || url.includes('/sessions')), false);
  const saved = JSON.stringify(found);
  assert.equal(saved.includes('SECRET'), false);
  assert.equal(saved.includes('cse_secret'), false);
});

test('Claude Project Coordinators follow next_cursor and a full page without one stays unfinished', async () => {
  const page = (cursor) => {
    if (cursor === 'page-2') return { data: [{ id: 'chan_bbbbbbbbbbbbbbbb', name: 'Second' }] };
    return { data: [{ id: 'chan_aaaaaaaaaaaaaaaa', name: 'First' }], next_cursor: 'page-2' };
  };
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: { body: [] },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { body: [] },
    'https://claude.ai/v1/code/channels': url => ({ body: page(new URL(url).searchParams.get('cursor')) }),
  });
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second']);
  assert.equal(isIncomplete(found), false);

  const full = Array.from({ length: 200 }, (_, index) => ({
    id: `chan_${String(index).padStart(16, '0')}`,
    name: `C${index}`,
  }));
  const short = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: { body: [] },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { body: [] },
    'https://claude.ai/v1/code/channels': { body: { data: full } },
  });
  const unfinished = await scanner('claude-projects').scan(short, nothing);
  assert.equal(unfinished.length, 200);
  assert.equal(isIncomplete(unfinished), true);
  assert.equal(projectSweep(scanner('claude-projects').sweeps, unfinished), null);
});

test('a Project Coordinator read that fails does not sweep Claude projects', async () => {
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: {
      body: [{ uuid: 'p1', name: 'Orbit' }],
    },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { status: 403 },
    'https://claude.ai/v1/code/channels': { status: 404 },
  });
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.equal(found[0].title, 'Orbit');
  assert.equal(isIncomplete(found), true);
  assert.equal(projectSweep(scanner('claude-projects').sweeps, found), null);
  assert.match(notesOf(found).join(' '), /Project Coordinators/);
});

test('a Claude channel cursor is not copied into the import report', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('/api/organizations') && !url.includes('/projects')) {
      return { status: 200, data: [{ uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat'] }] };
    }
    if (url.includes('/projects')) return { status: 200, data: [] };
    if (url.includes('cursor=')) return { status: 200, data: { data: [] } };
    return {
      status: 200,
      data: { data: [{ id: 'chan_aaaaaaaaaaaaaaaa', name: 'First' }], next_cursor: 'SECRET-CURSOR' },
    };
  };
  const ask = makeAsker(transport, trace, 'Open claude.ai, sign in, and try again.');
  const found = await scanner('claude-projects').scan(ask, nothing);
  assert.equal(found[0].title, 'First');
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET-CURSOR/);
  assert.match(copied, /cursor=redacted/);
});

test('every imported id and link is one the companion service will accept', async () => {
  const items = [
    ...(await scanner('claude-chats').scan(
      asker({
        ...twoOrganisations,
        'https://claude.ai/api/organizations/': {
          body: [{ uuid: '019b4e60-8a1f-4c2e-9d33-0cabe6a77d2e', name: 'A chat' }],
        },
      }),
      nothing,
    )),
    ...(await scanner('claude-projects').scan(
      asker({
        ...twoOrganisations,
        'https://claude.ai/api/organizations/': {
          body: [{ uuid: '019b4e60-8a1f-4c2e-9d33-0cabe6a77d2e', name: 'A project' }],
        },
      }),
      nothing,
    )),
  ];
  assert.ok(items.length);
  for (const item of items) {
    // Mirrors the id rule in src-tauri/src/service.rs: a rewritten id would import twice.
    assert.ok(item.id.length <= 64 && /^[A-Za-z0-9-]+$/.test(item.id), item.id);
    const url = new URL(item.url);
    assert.equal(url.protocol, 'https:');
    assert.equal(url.port, '');
    assert.ok(['claude.ai', 'chatgpt.com'].includes(url.hostname));
  }
});

test('a Claude chat is filed under the project it belongs to', async () => {
  const ask = asker({
    ...twoOrganisations,
    'https://claude.ai/api/organizations/': {
      body: [
        { uuid: 'a', name: 'In a project', project_uuid: 'p1' },
        { uuid: 'b', name: 'Loose chat' },
        { uuid: 'c', name: 'Named the other way', project: { uuid: 'p2' } },
        { uuid: 'd', name: 'Under a coordinator', project_uuid: 'chan_01Rgawp1CD2LUdwrGtzJ3izn' },
      ],
    },
  });
  const found = await scanner('claude-chats').scan(ask, nothing, newContext());
  assert.deepEqual(found.map(item => [item.id, item.projectId]), [
    ['claude-a', 'claude-project-p1'],
    ['claude-b', ''],
    ['claude-c', 'claude-project-p2'],
    ['claude-d', 'claude-bot-chan-01Rgawp1CD2LUdwrGtzJ3izn'],
  ]);
});

test('a throttled Claude project list does not go on to ask for coordinators', async () => {
  const ask = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: () => {
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
    'https://claude.ai/v1/code/channels': () => {
      throw Error('channels were asked for');
    },
  });
  await assert.rejects(() => scanner('claude-projects').scan(ask, nothing), /slow down/);
  assert.equal(ask.seen.some(url => url.includes('/v1/code/channels')), false);

  const partial = asker({
    ...twoOrganisations,
    [`https://claude.ai/api/organizations/${CHAT_ORG}/projects`]: url => {
      const offset = Number(new URL(url).searchParams.get('offset'));
      if (offset === 0) return { body: Array.from({ length: 100 }, (_, index) => ({ uuid: `p${index}`, name: 'Row' })) };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
    [`https://claude.ai/api/organizations/${API_ORG}/projects`]: { body: [] },
    'https://claude.ai/v1/code/channels': () => {
      throw Error('channels were asked for');
    },
  });
  const found = await scanner('claude-projects').scan(partial, nothing);
  assert.equal(found.length, 100);
  assert.equal(isThrottled(found), true);
  assert.equal(partial.seen.some(url => url.includes('/v1/code/channels')), false);
});

test('an organization id is a uuid and not a cookie attribute', () => {
  assert.equal(isClaudeOrgId('33333333-3333-4333-8333-333333333333'), true);
  assert.equal(isClaudeOrgId('33333333-3333-4333-8333-333333333333; domain=evil'), false);
  assert.equal(isClaudeOrgId(''), false);
});
