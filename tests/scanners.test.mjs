// The provider scanners against stand-in responses, including the shapes that broke a real import:
// an account whose first Claude organization answers 403, and a list endpoint that returns JSON
// without a list in it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GROK_BOT_URL, GROK_ROSTER_HELLO, IMPORT_EPOCH, MARKS, NEW_CHATS, NOT_INDEXED, SCANNERS, SCAN_ORIGINS, agreedChatSweep, rowsOf, asker as makeAsker, batchEnvelope, copilotChatUrl, copilotConversationId, coverImport, errorDetail, findProviders, geminiPage, grokBotSocketUrl, grokRosterStep, hasOrgGap, held, isClaudeOrgId, isThrottled, isThrottleError, newContext, notesOf, importSummary, isIncomplete, markIncomplete, markOrgGap, projectSweep, restoreContext, retryWithBackoff, scanOrigins, scannersFor, snapshotContext, upgradeImportPending, upgradeImportStamp } from '../browser-extension/providers.js';

const scanner = id => SCANNERS.find(entry => entry.id === id);
const nothing = () => {};

/** Builds an `ask` over a routing table, mirroring what the background page does with statuses. */
function asker(routes) {
  const seen = [];
  const ask = async (url, headers, posted) => {
    seen.push(url);
    // Longest prefix wins, so a specific list route beats the organizations route it sits under.
    const route = Object.keys(routes)
      .filter(key => url.startsWith(key))
      .sort((a, b) => b.length - a.length)[0];
    const answer = route ? routes[route] : { status: 404 };
    const { status = 200, body } = typeof answer === 'function' ? answer(url, headers, posted) : answer;
    if (status === 401 || status === 403) throw Error('signed out.');
    if (status < 200 || status >= 300) throw Error(`that request came back as ${status}.`);
    return body;
  };
  ask.seen = seen;
  return ask;
}

const CHAT_ORG = '11111111-1111-1111-1111-111111111111';
const API_ORG = '22222222-2222-2222-2222-222222222222';
/** The organizations call answers; only one of the two organizations will serve a chat list. */
const twoOrganisations = {
  'https://claude.ai/api/organizations': {
    body: [
      { uuid: API_ORG, name: 'Console', capabilities: ['api'] },
      { uuid: CHAT_ORG, name: 'Personal', capabilities: ['chat', 'claude_pro'] },
    ],
  },
};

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

test('a throttled Grok shared list keeps the projects already read', async () => {
  const ask = async url => {
    if (url.includes('/shared')) throw Error('that service asked us to slow down. Try again in a minute.');
    return { workspaces: [{ workspaceId: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', name: 'Field notes' }] };
  };
  const found = await scanner('grok-projects').scan(ask, nothing);
  assert.equal(found[0].title, 'Field notes');
  assert.equal(isThrottled(found), true);
  assert.equal(isIncomplete(found), true);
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

test('a ChatGPT gizmo cursor is not copied into the import report', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('/api/auth/session')) return { status: 200, data: { accessToken: 'tok' } };
    if (url.includes('/discovery/mine')) return { status: 200, data: { items: [] } };
    if (url.includes('cursor=')) return { status: 200, data: { items: [] } };
    return {
      status: 200,
      data: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }], cursor: 'SECRET-CURSOR' },
    };
  };
  const ask = makeAsker(transport, trace, 'Open chatgpt.com, sign in, and try again.');
  const found = await scanner('chatgpt-projects').scan(ask, nothing);
  assert.equal(found[0].title, 'One');
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET-CURSOR/);
  assert.match(copied, /cursor=redacted/);
});

test('ChatGPT chats are read with the session token from its own page', async () => {
  const seenHeaders = [];
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': (_url, headers) => {
      seenHeaders.push(headers);
      return { body: { items: [{ id: 'c1', title: 'Cover', update_time: 1760000000 }], total: 1 } };
    },
  });
  const found = await scanner('chatgpt-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.url), ['https://chatgpt.com/c/c1']);
  assert.equal(found[0].id, 'chatgpt-c1');
  assert.equal(seenHeaders[0].Authorization, 'Bearer tok');
  // Epoch seconds, not milliseconds, are what this endpoint sends.
  assert.equal(found[0].updated, 1760000000000);
});

test('a signed-out ChatGPT session asks the person to sign in', async () => {
  const ask = asker({ 'https://chatgpt.com/api/auth/session': { body: {} } });
  await assert.rejects(() => scanner('chatgpt-chats').scan(ask, nothing), /sign in/);
});

test('a ChatGPT project stays a project, and a custom GPT in that same list is a bot', async () => {
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: {
        items: [
          { gizmo: { id: 'g-p-123', display: { name: 'Intelcraft' } } },
          { gizmo: { id: 'g-abc', display: { name: 'A custom GPT' } } },
          { gizmo: { id: 'not-a-gizmo', display: { name: 'Ignored' } } },
        ],
      },
    },
  });
  const found = await scanner('chatgpt-projects').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url, item.tags]), [
    ['Intelcraft', 'https://chatgpt.com/g/g-p-123/project', undefined],
    ['A custom GPT', 'https://chatgpt.com/g/g-abc', ['bot']],
  ]);
});

test('a custom GPT on the mine list is catalogued beside projects', async () => {
  const context = newContext();
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: { items: [{ gizmo: { id: 'g-p-123', display: { name: 'Intelcraft' } } }] },
    },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': url => {
      const cursor = new URL(url).searchParams.get('cursor');
      if (cursor === 'next') {
        return { body: { list: { items: [{ resource: { gizmo: { id: 'g-second', display: { name: 'Second bot' } } } }] } } };
      }
      return {
        body: {
          list: {
            items: [
              { resource: { gizmo: { id: 'g-helper', display: { name: 'Helper' }, updated_at: '2026-12-01T00:00:00Z', instructions: 'SECRET PROMPT' } } },
              { resource: { gizmo: { id: 'g-p-123', display: { name: 'Intelcraft' } } } },
            ],
            cursor: 'next',
          },
        },
      };
    },
  });
  const found = await scanner('chatgpt-projects').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => [item.title, item.url, item.tags]), [
    ['Intelcraft', 'https://chatgpt.com/g/g-p-123/project', undefined],
    ['Helper', 'https://chatgpt.com/g/g-helper', ['bot']],
    ['Second bot', 'https://chatgpt.com/g/g-second', ['bot']],
  ]);
  assert.equal(context.bots.has('chatgpt-g-helper'), true);
  assert.equal(isIncomplete(found), false);
  assert.equal(JSON.stringify(found).includes('SECRET'), false);
  assert.deepEqual(
    projectSweep(scanner('chatgpt-projects').sweeps, found),
    scanner('chatgpt-projects').sweeps,
  );
  const chats = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': {
      body: { items: [{ id: 'c2', title: 'Started in a GPT', gizmo_id: 'g-helper' }] },
    },
  });
  const filed = await scanner('chatgpt-chats').scan(chats, nothing, context);
  assert.equal(filed[0].projectId, 'chatgpt-g-helper');
});

test('custom GPTs fall back to the public list, and a failed bot list is not swept', async () => {
  const fallback = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }] },
    },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': { status: 404 },
    'https://chatgpt.com/public-api/gizmos/discovery/mine': {
      body: { items: [{ resource: { gizmo: { id: 'g-pub', display: { name: 'Public bot' } } } }] },
    },
  });
  const found = await scanner('chatgpt-projects').scan(fallback, nothing, newContext());
  assert.deepEqual(found.map(item => [item.title, item.tags]), [
    ['One', undefined],
    ['Public bot', ['bot']],
  ]);
  assert.equal(isIncomplete(found), false);

  const broken = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }] },
    },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': { status: 404 },
    'https://chatgpt.com/public-api/gizmos/discovery/mine': { status: 404 },
  });
  const held = await scanner('chatgpt-projects').scan(broken, nothing, newContext());
  assert.equal(held[0].title, 'One');
  assert.equal(isIncomplete(held), true);
  assert.equal(projectSweep(scanner('chatgpt-projects').sweeps, held), null);
  assert.match(notesOf(held).join(' '), /custom GPTs/);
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
  const manifest = JSON.parse(readFileSync(new URL('../browser-extension/manifest.json', import.meta.url), 'utf8'));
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
  const desktop = readFileSync(new URL('../src/provider-mark.tsx', import.meta.url), 'utf8');
  for (const provider of NEW_CHATS) assert.equal(typeof MARKS[provider.id], 'string');
  assert.equal(typeof MARKS['grok-bot'], 'string');
  for (const path of Object.values(MARKS)) assert.ok(desktop.includes(path), path);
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

test('a ChatGPT chat is filed under its project, and under a custom bot only when that bot was listed', async () => {
  const rows = {
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': {
      body: {
        items: [
          { id: 'c1', title: 'In a project', gizmo_id: 'g-p-123' },
          { id: 'c2', title: 'Started in a GPT', gizmo_id: 'g-abc' },
          { id: 'c3', title: 'Loose chat' },
          { id: 'c4', title: 'Template id', conversation_template_id: 'g-p-9' },
        ],
      },
    },
  };
  const unlisted = await scanner('chatgpt-chats').scan(asker(rows), nothing, newContext());
  assert.deepEqual(unlisted.map(item => [item.id, item.projectId]), [
    ['chatgpt-c1', 'chatgpt-g-p-123'],
    ['chatgpt-c2', ''],
    ['chatgpt-c3', ''],
    ['chatgpt-c4', 'chatgpt-g-p-9'],
  ]);
  assert.match(notesOf(unlisted).join(' '), /not filed under a bot/);
  const context = newContext();
  context.bots.add('chatgpt-g-abc');
  const listed = await scanner('chatgpt-chats').scan(asker(rows), nothing, context);
  assert.equal(listed.find(item => item.id === 'chatgpt-c2').projectId, 'chatgpt-g-abc');
  assert.equal(notesOf(listed).length, 0);
});

