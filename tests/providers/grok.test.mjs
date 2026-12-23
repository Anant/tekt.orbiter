import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GROK_BOT_URL, GROK_ROSTER_HELLO, agreedChatSweep, asker as makeAsker, errorDetail, grokBotSocketUrl, grokRosterStep, isThrottled, newContext, notesOf, isIncomplete, projectSweep, restoreContext, retryWithBackoff, snapshotContext } from '../../browser-extension/providers.js';
import { scanner, nothing, asker, grokSession, FIELD, SAME_SHAPE, BOT, UNLISTED_BOT, LOOSE, GROK_USER, GROK_UID } from './_helpers.mjs';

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
  assert.equal(ask.seen.filter(url => url.includes('/rest/app-chat/conversations')).length, 2);
  assert.match(ask.seen.find(url => url.includes('/rest/app-chat/conversations')), /pageSize=60/);
  assert.ok(ask.seen.some(url => url.includes('pageToken=page-2')));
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
  assert.equal(looping.seen.filter(url => url.includes('/rest/app-chat/conversations')).length, 2);
  assert.equal(isIncomplete(found), true);

  const messages = asker({
    'https://grok.com/rest/app-chat/conversations': {
      body: { responses: [{ message: 'hello' }] },
    },
  });
  await assert.rejects(() => scanner('grok-chats').scan(messages, nothing), /could not find a list/);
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
  const lists = ask.seen.filter(url => url.includes('/rest/workspaces'));
  assert.equal(lists.length, 2);
  assert.match(lists[0], /pageSize=50/);
  assert.match(lists[0], /orderBy=ORDER_BY_LAST_USE_TIME/);
  assert.match(lists[0], /kind=WORKSPACE_KIND_ALL/);
  assert.match(lists[1], /\/rest\/workspaces\/shared\?/);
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
  assert.equal(ask.seen.filter(url => url.includes('/rest/workspaces') && !url.includes('/shared')).length, 2);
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
  assert.equal(seen.filter(row => row.url.includes('/rest/workspaces')).length, 3);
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
  assert.equal(ask.seen.filter(url => url.includes('/rest/app-chat/conversations')).length, 3);
  assert.equal(ask.seen.some(url => url.includes('CONVERSATION_KIND_BOT')), false);
});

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
  const savedPath = new URL('../fixtures/grok.scanned.json', import.meta.url);
  const saved = JSON.parse(readFileSync(savedPath, 'utf8'));
  assert.deepEqual(round, saved);
});

test('the bot socket carries the session user id, and that id is stored on the row but not copied into the report', async () => {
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
  assert.equal(found[0].accountId, GROK_UID);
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
