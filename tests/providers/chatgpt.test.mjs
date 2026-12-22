import test from 'node:test';
import assert from 'node:assert/strict';
import { agreedChatSweep, asker as makeAsker, isThrottled, newContext, notesOf, isIncomplete, projectSweep } from '../../browser-extension/providers.js';
import { scanner, nothing, asker } from './_helpers.mjs';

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
    'https://chatgpt.com/api/auth/session': { body: { accessToken: 'tok', account: { id: 'acct-chatgpt-a' }, user: { id: 'user-abc', email: 'owner@example.com' } } },
    'https://chatgpt.com/backend-api/conversations': (_url, headers) => {
      seenHeaders.push(headers);
      return { body: { items: [{ id: 'c1', title: 'Cover', update_time: 1760000000 }], total: 1 } };
    },
  });
  const found = await scanner('chatgpt-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.url), ['https://chatgpt.com/c/c1']);
  assert.equal(found[0].id, 'chatgpt-c1');
  assert.equal(found[0].accountId, 'acct-chatgpt-a');
  assert.equal(JSON.stringify(found).includes('owner@example.com'), false);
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