test('every page of ChatGPT projects is read, not just the first', async () => {
  const pagesByCursor = {
    '': { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }], cursor: 'next-1' },
    'next-1': { items: [{ gizmo: { id: 'g-p-2', display: { name: 'Two' } } }], cursor: 'next-2' },
    'next-2': { items: [{ gizmo: { id: 'g-p-3', display: { name: 'Three' } } }] },
  };
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': url => ({
      body: pagesByCursor[new URL(url).searchParams.get('cursor') ?? ''],
    }),
  });
  const found = await scanner('chatgpt-projects').scan(ask, nothing, newContext());
  assert.deepEqual(found.map(item => item.title), ['One', 'Two', 'Three']);
});

test('a ChatGPT project list that never ends is not swept', async () => {
  let page = 0;
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': () => {
      page += 1;
      return {
        body: {
          items: [{ gizmo: { id: `g-p-${page}`, display: { name: `P${page}` } } }],
          cursor: `cursor-${page}`,
        },
      };
    },
  });
  const found = await scanner('chatgpt-projects').scan(ask, nothing, newContext());
  assert.equal(isIncomplete(found), true);
  assert.equal(found.length, page);
  assert.equal(projectSweep(scanner('chatgpt-projects').sweeps, found), null);
  assert.match(notesOf(found).join(' '), /not indexed/);
  assert.deepEqual(
    projectSweep(scanner('chatgpt-projects').sweeps, [{ id: 'chatgpt-g-p-1' }]),
    scanner('chatgpt-projects').sweeps,
  );
  assert.equal(
    projectSweep(scanner('chatgpt-projects').sweeps, [{ id: 'chatgpt-g-abc', tags: ['bot'] }]),
    null,
  );
});

test('a repeated cursor ends the list instead of looping', async () => {
  let calls = 0;
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': () => {
      calls += 1;
      // An endpoint that ignores the cursor hands back the same page and the same cursor.
      return { body: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }], cursor: 'same' } };
    },
  });
  const found = await scanner('chatgpt-projects').scan(ask, nothing, newContext());
  assert.equal(found.length, 1);
  assert.ok(calls <= 2, `asked ${calls} times`);
  assert.equal(isIncomplete(found), true);
  assert.equal(projectSweep(scanner('chatgpt-projects').sweeps, found), null);
});

test('a repeated custom-GPT cursor does not sweep, and a slow-down stops the walk', async () => {
  const repeated = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }] },
    },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': () => ({
      body: {
        list: {
          items: [{ resource: { gizmo: { id: 'g-a', display: { name: 'A' } } } }],
          cursor: 'next',
        },
      },
    }),
  });
  const stuck = await scanner('chatgpt-projects').scan(repeated, nothing, newContext());
  assert.deepEqual(stuck.map(item => item.title), ['One', 'A']);
  assert.equal(isIncomplete(stuck), true);
  assert.equal(projectSweep(scanner('chatgpt-projects').sweeps, stuck), null);

  let mine = 0;
  const slowed = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: { items: [{ gizmo: { id: 'g-p-1', display: { name: 'One' } } }] },
    },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': () => {
      mine += 1;
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
    'https://chatgpt.com/public-api/gizmos/discovery/mine': () => {
      throw Error('the public list was asked for');
    },
  });
  const held = await scanner('chatgpt-projects').scan(slowed, nothing, newContext());
  assert.equal(held[0].title, 'One');
  assert.equal(mine, 1);
  assert.equal(isThrottled(held), true);
  assert.equal(isIncomplete(held), true);
  assert.equal(slowed.seen.some(url => url.includes('/public-api/')), false);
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

test('a project that lists its own conversations files them', async () => {
  const context = newContext();
  const projects = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': {
      body: {
        items: [{
          gizmo: { id: 'g-p-9', display: { name: 'Intelcraft' } },
          conversations: [{ id: 'c9' }, { id: 'c10' }],
        }],
      },
    },
  });
  await scanner('chatgpt-projects').scan(projects, nothing, context);

  // The chat list itself says nothing about projects; the project list already did.
  const chats = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': {
      body: { items: [{ id: 'c9', title: 'Nine' }, { id: 'c11', title: 'Eleven' }] },
    },
  });
  const found = await scanner('chatgpt-chats').scan(chats, nothing, context);
  assert.deepEqual(found.map(item => [item.id, item.projectId]), [
    ['chatgpt-c9', 'chatgpt-g-p-9'],
    ['chatgpt-c11', ''],
  ]);
});

test('Grok chats page by token and keep only the link', async () => {
  const ask = asker({
    'https://grok.com/rest/app-chat/conversations': url => {
      if (url.includes('kind=CONVERSATION_KIND_BOT')) return { body: { conversations: [] } };
      if (!url.includes('pageToken=')) {
        return {
          body: {
            conversations: [
              {
                conversationId: '11111111-1111-1111-1111-111111111111',
                title: 'First',
                modifyTime: '2026-12-01T00:00:00.000Z',
                // A message body on the row must not become part of the saved item.
                response: 'the words of the chat',
              },
              { conversationId: 'not a valid id', title: 'Dropped' },
            ],
            nextPageToken: 'page-2',
          },
        };
      }
      return {
        body: {
          conversations: [
            {
              conversationId: '22222222-2222-2222-2222-222222222222',
              title: '  ',
              createTime: '2026-11-01T00:00:00.000Z',
            },
          ],
        },
      };
    },
  });
  const found = await scanner('grok-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.id, item.title, item.url, item.provider, item.type]), [
    ['grok-11111111-1111-1111-1111-111111111111', 'First', 'https://grok.com/c/11111111-1111-1111-1111-111111111111', 'grok', 'chat'],
    ['grok-22222222-2222-2222-2222-222222222222', 'Saved conversation', 'https://grok.com/c/22222222-2222-2222-2222-222222222222', 'grok', 'chat'],
  ]);
  assert.equal(found[0].updated, Date.parse('2026-12-01T00:00:00.000Z'));
  assert.equal('response' in found[0], false);
  assert.deepEqual(Object.keys(found[0]).sort(), ['id', 'provider', 'title', 'type', 'updated', 'url']);
  assert.equal(ask.seen.length, 2);
  assert.match(ask.seen[0], /pageSize=60/);
  assert.match(ask.seen[1], /pageToken=page-2/);
  assert.equal(ask.seen.some(url => url.includes('CONVERSATION_KIND_BOT')), false);
});

test('Grok stops when the next page token repeats, and refuses a response that is not the list', async () => {
  let page = 0;
  const looping = asker({
    'https://grok.com/rest/app-chat/conversations': url => {
      if (url.includes('kind=CONVERSATION_KIND_BOT')) return { body: { conversations: [] } };
      page += 1;
      return {
        body: {
          conversations: [{ conversationId: `id-${page}`, title: 'Next' }],
          nextPageToken: 'again',
        },
      };
    },
  });
  const found = await scanner('grok-chats').scan(looping, nothing);
  assert.deepEqual(found.map(item => item.id), ['grok-id-1', 'grok-id-2']);
  assert.equal(looping.seen.length, 2);
  assert.equal(isIncomplete(found), true);

  const messages = asker({
    'https://grok.com/rest/app-chat/conversations': {
      body: { responses: [{ message: 'hello' }] },
    },
  });
  await assert.rejects(() => scanner('grok-chats').scan(messages, nothing), /could not find a list/);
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

test('ChatGPT and Claude keep paging until the provider returns a short page', async () => {
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': url => {
      const offset = Number(new URL(url).searchParams.get('offset'));
      const count = offset >= 3000 ? 1 : 100;
      return {
        body: {
          items: Array.from({ length: count }, (_, index) => ({ id: `c${offset + index}`, title: 'Chat' })),
        },
      };
    },
  });
  const found = await scanner('chatgpt-chats').scan(ask, nothing);
  assert.equal(found.length, 3001);
  assert.equal(notesOf(found).length, 0);
  assert.ok(ask.seen.some(url => url.includes('offset=3000')));
});

test('a list that never ends is reported instead of looking complete', async () => {
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': url => {
      const offset = Number(new URL(url).searchParams.get('offset'));
      return {
        body: {
          items: Array.from({ length: 100 }, (_, index) => ({ id: `c${offset + index}`, title: 'Chat' })),
        },
      };
    },
  });
  const found = await scanner('chatgpt-chats').scan(ask, nothing);
  assert.equal(found.length, 20000);
  assert.match(notesOf(found).join(' '), /not indexed/);
  assert.equal(isIncomplete(found), true);
  assert.equal(projectSweep({ provider: 'chatgpt', type: 'chat' }, found), null);
});

test('Grok keeps reading until the page token runs out', async () => {
  let page = 0;
  const ask = asker({
    'https://grok.com/rest/app-chat/conversations': url => {
      if (url.includes('kind=CONVERSATION_KIND_BOT')) return { body: { conversations: [] } };
      page += 1;
      const last = page === 31;
      return {
        body: {
          conversations: [{ conversationId: `id-${page}`, title: 'Next' }],
          ...(last ? {} : { nextPageToken: `page-${page + 1}` }),
        },
      };
    },
  });
  const found = await scanner('grok-chats').scan(ask, nothing);
  assert.equal(found.length, 31);
  assert.equal(notesOf(found).length, 0);
});

const grokSession = JSON.parse(readFileSync(new URL('./fixtures/grok.session.json', import.meta.url), 'utf8'));
const FIELD = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const SAME_SHAPE = 'eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee';

test('Grok projects use the session workspace list and do not guess which are bots', async () => {
  const ask = asker({
    'https://grok.com/rest/workspaces/shared': { body: grokSession.shared.body },
    'https://grok.com/rest/workspaces': { body: grokSession.workspaces.body },
  });
  const context = newContext();
  const found = await scanner('grok-projects').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => [item.id, item.title, item.url, item.type, item.provider]), [
    [`grok-project-${FIELD}`, 'Field notes', `https://grok.com/project/${FIELD}`, 'project', 'grok'],
    [`grok-project-${SAME_SHAPE}`, 'Same shape as a bot', `https://grok.com/project/${SAME_SHAPE}`, 'project', 'grok'],
  ]);
  assert.equal(found[0].updated, Date.parse('2026-12-01T12:00:00.000Z'));
  assert.equal(found[0].tags, undefined);
  assert.equal('conversationStarters' in found[0], false);
  assert.equal('isReadonly' in found[0], false);
  assert.deepEqual(context.grokProjects, [FIELD, SAME_SHAPE]);
  assert.equal(isIncomplete(found), false);
  assert.equal(context.grokProjectsIncomplete, false);
  assert.equal(projectSweep(scanner('grok-projects').sweeps, found), null);
  assert.equal(notesOf(found).join(' '), '');
  assert.equal(ask.seen.length, 2);
  assert.match(ask.seen[0], /pageSize=50/);
  assert.match(ask.seen[0], /orderBy=ORDER_BY_LAST_USE_TIME/);
  assert.match(ask.seen[0], /kind=WORKSPACE_KIND_ALL/);
  assert.match(ask.seen[1], /\/rest\/workspaces\/shared\?/);
  assert.doesNotMatch(ask.seen[1], /kind=/);
  assert.ok(ask.seen.every(url => !/\/rest\/workspaces\/[0-9a-f-]{8}/.test(url)));
});

test('a repeated Grok workspace token leaves the list unfinished', async () => {
  const ask = asker({
    'https://grok.com/rest/workspaces/shared': { body: { workspaces: [] } },
    'https://grok.com/rest/workspaces': () => ({
      body: { workspaces: [{ workspaceId: 'ws-1', name: 'One' }], nextPageToken: 'again' },
    }),
  });
  const context = newContext();
  const found = await scanner('grok-projects').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => item.id), ['grok-project-ws-1']);
  assert.equal(isIncomplete(found), true);
  assert.equal(context.grokProjectsIncomplete, true);
  assert.equal(ask.seen.filter(url => !url.includes('/shared')).length, 2);
});

test('the import report redacts a Grok project cursor and a workspace id', async () => {
  const trace = [];
  const transport = async url => {
    const parsed = new URL(url);
    if (parsed.pathname === '/rest/workspaces/shared') return { status: 200, data: { workspaces: [] } };
    if (parsed.pathname === '/rest/workspaces') {
      if (parsed.searchParams.get('pageToken') === 'project-cursor') {
        return { status: 200, data: { workspaces: [{ workspaceId: 'ws-2', name: 'Two' }] } };
      }
      return {
        status: 200,
        data: { workspaces: [{ workspaceId: 'ws-1', name: 'One' }], nextPageToken: 'project-cursor' },
      };
    }
    return { status: 200, data: { conversations: [{ conversationId: 'aaaa', title: 'A' }] } };
  };
  const ask = makeAsker(transport, trace, 'sign in');
  const context = newContext();
  await scanner('grok-projects').scan(ask, nothing, context);
  await scanner('grok-chats').scan(ask, nothing, context);
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /project-cursor/);
  assert.doesNotMatch(copied, /ws-1/);
  assert.doesNotMatch(copied, /ws-2/);
  assert.match(copied, /pageToken=redacted/);
  assert.match(copied, /workspaceId=redacted/);
});

test('Grok follows a project page token, and a full page with none is read again larger', async () => {
  let calls = 0;
  const tokened = asker({
    'https://grok.com/rest/workspaces/shared': { body: { workspaces: [] } },
    'https://grok.com/rest/workspaces': url => {
      if (!url.includes('pageToken=')) {
        return { body: { workspaces: [{ workspaceId: 'ws-1', name: 'One' }], nextPageToken: 'tok-2' } };
      }
      return { body: { workspaces: [{ workspaceId: 'ws-2', name: 'Two' }] } };
    },
  });
  const paged = await scanner('grok-projects').scan(tokened, nothing);
  assert.deepEqual(paged.map(item => item.id), ['grok-project-ws-1', 'grok-project-ws-2']);
  assert.match(tokened.seen[1], /pageToken=tok-2/);

  const capped = asker({
    'https://grok.com/rest/workspaces/shared': { body: { workspaces: [] } },
    'https://grok.com/rest/workspaces': url => {
      calls += 1;
      const size = Number(new URL(url).searchParams.get('pageSize'));
      if (size === 50) {
        return { body: { workspaces: Array.from({ length: 50 }, (_, index) => ({ workspaceId: `p${index}`, name: 'Full' })) } };
      }
      return { body: { workspaces: [{ workspaceId: 'only', name: 'After the cap' }] } };
    },
  });
  const raised = await scanner('grok-projects').scan(capped, nothing);
  assert.deepEqual(raised.map(item => item.id), ['grok-project-only']);
  assert.equal(isIncomplete(raised), false);
  assert.ok(capped.seen.some(url => url.includes('pageSize=200')));
  assert.ok(calls >= 2);
});

test('Grok skips a rejected share, and a shared-list failure does not wipe the projects it did read', async () => {
  const ask = asker({
    'https://grok.com/rest/workspaces/shared': {
      body: {
        workspaces: [
          { workspaceId: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', name: 'Already owned' },
          { workspaceId: 'ffffffff-ffff-4fff-8fff-ffffffffffff', name: 'Shared', shareDecision: 'SHARE_DECISION_ACCEPTED' },
          { workspaceId: '99999999-9999-4999-8999-999999999999', name: 'No thanks', shareDecision: 'SHARE_DECISION_REJECTED' },
        ],
      },
    },
    'https://grok.com/rest/workspaces': {
      body: { workspaces: [{ workspaceId: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', name: 'Field notes' }] },
    },
  });
  const found = await scanner('grok-projects').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Field notes', 'Shared']);

  const broken = asker({
    'https://grok.com/rest/workspaces/shared': { status: 500 },
    'https://grok.com/rest/workspaces': {
      body: { workspaces: [{ workspaceId: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa', name: 'Field notes' }] },
    },
  });
  const kept = await scanner('grok-projects').scan(broken, nothing);
  assert.equal(kept[0].title, 'Field notes');
  assert.equal(isIncomplete(kept), true);
  assert.equal(projectSweep(scanner('grok-projects').sweeps, kept), null);
  assert.match(notesOf(kept).join(' '), /shared projects/);
});

test('a failed owned Grok list still keeps the shared workspaces it could read', async () => {
  const ask = asker({
    'https://grok.com/rest/workspaces/shared': {
      body: { workspaces: [{ workspaceId: 'ffffffff-ffff-4fff-8fff-ffffffffffff', name: 'Shared' }] },
    },
    'https://grok.com/rest/workspaces': { status: 500 },
  });
  const context = newContext();
  const found = await scanner('grok-projects').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => item.title), ['Shared']);
  assert.equal(context.grokProjectsIncomplete, true);
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /your Grok projects/);
});

test('an incomplete Grok project list keeps the chat sweep from deleting', async () => {
  const context = newContext();
  context.grokProjectsIncomplete = true;
  const ask = asker({
    'https://grok.com/rest/app-chat/conversations': {
      body: { conversations: [{ conversationId: 'aaaa', title: 'A' }] },
    },
  });
  const first = await scanner('grok-chats').scan(ask, nothing, context);
  const second = await scanner('grok-chats').scan(ask, nothing, context);
  assert.equal(isIncomplete(first), true);
  assert.equal(isIncomplete(second), true);
  const decision = agreedChatSweep('grok', first, second);
  assert.equal(decision.sweep, null);
  assert.match(decision.reason, /stopped before the list ended/);
});

test('Grok stops reading further project chats when the service asks to slow down', async () => {
  const context = newContext();
  context.grokProjects.push('ws-1', 'ws-2', 'ws-3');
  const seen = [];
  const ask = async url => {
    seen.push(url);
    if (url.includes('workspaceId=')) throw Error('that service asked us to slow down. Try again in a minute.');
    return { conversations: [{ conversationId: 'aaaa', title: 'A' }] };
  };
  const found = await scanner('grok-chats').scan(ask, nothing, context);
  assert.equal(found[0].id, 'grok-aaaa');
  assert.equal(isIncomplete(found), true);
  assert.equal(seen.filter(url => url.includes('workspaceId=')).length, 1);
  assert.match(notesOf(found).join(' '), /slow down/);
});

test('a Grok project list that is not workspaces fails, and a slow-down is not retried', async () => {
  const odd = asker({
    'https://grok.com/rest/workspaces': { body: { projects: [{ workspaceId: 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' }] } },
  });
  await assert.rejects(() => scanner('grok-projects').scan(odd, nothing), /could not find a list/);

  let tries = 0;
  const slow = async () => {
    tries += 1;
    throw Error('that service asked us to slow down. Try again in a minute.');
  };
  await assert.rejects(() => scanner('grok-projects').scan(slow, nothing), /slow down/);
  assert.equal(tries, 1);
});

test('a failed Grok read is tried once with x-xai-request-id and still sends no Authorization', async () => {
  const seen = [];
  let tries = 0;
  const ask = async (url, headers) => {
    tries += 1;
    seen.push({ url, headers });
    if (tries === 1) throw Error('that request came back as 400.');
    if (tries === 2) {
      assert.equal(headers.Authorization, undefined);
      assert.match(headers['x-xai-request-id'], /^[0-9a-f-]{36}$/i);
    }
    if (url.includes('/shared')) return { workspaces: [] };
    return grokSession.workspaces.body;
  };
  const found = await scanner('grok-projects').scan(ask, nothing);
  assert.equal(found.length, 2);
  assert.equal(tries, 3);
  assert.equal(seen[0].headers, undefined);
  assert.ok(seen[1].headers['x-xai-request-id']);
});

test('Grok files a project chat from the session shape and ignores message fields', async () => {
  const loose = '11111111-1111-4111-8111-111111111111';
  const context = newContext();
  context.grokProjects.push(FIELD);
  let projectPage = 0;
  const ask = asker({
    'https://grok.com/rest/app-chat/conversations': url => {
      const parsed = new URL(url);
      if (parsed.searchParams.get('workspaceId') === FIELD) {
        projectPage += 1;
        return { body: projectPage === 1 ? grokSession.projectChats.page : grokSession.projectChats.next };
      }
      return {
        body: {
          conversations: [
            { conversationId: loose, title: 'Loose', modifyTime: '2026-12-01T00:00:00.000Z', workspaces: [] },
            {
              conversationId: 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb',
              title: 'Named on the main list',
              modifyTime: '2026-12-02T00:00:00.000Z',
              response: 'still not stored',
            },
          ],
        },
      };
    },
  });
  const found = await scanner('grok-chats').scan(ask, nothing, context);
  const inside = found.find(item => item.id === 'grok-bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb');
  const second = found.find(item => item.id === 'grok-dddddddd-dddd-4ddd-8ddd-dddddddddddd');
  const free = found.find(item => item.id === `grok-${loose}`);
  assert.equal(inside.projectId, `grok-project-${FIELD}`);
  assert.equal(inside.title, 'Named on the main list');
  assert.equal('response' in inside, false);
  assert.equal('taskResult' in inside, false);
  assert.equal('systemPromptName' in inside, false);
  assert.equal(second.projectId, `grok-project-${FIELD}`);
  assert.equal(second.url, 'https://grok.com/c/dddddddd-dddd-4ddd-8ddd-dddddddddddd');
  assert.equal(free.projectId, undefined);
  assert.match(ask.seen.find(url => url.includes('workspaceId=')), new RegExp(`workspaceId=${FIELD}`));
  assert.match(ask.seen.find(url => url.includes('pageToken=')), /pageToken=cccccccc-cccc-4ccc-8ccc-cccccccccccc/);
});

test('Grok does not stop on a duplicate page when the next token is new', async () => {
  const pages = [
    { conversations: [{ conversationId: 'aaaa', title: 'A' }], nextPageToken: 't1' },
    { conversations: [{ conversationId: 'aaaa', title: 'A' }], nextPageToken: 't2' },
    { conversations: [{ conversationId: 'bbbb', title: 'B' }] },
  ];
  let page = 0;
  const ask = asker({
    'https://grok.com/rest/app-chat/conversations': url => {
      if (url.includes('kind=CONVERSATION_KIND_BOT')) return { body: { conversations: [] } };
      return { body: pages[page++] };
    },
  });
  const found = await scanner('grok-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.id), ['grok-aaaa', 'grok-bbbb']);
  assert.equal(ask.seen.length, 3);
  assert.equal(ask.seen.some(url => url.includes('CONVERSATION_KIND_BOT')), false);
});

test('an organization id is a uuid and not a cookie attribute', () => {
  assert.equal(isClaudeOrgId('33333333-3333-4333-8333-333333333333'), true);
  assert.equal(isClaudeOrgId('33333333-3333-4333-8333-333333333333; domain=evil'), false);
  assert.equal(isClaudeOrgId(''), false);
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

const BOT = 'b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0';
const UNLISTED_BOT = 'a1a1a1a1-a1a1-4a1a-8a1a-a1a1a1a1a1a1';
const LOOSE = '11111111-1111-4111-8111-111111111111';

test('a failed page retry keeps a finished empty bot roster finished', () => {
  const context = newContext();
  context.grokBotsIncomplete = false;
  const saved = snapshotContext(context);
  context.grokBotsIncomplete = true;
  context.grokBots.push('leaked-from-the-page');
  context.grokProjects.push('leaked-project');
  context.bots.add('leaked-bot');
  restoreContext(context, saved);
  assert.equal(context.grokBotsIncomplete, false);
  assert.equal(context.grokProjectsIncomplete, false);
  assert.deepEqual(context.grokBots, []);
  assert.deepEqual(context.grokProjects, []);
  assert.equal(context.bots.size, 0);
});

test('a hidden Grok bot still keeps the chats that exist only on the bot list', async () => {
  const ask = asker({
    [GROK_BOT_URL]: {
      body: { agents: [{ agentId: BOT, name: 'Hidden bot', hiddenFromSidebar: true, status: 'idle', viewerIsOwner: true }] },
    },
    'https://grok.com/rest/app-chat/conversations': url => {
      if (new URL(url).searchParams.get('botAgentId') !== BOT) return { body: { conversations: [] } };
      return {
        body: {
          conversations: [{
            conversationId: 'f0f0f0f0-f0f0-4f0f-8f0f-f0f0f0f0f0f0',
            title: 'Only on the bot list',
            modifyTime: '2026-12-06T00:00:00.000Z',
            kind: 'CONVERSATION_KIND_BOT',
            botAgentId: BOT,
            response: 'the words of the chat',
          }],
        },
      };
    },
  });
  const context = newContext();
  const bots = await scanner('grok-bots').scan(ask, nothing, context);
  assert.equal(bots.length, 0);
  const chats = await scanner('grok-chats').scan(ask, nothing, context);
  const chat = chats.find(item => item.title === 'Only on the bot list');
  assert.equal(chat.projectId, undefined);
  assert.equal(chat.url, 'https://grok.com/c/f0f0f0f0-f0f0-4f0f-8f0f-f0f0f0f0f0f0');
  assert.equal('response' in chat, false);
  assert.match(notesOf(chats).join(' '), /not filed under a bot/);
});

test('the bot socket hello is answered with bot.roster, and a ping is not the list', () => {
  assert.deepEqual(GROK_ROSTER_HELLO, { protocol_version: '1.0.0', kind: 'bot_client' });
  const hello = grokRosterStep({ connection_id: 'c', user_id: 'u' }, false);
  assert.equal(hello.sent, true);
  assert.deepEqual(hello.send, { jsonrpc: '2.0', id: '1', method: 'bot.roster', params: {} });
  const ping = grokRosterStep({ method: 'ping', ts_ms: 5 }, true);
  assert.deepEqual(ping.send, { method: 'pong', ts_ms: 5 });
  assert.equal(ping.done, null);
  const result = grokRosterStep({ jsonrpc: '2.0', id: '1', result: grokSession.bots.body }, true);
  assert.equal(result.done, grokSession.bots.body);
  assert.equal(result.error, null);
  const refused = grokRosterStep({ id: '1', error: { code: 1 } }, true);
  assert.match(refused.error, /refused the bot list/);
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

test('Grok projects, bots, and their chats go through the scanner from the session shape', async () => {
  let projectPage = 0;
  const ask = asker({
    'https://grok.com/rest/workspaces/shared': { body: grokSession.shared.body },
    'https://grok.com/rest/workspaces': { body: grokSession.workspaces.body },
    [GROK_BOT_URL]: { body: grokSession.bots.body },
    'https://grok.com/rest/app-chat/conversations': url => {
      const parsed = new URL(url);
      if (parsed.searchParams.get('botAgentId') === BOT) return { body: grokSession.botChats.body };
      if (parsed.searchParams.get('botAgentId')) return { body: { conversations: [] } };
      const workspaceId = parsed.searchParams.get('workspaceId');
      if (workspaceId) {
        if (workspaceId !== FIELD) return { body: { conversations: [] } };
        projectPage += 1;
        return { body: projectPage === 1 ? grokSession.projectChats.page : grokSession.projectChats.next };
      }
      return {
        body: {
          conversations: [
            { conversationId: LOOSE, title: 'Loose', modifyTime: '2026-12-01T00:00:00.000Z', workspaces: [] },
            {
              conversationId: 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb',
              title: 'Inside the project',
              modifyTime: '2026-12-02T00:00:00.000Z',
              workspaceId: FIELD,
              response: 'the words of the chat',
            },
            {
              conversationId: 'c0c0c0c0-c0c0-4c0c-8c0c-c0c0c0c0c0c0',
              title: 'With the bot',
              modifyTime: '2026-12-05T00:00:00.000Z',
              kind: 'CONVERSATION_KIND_BOT',
              botAgentId: BOT,
              systemPromptName: 'do not store',
              response: 'the words of the chat',
            },
            {
              conversationId: 'e1e1e1e1-e1e1-4e1e-8e1e-e1e1e1e1e1e1',
              title: 'Unlisted bot chat',
              modifyTime: '2026-12-04T00:00:00.000Z',
              kind: 'CONVERSATION_KIND_BOT',
              botAgentId: UNLISTED_BOT,
            },
          ],
        },
      };
    },
  });
  const context = newContext();
  const projects = await scanner('grok-projects').scan(ask, nothing, context);
  const bots = await scanner('grok-bots').scan(ask, nothing, context);
  const chats = await scanner('grok-chats').scan(ask, nothing, context);
  assert.deepEqual(projects.map(item => [item.title, item.url, item.tags]), [
    ['Field notes', `https://grok.com/project/${FIELD}`, undefined],
    ['Same shape as a bot', `https://grok.com/project/${SAME_SHAPE}`, undefined],
  ]);
  assert.deepEqual(bots.map(item => [item.id, item.title, item.type, item.url, item.tags, item.updated]), [
    [`grok-bot-${BOT}`, 'Field bot', 'project', `https://grok.com/bot/${BOT}`, ['bot'], 1765324800000],
  ]);
  assert.equal(context.grokBotsIncomplete, false);
  const filed = id => chats.find(item => item.id === id);
  assert.equal(filed('grok-bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb').projectId, `grok-project-${FIELD}`);
  assert.equal(filed('grok-dddddddd-dddd-4ddd-8ddd-dddddddddddd').projectId, `grok-project-${FIELD}`);
  assert.equal(filed(`grok-c0c0c0c0-c0c0-4c0c-8c0c-c0c0c0c0c0c0`).projectId, `grok-bot-${BOT}`);
  assert.equal(filed('grok-f0f0f0f0-f0f0-4f0f-8f0f-f0f0f0f0f0f0').projectId, `grok-bot-${BOT}`);
  assert.equal(filed('grok-f0f0f0f0-f0f0-4f0f-8f0f-f0f0f0f0f0f0').title, 'Only on the bot list');
  assert.equal(filed(`grok-${LOOSE}`).projectId, undefined);
  assert.equal(filed('grok-e1e1e1e1-e1e1-4e1e-8e1e-e1e1e1e1e1e1').projectId, undefined);
  for (const item of [...projects, ...bots, ...chats]) {
    const text = JSON.stringify(item);
    assert.equal(text.includes('response'), false, item.id);
    assert.equal(text.includes('systemPromptName'), false, item.id);
    assert.equal(text.includes('conversationStarters'), false, item.id);
    assert.equal(text.includes('do not store'), false, item.id);
    assert.equal(text.includes('the words'), false, item.id);
    assert.equal(text.includes('Hidden bot'), false, item.id);
    assert.ok(item.id.length <= 64 && /^[A-Za-z0-9-]+$/.test(item.id), item.id);
  }
  assert.match(notesOf(chats).join(' '), /1 chat started in a Grok bot the bot list did not name/);
  assert.ok(ask.seen.includes(GROK_BOT_URL));
  assert.ok(ask.seen.some(url => url.includes(`botAgentId=${BOT}`)));
  assert.equal(ask.seen.some(url => url.includes('kind=CONVERSATION_KIND_BOT')), false);
  assert.ok(ask.seen.every(url => !url.includes('WORKSPACE_KIND_IMAGINE')));
  assert.ok(ask.seen.every(url => !url.includes('system-prompt')));
  const plain = list => list.map(item => ({ ...item }));
  const round = { projects: plain(projects), bots: plain(bots), chats: plain(chats) };
  const savedPath = new URL('./fixtures/grok.scanned.json', import.meta.url);
  const saved = JSON.parse(readFileSync(savedPath, 'utf8'));
  assert.deepEqual(round, saved);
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

const GEMINI_SESSION = { at: 'session-token', bl: 'boq_test', sid: 'sid-value' };
const GEMINI_PROMPT = 'DO NOT STORE THIS GEM INSTRUCTION';
const GEMINI_CHAT = 'c_aaaabbbbccccdddd';
const GEMINI_GEM = 'da23325c2fca';

function geminiRoutes(byRpc) {
  return asker({
    'https://gemini.google.com/app': { body: GEMINI_SESSION },
    'https://gemini.google.com/_/BardChatUi/data/batchexecute': (url, headers, posted) => {
      const rpc = new URL(url).searchParams.get('rpcids');
      const answer = byRpc[rpc];
      if (!answer) return { status: 404 };
      return typeof answer === 'function' ? answer(url, headers, posted) : answer;
    },
  });
}

function geminiBody(posted) {
  const params = new URLSearchParams(posted);
  const freq = JSON.parse(params.get('f.req'));
  const tuple = freq[0][0];
  return { at: params.get('at'), rpc: tuple[0], payload: JSON.parse(tuple[1]) };
}

test('Gemini gems are bots, preset catalog is not requested, and the prompt is not stored', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, headers, posted) => {
      assert.equal(headers['x-goog-ext-73010989-jspb'], '[0]');
      assert.equal(headers['X-Same-Domain'], '1');
      const { at, rpc, payload } = geminiBody(posted);
      assert.equal(at, 'session-token');
      assert.equal(rpc, 'CNgdBe');
      assert.notEqual(payload[0], 3);
      const retired = ['Gone', '', GEMINI_PROMPT];
      retired[16] = [3];
      const rows = payload[0] === 2
        ? [
          [GEMINI_GEM, ['Field guide', 'a blurb', GEMINI_PROMPT]],
          ['retiredgem', retired],
          ['not a valid id', ['Skipped']],
        ]
        : [['gem-coding-partner', ['Coding partner', 'preset-like', GEMINI_PROMPT]]];
      return { body: [null, '', rows] };
    },
  });
  const context = newContext();
  const found = await scanner('gemini-gems').scan(ask, nothing, context);
  assert.deepEqual(found.map(item => [item.id, item.title, item.url, item.tags, item.type]), [
    [`gemini-gem-${GEMINI_GEM}`, 'Field guide', `https://gemini.google.com/gem/${GEMINI_GEM}`, ['bot'], 'project'],
    ['gemini-gem-gem-coding-partner', 'Coding partner', 'https://gemini.google.com/gem/gem-coding-partner', ['bot'], 'project'],
  ]);
  assert.equal(JSON.stringify(found).includes(GEMINI_PROMPT), false);
  assert.equal(context.geminiGems.has(GEMINI_GEM), true);
  assert.equal(context.geminiGemsIncomplete, true);
  assert.match(notesOf(found).join(' '), /cannot store/);
  assert.equal(scanner('gemini-gems').sweeps, undefined);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, found), null);
  const kinds = ask.seen.filter(url => url.includes('rpcids=CNgdBe'));
  assert.equal(kinds.length, 2);
});

test('a bare Gemini gem list of three rows keeps every gem', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, _headers, posted) => {
      const kind = geminiBody(posted).payload[0];
      if (kind !== 2) return { body: [null, '', []] };
      return { body: [['gem-one', ['First']], ['gem-two', ['Second']], ['gem-three', ['Third']]] };
    },
  });
  const found = await scanner('gemini-gems').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second', 'Third']);
});

test('Gemini chats keep the real URL, file under a gem, and do not store a message', async () => {
  const context = newContext();
  context.geminiGems.add(GEMINI_GEM);
  const ask = geminiRoutes({
    MaZiqc: () => ({
      body: [null, '', [[
        GEMINI_CHAT,
        'Orbit notes',
        'message body that must not be stored',
        null,
        null,
        [1760000000, 0],
        null,
        GEMINI_GEM,
      ]]],
    }),
  });
  const found = await scanner('gemini-chats').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, 'gemini-c-aaaabbbbccccdddd');
  assert.equal(found[0].url, 'https://gemini.google.com/app/aaaabbbbccccdddd');
  assert.equal(found[0].id, 'gemini-c-aaaabbbbccccdddd');
  assert.equal(found[0].projectId, `gemini-gem-${GEMINI_GEM}`);
  assert.equal(found[0].updated, 1760000000000);
  assert.equal(JSON.stringify(found).includes('message body'), false);
  assert.equal(found[0].id.length <= 64 && /^[A-Za-z0-9-]+$/.test(found[0].id), true);
  assert.equal(isIncomplete(found), false);
});

test('a bare Gemini chat list of three rows keeps every chat', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      if (Array.isArray(category) && category[0] === 1) return { body: [null, '', []] };
      return { body: [['c_aa', 'A'], ['c_bb', 'B'], ['c_cc', 'C']] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['A', 'B', 'C']);
});

test('a Gemini rate limit is recorded so the rest of the import can stop', async () => {
  const context = newContext();
  const ask = geminiRoutes({
    CNgdBe: () => { throw Error('that service asked us to slow down. Try again in a minute.'); },
  });
  await assert.rejects(() => scanner('gemini-gems').scan(ask, nothing, context), /slow down/);
  assert.equal(context.rateLimited, true);
});

test('Gemini imports pinned chats that are not in the regular list', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      const pinned = Array.isArray(category) && category[0] === 1;
      const row = pinned ? ['c_pinnedonly', 'Pinned'] : ['c_regularonly', 'Regular'];
      return { body: [null, '', [row]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url]), [
    ['Regular', 'https://gemini.google.com/app/regularonly'],
    ['Pinned', 'https://gemini.google.com/app/pinnedonly'],
  ]);
  assert.equal(isIncomplete(found), false);
});

test('a failed pinned Gemini list keeps the regular chats already read', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const category = geminiBody(posted).payload[2];
      if (Array.isArray(category) && category[0] === 1) throw Error('that request came back as 500.');
      return { body: [null, '', [['c_kept', 'Kept']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.equal(found[0].title, 'Kept');
  assert.equal(found[0].url, 'https://gemini.google.com/app/kept');
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /500/);
  assert.doesNotMatch(notesOf(found).join(' '), /another page/);
});

test('Gemini follows a chat cursor, stops on a repeat, and a rate limit stops the walk', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const parsed = geminiBody(posted);
      const category = parsed.payload[2];
      if (Array.isArray(category) && category[0] === 1) return { body: [null, '', []] };
      const cursor = parsed.payload[1];
      if (cursor == null) return { body: [null, 'cursor-1', [['c_pageone', 'First']]] };
      if (cursor === 'cursor-1') return { body: [null, 'cursor-1', [['c_pagetwo', 'Second']]] };
      return { body: [null, 'cursor-2', [['c_pagethree', 'Third']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second']);
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /another page/);

  let calls = 0;
  const slow = geminiRoutes({
    MaZiqc: () => {
      calls += 1;
      if (calls === 1) return { body: [null, 'next', [['c_kept', 'Kept']]] };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  const partial = await scanner('gemini-chats').scan(slow, nothing);
  assert.equal(partial[0].title, 'Kept');
  assert.equal(calls, 2);
  assert.equal(isIncomplete(partial), true);
  assert.match(notesOf(partial).join(' '), /slow down/);
});

test('a full Gemini page with no cursor stays unfinished, and a short page ends', async () => {
  const full = geminiRoutes({
    MaZiqc: () => ({ body: [null, '', Array.from({ length: 20 }, (_, index) => [`c_row${index}`, 'Row'])] }),
  });
  const many = await scanner('gemini-chats').scan(full, nothing);
  assert.equal(many.length, 20);
  assert.equal(isIncomplete(many), true);

  const short = geminiRoutes({
    MaZiqc: () => ({ body: [null, null, [['c_only', 'Only']]] }),
  });
  const one = await scanner('gemini-chats').scan(short, nothing);
  assert.equal(one.length, 1);
  assert.equal(isIncomplete(one), false);
});

test('the Gemini import report redacts the session and does not record a title or token', async () => {
  const token = 'SECRET-AT-TOKEN';
  const sid = 'SECRET-SID';
  const title = 'SECRET TITLE';
  const inner = [null, '', [['c_visibleid', title]]];
  const frame = JSON.stringify([['wrb.fr', 'MaZiqc', JSON.stringify(inner)]]);
  const text = `)]}'\n${frame.length}\n${frame}`;
  const trace = [];
  const transport = async url => {
    if (new URL(url).pathname === '/app') {
      return { status: 200, text: `<html>"SNlM0e":"${token}","cfb2h":"boq_test","FdrFJe":"${sid}"</html>` };
    }
    return { status: 200, text };
  };
  const ask = makeAsker(transport, trace, 'Open gemini.google.com, sign in, and try again.');
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.equal(found[0].title, title);
  assert.equal(found[0].url, 'https://gemini.google.com/app/visibleid');
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET/);
  assert.doesNotMatch(copied, /visibleid/);
  assert.match(copied, /f\.sid=redacted/);
  assert.match(copied, /rpcids=MaZiqc/);
  const session = geminiPage(`"SNlM0e":"${token}","cfb2h":"boq_test","FdrFJe":"${sid}"`);
  assert.equal(session.at, token);
  assert.equal(batchEnvelope(text).batch.MaZiqc[2][0][1], title);
});

test('Gemini says when the list is not a list, and a missing page token is not a silent success', async () => {
  const ask = geminiRoutes({
    MaZiqc: () => ({ body: { detail: 'nope' } }),
    CNgdBe: () => ({ body: { detail: 'nope' } }),
  });
  await assert.rejects(() => scanner('gemini-chats').scan(ask, nothing), /could not find a list/);
  await assert.rejects(() => scanner('gemini-gems').scan(geminiRoutes({
    CNgdBe: () => ({ body: { detail: 'nope' } }),
  }), nothing), /could not find a list/);
});

const COPILOT = 'https://copilot.microsoft.com/c/api/conversations';

test('Copilot chats keep the real URL and drop message bodies', async () => {
  const ask = asker({
    [COPILOT]: url => {
      assert.match(url, /api-version=2/);
      return {
        body: {
          results: [{
            id: 'chat_one',
            title: 'Orbit notes',
            updatedAt: '2026-12-01T00:00:00.000Z',
            messages: [{ text: 'private message' }],
          }],
          next: null,
        },
      };
    },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, 'copilot-chat-1one');
  assert.equal(found[0].url, 'https://copilot.microsoft.com/chats/chat_one');
  assert.equal(found[0].title, 'Orbit notes');
  assert.equal(JSON.stringify(found).includes('private message'), false);
  assert.equal(found[0].id.length <= 64 && /^[A-Za-z0-9-]+$/.test(found[0].id), true);
  assert.equal(isIncomplete(found), false);
  assert.equal(scanner('copilot-chats').sweeps, undefined);
});

test('Copilot follows next, stops on a repeat or a foreign cursor, and a rate limit stops the walk', async () => {
  let page = 0;
  const ask = asker({
    [COPILOT]: url => {
      page += 1;
      if (!url.includes('cursor=')) return { body: { results: [{ id: 'a1', title: 'First' }], next: '/c/api/conversations?cursor=page-2' } };
      if (url.includes('cursor=page-2')) return { body: { results: [{ id: 'a2', title: 'Second' }], next: '/c/api/conversations?cursor=page-2' } };
      return { body: { results: [{ id: 'a3', title: 'Third' }] } };
    },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['First', 'Second']);
  assert.equal(isIncomplete(found), true);
  assert.equal(page, 2);

  const foreign = asker({
    [COPILOT]: () => ({ body: { results: [{ id: 'kept', title: 'Kept' }], next: 'https://evil.example/c/api/conversations?cursor=no' } }),
  });
  const stopped = await scanner('copilot-chats').scan(foreign, nothing);
  assert.equal(stopped[0].title, 'Kept');
  assert.equal(isIncomplete(stopped), true);
  assert.equal(foreign.seen.length, 1);

  let calls = 0;
  const slow = asker({
    [COPILOT]: () => {
      calls += 1;
      if (calls === 1) return { body: { results: [{ id: 'kept', title: 'Kept' }], next: '/c/api/conversations?cursor=more' } };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  const partial = await scanner('copilot-chats').scan(slow, nothing);
  assert.equal(calls, 2);
  assert.equal(partial[0].title, 'Kept');
  assert.match(notesOf(partial).join(' '), /slow down/);
});

test('the Copilot import report redacts the continuation cursor and not the title', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('cursor=')) return { status: 200, data: { results: [], next: null } };
    return {
      status: 200,
      data: { results: [{ id: 'visible', title: 'SECRET TITLE' }], next: '/c/api/conversations?cursor=SECRET-CURSOR' },
    };
  };
  const ask = makeAsker(transport, trace, 'Open copilot.microsoft.com, sign in, and try again.');
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found[0].title, 'SECRET TITLE');
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET/);
  assert.match(copied, /cursor=redacted/);
});

test('Copilot says when the conversation list is not a list', async () => {
  const ask = asker({ [COPILOT]: { body: { detail: 'nope' } } });
  await assert.rejects(() => scanner('copilot-chats').scan(ask, nothing), /could not find a list/);
});

test('Copilot keeps chats whose ids differ only by underscore and hyphen', async () => {
  const list = {
    results: [
      { id: 'chat_one', title: 'Under' },
      { id: 'chat-one', title: 'Hyphen' },
    ],
    next: null,
  };
  const ask = asker({ [COPILOT]: { body: list } });
  const first = await scanner('copilot-chats').scan(ask, nothing);
  const second = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(first.map(item => [item.id, item.url]), [
    ['copilot-chat-1one', 'https://copilot.microsoft.com/chats/chat_one'],
    ['copilot-chat-0one', 'https://copilot.microsoft.com/chats/chat-one'],
  ]);
  assert.deepEqual(second.map(item => item.id), first.map(item => item.id));
});

test('Copilot does not follow a transcript URL as the next page', async () => {
  const ask = asker({
    [COPILOT]: () => ({
      body: {
        results: [{ id: 'kept', title: 'Kept' }],
        next: '/c/api/conversations/kept/history?api-version=2',
      },
    }),
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found[0].title, 'Kept');
  assert.equal(isIncomplete(found), true);
  assert.equal(ask.seen.some(url => url.includes('/history')), false);
});

test('a Copilot row that cannot be stored is reported, and a duplicate is not', async () => {
  const ask = asker({
    [COPILOT]: {
      body: {
        results: [
          { id: 'ok', title: 'Kept' },
          { id: 'ok', title: 'Kept again' },
          { id: '', conversationId: 'bad id', title: 'Rejected' },
        ],
        next: null,
      },
    },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Kept']);
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /1 Copilot chat/);
});

test('a Copilot continuation token is redacted whatever it is called', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('continuationToken=')) return { status: 200, data: { results: [], next: null } };
    return {
      status: 200,
      data: {
        results: [{ id: 'visible', title: 'Kept' }],
        next: '/c/api/conversations?continuationToken=SECRET-TOKEN',
      },
    };
  };
  const ask = makeAsker(transport, trace, 'sign in');
  await scanner('copilot-chats').scan(ask, nothing);
  const copied = trace.map(row => row.url).join('\n');
  assert.doesNotMatch(copied, /SECRET-TOKEN/);
  assert.match(copied, /continuationToken=redacted/);
  assert.match(copied, /api-version=2/);
});

test('a Copilot tab is saved only when it is one conversation', () => {
  assert.equal(copilotConversationId('/chats/chat_one'), 'chat_one');
  assert.equal(copilotConversationId('/'), '');
  assert.equal(copilotConversationId('/chats/'), '');
  assert.equal(copilotChatUrl('/chats/chat_one'), 'https://copilot.microsoft.com/chats/chat_one');
  assert.equal(copilotChatUrl('/chats/chat_one/'), 'https://copilot.microsoft.com/chats/chat_one');
  assert.equal(copilotChatUrl('/'), '');
});

const GROK_USER = 'https://grok.com/rest/auth/get-user';
const GROK_UID = 'user-abc-123';

test('the bot socket carries the session user id, and that id is not stored or copied', async () => {
  assert.equal(grokBotSocketUrl(GROK_UID), `${GROK_BOT_URL}?uid=${GROK_UID}`);
  assert.equal(grokBotSocketUrl(''), GROK_BOT_URL);
  assert.equal(grokBotSocketUrl('not an id'), GROK_BOT_URL);
  const email = 'owner@example.com';
  const trace = [];
  const transport = async url => {
    if (url.startsWith(GROK_USER)) {
      return { status: 200, data: { userId: GROK_UID, email, givenName: 'Owner' } };
    }
    assert.equal(url, `${GROK_BOT_URL}?uid=${GROK_UID}`);
    return {
      status: 200,
      data: {
        agents: [{
          agentId: BOT,
          name: 'Field bot',
          status: 'idle',
          viewerIsOwner: true,
          lastTurnAt: 1765324800000,
          instructions: 'do not store this prompt',
        }],
      },
    };
  };
  const ask = makeAsker(transport, trace, 'Open grok.com, sign in, and try again.');
  const context = newContext();
  const found = await scanner('grok-bots').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].tags[0], 'bot');
  assert.equal(found[0].type, 'project');
  assert.equal(found[0].url, `https://grok.com/bot/${BOT}`);
  assert.equal(context.grokBotsIncomplete, false);
  assert.equal(JSON.stringify(found).includes(email), false);
  assert.equal(JSON.stringify(found).includes('do not store'), false);
  assert.equal(JSON.stringify(found).includes(GROK_UID), false);
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, new RegExp(GROK_UID));
  assert.doesNotMatch(copied, /owner@example.com/);
  assert.match(copied, /uid=redacted/);
  assert.equal(projectSweep(scanner('grok-bots').sweeps, found), null);
});

test('a missing Grok account row still reads the bare bot socket', async () => {
  const ask = asker({
    [GROK_USER]: { status: 404 },
    [GROK_BOT_URL]: { body: { agents: [{ agentId: BOT, name: 'Field bot', lastTurnAt: 1765324800000 }] } },
  });
  const found = await scanner('grok-bots').scan(ask, nothing);
  assert.equal(found[0].id, `grok-bot-${BOT}`);
  assert.deepEqual(found[0].tags, ['bot']);
  assert.ok(ask.seen.includes(GROK_BOT_URL));
  assert.equal(ask.seen.some(url => url.includes('uid=')), false);
});

test('a Grok account read that is told to slow down does not open the bot socket or sweep', async () => {
  const context = newContext();
  const ask = asker({
    [GROK_USER]: () => {
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
    [GROK_BOT_URL]: { body: { agents: [{ agentId: BOT, name: 'Should not be read' }] } },
  });
  await assert.rejects(() => scanner('grok-bots').scan(ask, nothing, context), /slow down/);
  assert.equal(context.grokBotsIncomplete, true);
  assert.equal(ask.seen.some(url => url.startsWith('wss:')), false);
  assert.equal(projectSweep(scanner('grok-bots').sweeps, []), null);
});

test('a refused uid still keeps bots from the bare socket, and two failures stay unfinished', async () => {
  const kept = asker({
    [GROK_USER]: { body: { userId: GROK_UID } },
    [GROK_BOT_URL]: url => {
      if (url.includes('uid=')) return { status: 500 };
      return { body: { agents: [{ agentId: BOT, name: 'Field bot', lastTurnAt: 1 }] } };
    },
  });
  const found = await scanner('grok-bots').scan(kept, nothing);
  assert.equal(found[0].title, 'Field bot');
  assert.equal(isIncomplete(found), false);

  const context = newContext();
  const both = asker({
    [GROK_USER]: { body: { userId: GROK_UID } },
    [GROK_BOT_URL]: { status: 500 },
  });
  await assert.rejects(() => scanner('grok-bots').scan(both, nothing, context), /500/);
  assert.equal(context.grokBotsIncomplete, true);
  assert.equal(projectSweep(scanner('grok-bots').sweeps, []), null);
});

test('an empty classic Gemini page is not the end when the sidebar list has chats', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      const sidebar = payload[0] === 29;
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (!sidebar) return { body: [null, '', []] };
      return {
        body: [null, '', [[
          GEMINI_CHAT,
          'From the sidebar',
          'message body that must not be stored',
          null,
          null,
          [1760000000, 0],
          null,
          GEMINI_GEM,
        ]]],
      };
    },
  });
  const context = newContext();
  context.geminiGems.add(GEMINI_GEM);
  const found = await scanner('gemini-chats').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].title, 'From the sidebar');
  assert.equal(found[0].url, 'https://gemini.google.com/app/aaaabbbbccccdddd');
  assert.equal(found[0].projectId, `gemini-gem-${GEMINI_GEM}`);
  assert.equal(JSON.stringify(found).includes('message body'), false);
  assert.equal(isIncomplete(found), false);
});

test('a Gemini chat list that is not a list tries the sidebar before giving up', async () => {
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      if (payload[0] !== 29) return { body: { detail: 'retired shape' } };
      return { body: [null, '', [['c_side', 'Sidebar only']]] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Sidebar only']);
  assert.equal(found[0].url, 'https://gemini.google.com/app/side');
});

test('a bare Gemini page hands its cursor to the classic list', async () => {
  const payloads = [];
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      payloads.push(payload);
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (payload[0] === 20 && payload[1] == null) return { body: { detail: 'retired shape' } };
      if (payload[0] === 29) return { body: { detail: 'retired shape' } };
      if (payload[0] === 200) return { body: [null, 'next-1', [['c_tripplan', 'Trip plan']]] };
      if (payload[0] === 20 && payload[1] === 'next-1') return { body: [null, '', [['c_tripbudget', 'Trip budget']]] };
      return { body: [null, '', []] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Trip plan', 'Trip budget']);
  assert.equal(isIncomplete(found), false);
  assert.deepEqual(payloads.filter(payload => !Array.isArray(payload[2]) || payload[2][0] !== 1), [
    [20, null, [0, null, 1]],
    [29, null, [null, null, 1, null, null, null, null, null, null, 1]],
    [200],
    [20, 'next-1', [0, null, 1]],
  ]);
});

test('an empty Gemini sidebar still tries the bare list when the classic page was not a list', async () => {
  const payloads = [];
  const ask = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      const { payload } = geminiBody(posted);
      payloads.push(payload[0]);
      const pinned = Array.isArray(payload[2]) && payload[2][0] === 1;
      if (pinned) return { body: [null, '', []] };
      if (payload[0] === 20) return { body: { detail: 'retired shape' } };
      if (payload[0] === 29) return { body: [null, '', []] };
      if (payload[0] === 200) return { body: [null, '', [['c_tripplan', 'Trip plan']]] };
      return { body: [null, '', []] };
    },
  });
  const found = await scanner('gemini-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url]), [
    ['Trip plan', 'https://gemini.google.com/app/tripplan'],
  ]);
  assert.equal(isIncomplete(found), false);
  assert.deepEqual(payloads, [20, 29, 200, 20]);

  let calls = 0;
  const slow = geminiRoutes({
    MaZiqc: (_url, _headers, posted) => {
      calls += 1;
      const { payload } = geminiBody(posted);
      if (payload[0] === 20) return { body: { detail: 'retired shape' } };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  await assert.rejects(() => scanner('gemini-chats').scan(slow, nothing), /slow down/);
  assert.equal(calls, 2);
});

test('a Gemini rate limit does not switch shapes or sweep the gems already refused', async () => {
  let calls = 0;
  const ask = geminiRoutes({
    MaZiqc: () => {
      calls += 1;
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
  });
  const context = newContext();
  await assert.rejects(() => scanner('gemini-chats').scan(ask, nothing, context), /slow down/);
  assert.equal(calls, 1);
  assert.equal(context.rateLimited, true);
  const gems = [];
  markIncomplete(gems);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, gems), null);
  assert.equal(projectSweep(scanner('gemini-chats').sweeps, gems), null);
});

test('a failed Gemini gem list keeps the gems it already read and does not sweep', async () => {
  const ask = geminiRoutes({
    CNgdBe: (_url, _headers, posted) => {
      const kind = geminiBody(posted).payload[0];
      if (kind === 2) return { body: [null, '', [[GEMINI_GEM, ['Kept gem']]]] };
      throw Error('that request came back as 500.');
    },
  });
  const context = newContext();
  const found = await scanner('gemini-gems').scan(ask, nothing, context);
  assert.equal(found[0].title, 'Kept gem');
  assert.deepEqual(found[0].tags, ['bot']);
  assert.equal(isIncomplete(found), true);
  assert.equal(context.geminiGemsIncomplete, true);
  assert.equal(projectSweep(scanner('gemini-gems').sweeps, found), null);
  assert.equal(JSON.stringify(found).includes(GEMINI_PROMPT), false);
});

const COPILOT_AGENTS = 'https://copilot.microsoft.com/c/api/agents';
const COPILOT_GPTS = 'https://copilot.microsoft.com/c/api/customgpts';

test('Copilot agents are bots, chats file under them, and instructions are not stored', async () => {
  const prompt = 'DO NOT STORE THIS AGENT INSTRUCTION';
  const ask = asker({
    [COPILOT_AGENTS]: {
      body: {
        agents: [
          { id: 'agent_one', name: 'Field agent', updatedAt: '2026-12-01T00:00:00.000Z', instructions: prompt, description: prompt },
          { id: 'not a valid id', name: 'Skipped' },
        ],
        next: null,
      },
    },
    [COPILOT]: {
      body: {
        results: [
          { id: 'chat_one', title: 'With the agent', updatedAt: '2026-12-02T00:00:00.000Z', agentId: 'agent_one', messages: [{ text: prompt }] },
          { id: 'chat_two', title: 'Unlisted agent', updatedAt: '2026-12-03T00:00:00.000Z', gptId: 'gpt_missing', messages: [{ text: prompt }] },
          { id: 'chat_three', title: 'Plain', updatedAt: '2026-12-04T00:00:00.000Z' },
        ],
        next: null,
      },
    },
  });
  const context = newContext();
  const agents = await scanner('copilot-agents').scan(ask, nothing, context);
  const chats = await scanner('copilot-chats').scan(ask, nothing, context);
  assert.deepEqual(agents.map(item => [item.id, item.title, item.type, item.url, item.tags]), [
    ['copilot-bot-agent-1one', 'Field agent', 'project', 'https://copilot.microsoft.com/agents/agent_one', ['bot']],
  ]);
  assert.equal(context.copilotAgentsIncomplete, true);
  assert.equal(context.copilotAgents.has('agent_one'), true);
  const filed = chats.find(item => item.title === 'With the agent');
  assert.equal(filed.projectId, 'copilot-bot-agent-1one');
  assert.equal(filed.url, 'https://copilot.microsoft.com/chats/chat_one');
  assert.equal(chats.find(item => item.title === 'Unlisted agent').projectId, undefined);
  assert.equal(chats.find(item => item.title === 'Plain').projectId, undefined);
  assert.match(notesOf(chats).join(' '), /1 chat started in a Copilot agent the agent list did not name/);
  assert.match(notesOf(agents).join(' '), /cannot store/);
  assert.equal(isIncomplete(agents), true);
  for (const item of [...agents, ...chats]) {
    assert.equal(JSON.stringify(item).includes(prompt), false, item.id);
    assert.equal(JSON.stringify(item).includes('messages'), false, item.id);
  }
  assert.equal(projectSweep(scanner('copilot-agents').sweeps, agents), null);
  assert.ok(ask.seen.every(url => !url.includes('customgpts')));
});

test('Copilot agents fall back when the first list is missing, and a failure is not swept', async () => {
  const ask = asker({
    [COPILOT_AGENTS]: { status: 404 },
    [COPILOT_GPTS]: { body: { gpts: [{ id: 'gpt-one', displayName: 'Custom GPT' }] } },
  });
  const found = await scanner('copilot-agents').scan(ask, nothing);
  assert.equal(found[0].title, 'Custom GPT');
  assert.deepEqual(found[0].tags, ['bot']);
  assert.equal(found[0].url, 'https://copilot.microsoft.com/agents/gpt-one');
  assert.equal(isIncomplete(found), false);

  const context = newContext();
  const refused = asker({
    [COPILOT_AGENTS]: { status: 404 },
    [COPILOT_GPTS]: { status: 500 },
  });
  await assert.rejects(() => scanner('copilot-agents').scan(refused, nothing, context), /500/);
  assert.equal(context.copilotAgentsIncomplete, true);
  assert.equal(projectSweep(scanner('copilot-agents').sweeps, []), null);
});

test('a Copilot agent rate limit stops the walk, and a repeated cursor stays unfinished', async () => {
  let calls = 0;
  const slow = asker({
    [COPILOT_AGENTS]: () => {
      calls += 1;
      if (calls === 1) return { body: { agents: [{ id: 'agent-one', name: 'Kept' }], next: '/c/api/agents?cursor=next' } };
      throw Error('that service asked us to slow down. Try again in a minute.');
    },
    [COPILOT_GPTS]: { body: { gpts: [{ id: 'should-not', name: 'No' }] } },
  });
  const partial = await scanner('copilot-agents').scan(slow, nothing);
  assert.equal(partial[0].title, 'Kept');
  assert.equal(calls, 2);
  assert.equal(isIncomplete(partial), true);
  assert.equal(isThrottled(partial), true);
  assert.ok(slow.seen.every(url => !url.includes('customgpts')));
  assert.equal(projectSweep(scanner('copilot-agents').sweeps, partial), null);

  const repeat = asker({
    [COPILOT_AGENTS]: url => {
      if (url.includes('cursor=')) return { body: { agents: [{ id: 'agent-two', name: 'Second' }], next: '/c/api/agents?cursor=SECRET-CURSOR' } };
      return { body: { agents: [{ id: 'agent-one', name: 'First' }], next: '/c/api/agents?cursor=SECRET-CURSOR' } };
    },
  });
  const stopped = await scanner('copilot-agents').scan(repeat, nothing);
  assert.deepEqual(stopped.map(item => item.title), ['First', 'Second']);
  assert.equal(isIncomplete(stopped), true);
  assert.match(notesOf(stopped).join(' '), /another page of agents/);
});

test('the Copilot agent report redacts the cursor and not the agent name', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('cursor=')) return { status: 200, data: { agents: [], next: '' } };
    return {
      status: 200,
      data: {
        agents: [{ id: 'agent-one', name: 'Visible agent', instructions: 'SECRET-PROMPT' }],
        next: '/c/api/agents?cursor=SECRET-CURSOR',
      },
    };
  };
  const ask = makeAsker(transport, trace, 'Open copilot.microsoft.com, sign in, and try again.');
  const found = await scanner('copilot-agents').scan(ask, nothing);
  assert.equal(found[0].title, 'Visible agent');
  assert.equal(JSON.stringify(found).includes('SECRET-PROMPT'), false);
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET/);
  assert.match(copied, /cursor=redacted/);
});

test('Grok bot chats query per botAgentId, redact it in the trace, and log a 400 body', async () => {
  const trace = [];
  const botIdsSeen = new Set();
  const transport = async url => {
    const parsed = new URL(url);
    const botId = parsed.searchParams.get('botAgentId');
    if (botId) {
      botIdsSeen.add(botId);
      return {
        status: 400,
        data: { code: 'INVALID_ARGUMENT', message: 'unsupported filter parameter' },
        text: '{"code":"INVALID_ARGUMENT","message":"unsupported filter parameter"}',
      };
    }
    return {
      status: 200,
      data: {
        conversations: [{ conversationId: LOOSE, title: 'Main chat', modifyTime: '2026-12-01T00:00:00.000Z' }],
      },
    };
  };
  const ask = makeAsker(transport, trace, 'Open grok.com, sign in, and try again.');
  const context = newContext();
  context.grokBots.push(BOT, UNLISTED_BOT);
  const found = await scanner('grok-chats').scan(ask, nothing, context);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, `grok-${LOOSE}`);
  // Stops after the first bot's 400 rather than querying every remaining bot.
  assert.deepEqual([...botIdsSeen], [BOT]);
  assert.equal(isIncomplete(found), true);
  assert.match(notesOf(found).join(' '), /came back as 400/);
  const botTrace = trace.find(row => row.status === 400);
  assert.ok(botTrace);
  assert.match(botTrace.url, /botAgentId=redacted/);
  assert.equal(botTrace.url.includes(BOT), false);
  assert.equal(botTrace.url.includes('CONVERSATION_KIND_BOT'), false);
  assert.match(botTrace.held, /INVALID_ARGUMENT: unsupported filter parameter/);
  assert.equal(errorDetail({ error: { code: 'bad_request', message: 'unknown kind' } }), 'bad_request: unknown kind');
  assert.equal(errorDetail({ message: 'bad user alice@example.com id 11111111-1111-4111-8111-111111111111' }), 'bad user redacted id redacted');
  assert.equal(errorDetail(undefined), '');
});

test('Grok /ws/bot/ retries a cold-start no-response with backoff and does not retry a refusal', async () => {
  const delaysSeen = [];
  let attempts = 0;
  const ok = await retryWithBackoff(
    async () => {
      attempts += 1;
      if (attempts < 3) throw Object.assign(Error('no response'), { noResponse: true });
      return 'connected';
    },
    {
      delays: [400, 1200],
      shouldRetry: failure => failure?.noResponse === true,
      sleep: async ms => { delaysSeen.push(ms); },
    },
  );
  assert.equal(ok, 'connected');
  assert.equal(attempts, 3);
  assert.deepEqual(delaysSeen, [400, 1200]);

  let refusedAttempts = 0;
  await assert.rejects(
    () => retryWithBackoff(
      async () => {
        refusedAttempts += 1;
        throw Object.assign(Error('grok.com refused the bot list.'), { noResponse: false });
      },
      {
        delays: [400, 1200],
        shouldRetry: failure => failure?.noResponse === true,
        sleep: async () => { throw Error('should not sleep on refusal'); },
      },
    ),
    /refused the bot list/,
  );
  assert.equal(refusedAttempts, 1);
});

test('ChatGPT follows server-capped page limits and walks per-project conversations with redacted trace', async () => {
  const trace = [];
  const PROJECT = 'g-p-67111111111111111111111111111111';
  const transport = async url => {
    if (url.endsWith('/api/auth/session')) return { status: 200, data: { accessToken: 'SECRET-TOK' } };
    if (url.includes('/backend-api/gizmos/snorlax/sidebar')) {
      return {
        status: 200,
        data: {
          items: [{ gizmo: { gizmo: { id: PROJECT, display: { name: 'Roadmap' } } } }],
          cursor: null,
        },
      };
    }
    if (url.includes(`/backend-api/gizmos/${PROJECT}/conversations`)) {
      return {
        status: 200,
        data: {
          items: [{ id: 'proj-only-chat', title: 'Only inside project', update_time: 1700000005 }],
          cursor: null,
        },
      };
    }
    if (url.includes('/backend-api/conversations')) {
      const offset = Number(new URL(url).searchParams.get('offset'));
      // Server caps each page at 28 even though limit=100 was requested, with total=30.
      if (offset === 0) {
        return {
          status: 200,
          data: {
            limit: 28,
            total: 30,
            items: Array.from({ length: 28 }, (_, i) => ({ id: `chat-${i}`, title: `Chat ${i}` })),
          },
        };
      }
      return {
        status: 200,
        data: {
          limit: 28,
          total: 30,
          items: [
            { id: 'chat-28', title: 'Chat 28' },
            { id: 'chat-29', title: 'Chat 29' },
          ],
        },
      };
    }
    return { status: 404, data: {} };
  };
  const ask = makeAsker(transport, trace, 'Open chatgpt.com, sign in, and try again.');
  const context = newContext();
  const projects = await scanner('chatgpt-projects').scan(ask, nothing, context);
  assert.equal(projects.length, 1);
  assert.deepEqual(context.chatgptProjects, [PROJECT]);
  const chats = await scanner('chatgpt-chats').scan(ask, nothing, context);
  assert.equal(chats.length, 31);
  const projectChat = chats.find(item => item.id === 'chatgpt-proj-only-chat');
  assert.ok(projectChat);
  assert.equal(projectChat.projectId, `chatgpt-${PROJECT}`);
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.match(copied, /\/backend-api\/conversations\?.*offset=28/);
  assert.match(copied, /\/backend-api\/gizmos\/redacted\/conversations/);
  assert.equal(copied.includes(PROJECT), false);
  assert.equal(copied.includes('SECRET-TOK'), false);
});

test('scanOrigins includes m365.cloud.microsoft when Copilot is on and drops it when Copilot is off', () => {
  assert.ok(SCAN_ORIGINS.includes('https://m365.cloud.microsoft/*'));
  assert.ok(scanOrigins().includes('https://m365.cloud.microsoft/*'));
  assert.equal(scanOrigins({ copilot: false }).includes('https://m365.cloud.microsoft/*'), false);
});

test('incomplete ChatGPT project scan or per-project 404 keeps chat sweep from deleting saved chats', async () => {
  const PROJECT = 'g-p-67222222222222222222222222222222';
  const ask = asker({
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok' } },
    'https://chatgpt.com/backend-api/conversations': {
      body: { items: [{ id: 'c1', title: 'Main chat' }] },
    },
    [`https://chatgpt.com/backend-api/gizmos/${PROJECT}/conversations`]: { status: 404 },
  });
  const missingProject = newContext();
  missingProject.chatgptProjects.push(PROJECT);
  const chatsOn404 = await scanner('chatgpt-chats').scan(ask, nothing, missingProject);
  assert.equal(isIncomplete(chatsOn404), true);
  assert.equal(agreedChatSweep('chatgpt', chatsOn404, chatsOn404).sweep, null);

  const partialProjects = newContext();
  partialProjects.chatgptProjectsIncomplete = true;
  const chatsOnGap = await scanner('chatgpt-chats').scan(ask, nothing, partialProjects);
  assert.equal(isIncomplete(chatsOnGap), true);
  assert.equal(agreedChatSweep('chatgpt', chatsOnGap, chatsOnGap).sweep, null);
});

