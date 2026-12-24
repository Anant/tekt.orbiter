import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SCAN_ORIGINS, asker as makeAsker, copilotChatUrl, copilotConversationId, isThrottled, newContext, notesOf, isIncomplete, projectSweep, scanOrigins, scannerOrigins } from '../../browser-extension/providers.js';
import { buildImportReport, formatImportReport } from '../../browser-extension/background/import-report.js';
import { signedOutFromImport } from '../../browser-extension/background/link-state.js';
import { scanner, nothing, asker, importOne, COPILOT, COPILOT_AGENTS, COPILOT_GPTS } from './_helpers.mjs';

const HISTORY = JSON.parse(readFileSync(new URL('../fixtures/providers/copilot/history.json', import.meta.url), 'utf8'));
const COPILOT_SHELL = 'https://copilot.com/resources/app-shell-action';
const M365_HISTORY = 'https://m365.cloud.microsoft/chat';
const SECRET = 'DO NOT STORE THIS';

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
  assert.equal(foreign.seen.filter(url => url.includes('/c/api/conversations')).length, 1);
  assert.equal(foreign.seen.some(url => url.includes('evil.example')), false);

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
  assert.equal(ask.seen.some(url => url.startsWith(COPILOT_GPTS)), false);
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
  assert.equal(slow.seen.some(url => url.startsWith(COPILOT_GPTS)), false);
  assert.equal(slow.seen.some(url => url.includes('m365.cloud.microsoft')), false);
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

test('scanOrigins includes m365.cloud.microsoft when Copilot is on and drops it when Copilot is off', () => {
  assert.ok(SCAN_ORIGINS.includes('https://m365.cloud.microsoft/*'));
  assert.ok(SCAN_ORIGINS.includes('https://copilot.com/*'));
  assert.ok(scanOrigins().includes('https://m365.cloud.microsoft/*'));
  assert.ok(scanOrigins().includes('https://copilot.com/*'));
  assert.equal(scanOrigins({ copilot: false }).includes('https://m365.cloud.microsoft/*'), false);
  assert.equal(scanOrigins({ copilot: false }).includes('https://copilot.com/*'), false);
});

test('a retired Copilot conversation list still indexes the history the current hosts return', async () => {
  const posted = [];
  const ask = asker({
    [COPILOT]: { status: 404 },
    [COPILOT_SHELL]: (url, headers, body) => {
      posted.push({ url, headers, body });
      return { body: HISTORY.page };
    },
    [M365_HISTORY]: { status: 404 },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, 'copilot-11111111-01111-04111-08111-0111111111111');
  assert.equal(found[0].title, 'Fixture chat 1');
  assert.equal(found[0].url, 'https://copilot.com/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.equal(found[0].provider, 'copilot');
  assert.equal(found[0].type, 'chat');
  assert.equal(JSON.stringify(found).includes(SECRET), false);
  assert.equal(JSON.stringify(found).includes('Balance'), false);
  assert.equal(isIncomplete(found), false);
  assert.equal(posted.length, 1);
  const body = JSON.parse(posted[0].body);
  assert.equal(body.action, 'GetConversationPageHistoryList');
  assert.equal(Object.hasOwn(body, 'enableLastMessage'), false);
  assert.equal(posted[0].headers['x-route-id'], 'app-shell-action');
  assert.equal(ask.seen.some(url => url.includes('direction=') || url.includes('/history')), false);
});

test('Copilot keeps a consumer chat and a Microsoft 365 chat from the same import', async () => {
  const ask = asker({
    [COPILOT]: { body: { results: [{ id: 'chat_one', title: 'Personal', updatedAt: '2026-12-01T00:00:00.000Z' }], next: null } },
    [COPILOT_SHELL]: { status: 404 },
    [M365_HISTORY]: { body: HISTORY.page },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => [item.title, item.url]), [
    ['Personal', 'https://copilot.microsoft.com/chats/chat_one'],
    ['Fixture chat 1', 'https://m365.cloud.microsoft/chat/conversation/11111111-1111-4111-8111-111111111111'],
  ]);
  assert.equal(found[1].id, 'copilot-m365-11111111-01111-04111-08111-0111111111111');
  assert.equal(JSON.stringify(found).includes(SECRET), false);
  assert.equal(isIncomplete(found), false);
});

test('consumer and Microsoft 365 Copilot chats keep distinct account keys', async () => {
  const ask = asker({
    'https://copilot.microsoft.com/c/api/user': { body: { id: 'acct-personal' } },
    'https://copilot.com/c/api/user': { body: { id: 'acct-personal' } },
    'https://m365.cloud.microsoft/c/api/user': { body: { id: 'acct-work' } },
    [COPILOT]: { body: { results: [{ id: 'chat_one', title: 'Personal', updatedAt: '2026-12-01T00:00:00.000Z' }], next: null } },
    [COPILOT_SHELL]: { status: 404 },
    [M365_HISTORY]: { body: HISTORY.page },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.find(item => item.title === 'Personal').accountId, 'acct-personal');
  assert.equal(found.find(item => item.url.includes('m365.cloud.microsoft')).accountId, 'acct-work');
});

test('a Copilot host that cannot name the account leaves those rows unstamped', async () => {
  const ask = asker({
    'https://copilot.microsoft.com/c/api/user': { body: { id: 'acct-personal' } },
    [COPILOT]: { body: { results: [{ id: 'chat_one', title: 'Personal', updatedAt: '2026-12-01T00:00:00.000Z' }], next: null } },
    [COPILOT_SHELL]: { status: 404 },
    [M365_HISTORY]: { body: HISTORY.page },
    'https://m365.cloud.microsoft/c/api/user': { status: 404 },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.find(item => item.title === 'Personal').accountId, 'acct-personal');
  assert.equal(found.find(item => item.url.includes('m365.cloud.microsoft')).accountId, undefined);
});

test('Copilot history pages grow by syncState and do not send the message back', async () => {
  const bodies = [];
  const ask = asker({
    [COPILOT]: { status: 404 },
    [M365_HISTORY]: { status: 404 },
    [COPILOT_SHELL]: (url, headers, body) => {
      bodies.push(body);
      const parsed = JSON.parse(body);
      if (parsed.syncState === 'page-2') return { body: HISTORY.grown };
      return {
        body: {
          store: {
            conversationPageHistoryList: {
              chats: HISTORY.page.store.conversationPageHistoryList.chats,
              syncState: 'page-2',
            },
          },
        },
      };
    },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(found.map(item => item.title), ['Fixture chat 1', 'Fixture chat 2']);
  assert.equal(isIncomplete(found), false);
  assert.equal(bodies.length, 2);
  assert.equal(bodies.some(body => body.includes(SECRET)), false);
  assert.equal(bodies.some(body => body.includes('enableLastMessage')), false);
  const echoed = JSON.parse(bodies[1]).state.conversationPageHistoryList.chats;
  assert.deepEqual(echoed.map(row => row.conversationId), ['11111111-1111-4111-8111-111111111111']);
  assert.equal(Object.hasOwn(echoed[0], 'messages'), false);
});

test('a repeated Copilot history cursor stops, and the cursor stays out of the report', async () => {
  const trace = [];
  const transport = async url => {
    if (url.includes('/c/api/conversations') || url.includes('m365.cloud.microsoft')) return { status: 404, data: {} };
    return {
      status: 200,
      data: {
        store: {
          conversationPageHistoryList: {
            chats: [{ conversationId: '33333333-3333-4333-8333-333333333333', chatName: 'Kept', messages: [{ text: SECRET }] }],
            syncState: 'SECRET-CURSOR',
          },
        },
      },
    };
  };
  const ask = makeAsker(transport, trace, 'Open copilot.microsoft.com, sign in, and try again.');
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.length, 1);
  assert.equal(found[0].title, 'Kept');
  assert.equal(isIncomplete(found), true);
  const copied = trace.map(row => `${row.status} ${row.url} -> ${row.held}`).join('\n');
  assert.doesNotMatch(copied, /SECRET/);
  assert.equal(copied.includes('messages'), false);
});

test('Microsoft 365 signed out is named, and the consumer chat is still kept', async () => {
  const ask = asker({
    [COPILOT]: { body: { results: [{ id: 'chat_one', title: 'Personal' }], next: null } },
    [COPILOT_SHELL]: { status: 404 },
    [M365_HISTORY]: { status: 401 },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found[0].title, 'Personal');
  assert.match(notesOf(found).join(' '), /m365\.cloud\.microsoft/);
  assert.match(notesOf(found).join(' '), /sign in/);
  assert.equal(isIncomplete(found), false);
});

test('a current Copilot page that repeats the retired list still follows its cursor', async () => {
  const id = '11111111-1111-4111-8111-111111111111';
  let posts = 0;
  const ask = asker({
    [COPILOT]: { body: { results: [{ id, title: 'Fixture chat 1', updatedAt: '2026-12-01T00:00:00.000Z' }], next: null } },
    [M365_HISTORY]: { status: 404 },
    [COPILOT_SHELL]: (url, headers, body) => {
      posts += 1;
      const sync = JSON.parse(body).syncState;
      if (sync === 'page-2') return { body: HISTORY.grown };
      return {
        body: {
          store: {
            conversationPageHistoryList: {
              chats: HISTORY.page.store.conversationPageHistoryList.chats,
              syncState: 'page-2',
            },
          },
        },
      };
    },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(posts, 2);
  assert.deepEqual(found.map(item => item.title), ['Fixture chat 1', 'Fixture chat 2']);
  assert.equal(found.filter(item => item.title === 'Fixture chat 1').length, 1);
});

test('an empty current Copilot list is the answer when the retired list is gone', async () => {
  const ask = asker({
    [COPILOT]: { status: 404 },
    [COPILOT_SHELL]: { body: { store: { conversationPageHistoryList: { chats: [], syncState: '' } } } },
    [M365_HISTORY]: { status: 404 },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.length, 0);
  assert.equal(isIncomplete(found), false);
});

test('a signed-out current host is named when the retired Copilot list is gone', async () => {
  const ask = asker({
    [COPILOT]: { status: 404 },
    [COPILOT_SHELL]: { status: 401 },
    [M365_HISTORY]: { status: 404 },
  });
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found.length, 0);
  assert.match(notesOf(found).join(' '), /copilot\.com/);
  assert.match(notesOf(found).join(' '), /sign in/);
});

test('an in-page Copilot retry reads only the host of that tab', async () => {
  const ask = asker({ [M365_HISTORY]: { body: HISTORY.page } });
  ask.host = 'm365.cloud.microsoft';
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.deepEqual(ask.seen.filter(url => !url.endsWith('/c/api/user')), [M365_HISTORY]);
  assert.equal(found[0].url, 'https://m365.cloud.microsoft/chat/conversation/11111111-1111-4111-8111-111111111111');
});

test('Copilot host notes stay on the signed-in session in the import report', () => {
  const notes = [
    'Open copilot.com, sign in, and try again. Those chats were not indexed.',
    'Open m365.cloud.microsoft, sign in, and try again. Those chats were not indexed.',
  ];
  const built = buildImportReport({
    scanners: [
      { id: 'copilot-agents', provider: 'copilot', label: 'Copilot agents' },
      { id: 'copilot-chats', provider: 'copilot', label: 'Copilot chats' },
    ],
    providers: [{ id: 'copilot', name: 'Copilot' }],
    outcomes: [
      { id: 'copilot-agents', added: 0, filed: 0, skipped: 0, failed: 0, notes: [] },
      { id: 'copilot-chats', added: 2, filed: 1, skipped: 0, failed: 0, notes },
    ],
  });
  const session = built.rows.find(row => row.provider === 'copilot' && row.account === 'signed-in session');
  assert.match(session.reason, /copilot\.com/);
  assert.match(session.reason, /m365\.cloud\.microsoft/);
  assert.equal(session.added, 2);
  assert.equal(session.filed, 1);
  assert.equal(session.retry, true);
  assert.equal(built.rows.some(row => row.account === 'copilot.com' || row.account === 'm365.cloud.microsoft'), false);
  const pages = built.rows.find(row => row.account === 'Pages and notebooks');
  assert.equal(pages.unsupported, true);
  assert.equal(pages.retry, false);
  const text = formatImportReport(built).join('\n');
  assert.match(text, /Copilot · signed-in session: added 2, filed 1, skipped 0 \(already saved\), failed 0\./);
  assert.match(text, /Pages and notebooks/);
});

test('Copilot chat import runs when any of its hosts is granted, and each host has its own tab', () => {
  const chats = scanner('copilot-chats');
  assert.deepEqual(scannerOrigins(chats), [
    'https://copilot.com/*',
    'https://m365.cloud.microsoft/*',
    'https://copilot.microsoft.com/*',
  ]);
  assert.deepEqual(chats.places.map(place => [place.host, place.origin, place.home]), [
    ['copilot.com', 'https://copilot.com/*', 'https://copilot.com/'],
    ['m365.cloud.microsoft', 'https://m365.cloud.microsoft/*', 'https://m365.cloud.microsoft/chat/'],
    // It redirects to copilot.com, so a tab is never opened there.
    ['copilot.microsoft.com', 'https://copilot.microsoft.com/*', undefined],
  ]);
  assert.deepEqual(scanner('copilot-agents').places, chats.places);
  assert.deepEqual(scannerOrigins(scanner('claude-chats')), ['https://claude.ai/*']);
  assert.equal(scanner('claude-chats').places, undefined);
});

test('a Copilot shell tab is one conversation, and the retired tab URL stays put', () => {
  assert.equal(copilotChatUrl('/chat/conversation/11111111-1111-4111-8111-111111111111', 'copilot.com'), 'https://copilot.com/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.equal(copilotChatUrl('/chat/conversation/11111111-1111-4111-8111-111111111111/', 'm365.cloud.microsoft'), 'https://m365.cloud.microsoft/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.equal(copilotChatUrl('/chat/conversation/11111111-1111-4111-8111-111111111111'), 'https://copilot.microsoft.com/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.equal(copilotChatUrl('/chats/chat_one', 'copilot.com'), '');
  assert.equal(copilotChatUrl('/'), '');
});

const page = (chats, syncState = '') => ({ store: { conversationPageHistoryList: { chats, syncState } } });
const SIGN_IN = 'Open copilot.com, sign in, and try again.';

test('an in-page Copilot retry on copilot.com reads the copilot.com history', async () => {
  const ask = asker({ [COPILOT_SHELL]: { body: HISTORY.page } });
  ask.host = 'copilot.com';
  const found = await scanner('copilot-chats').scan(ask, nothing);
  assert.equal(found[0].url, 'https://copilot.com/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.ok(ask.seen.every(url => url.startsWith('https://copilot.com/')), ask.seen.join(' '));
});

test('a 411 or a redirect to a sign-in page is signed out, on either Copilot site', async () => {
  const shapes = {
    'a 411': () => ({ status: 411, text: '<h2>Length Required</h2>' }),
    'a /login page': url => ({ status: 200, url: `${new URL(url).origin}/login?ru=%2F`, text: '<html></html>' }),
    'a Microsoft login': () => ({ status: 200, url: 'https://login.microsoftonline.com/common/oauth2/authorize', text: '<html></html>' }),
  };
  for (const [name, answer] of Object.entries(shapes)) {
    const trace = [];
    const ask = makeAsker(async url => answer(url), trace, SIGN_IN);
    await assert.rejects(() => ask(M365_HISTORY, {}, '{}'), error => error.signedOut === true && error.message === SIGN_IN, name);
    const found = await scanner('copilot-chats').scan(ask, nothing);
    const notes = notesOf(found).join(' ');
    assert.equal(found.length, 0);
    assert.match(notes, /Open copilot\.com, sign in/, name);
    assert.match(notes, /Open m365\.cloud\.microsoft, sign in/, name);
    assert.doesNotMatch(notes, /411/, name);
    assert.equal(signedOutFromImport({ problems: notesOf(found) })?.host, 'copilot.com');
    await assert.rejects(() => scanner('copilot-agents').scan(ask, nothing), /^Error: Open copilot\.com, sign in/, name);
  }
});

test('a 411 from a site that is not Copilot, and a throttled sign-in page, keep their own meaning', async () => {
  const plain = makeAsker(async () => ({ status: 411, data: {} }), [], 'sign in');
  await assert.rejects(() => plain('https://claude.ai/api/organizations'), /came back as 411/);
  const slow = makeAsker(async () => ({ status: 429, url: 'https://copilot.com/login', text: '' }), [], 'sign in');
  await assert.rejects(() => slow(COPILOT_SHELL, {}, '{}'), /slow down/);
});

test('Copilot agents are read from copilot.com and Microsoft 365, and stay separate', async () => {
  const same = { id: 'researcher', name: 'Researcher' };
  const ask = asker({
    'https://copilot.com/c/api/agents': { body: { agents: [same] } },
    'https://m365.cloud.microsoft/c/api/agents': { body: { agents: [same, { id: 'work-only', name: 'Work' }] } },
    [COPILOT_SHELL]: { body: page([{ conversationId: 'c1', chatName: 'Home', agentId: 'researcher' }]) },
    [M365_HISTORY]: { body: page([
      { conversationId: 'w1', chatName: 'Office', agentId: 'researcher' },
    ]) },
  });
  const context = newContext();
  const agents = await scanner('copilot-agents').scan(ask, nothing, context);
  assert.deepEqual(agents.map(item => [item.id, item.url]), [
    ['copilot-bot-researcher', 'https://copilot.com/agents/researcher'],
    ['copilot-m365-bot-researcher', 'https://m365.cloud.microsoft/agents/researcher'],
    ['copilot-m365-bot-work-0only', 'https://m365.cloud.microsoft/agents/work-only'],
  ]);
  assert.equal(isIncomplete(agents), false);
  assert.equal(ask.seen.some(url => url.startsWith(COPILOT_AGENTS)), false, 'the retired host is only a fallback');
  const chats = await scanner('copilot-chats').scan(ask, nothing, context);
  assert.equal(chats.find(item => item.title === 'Home').projectId, 'copilot-bot-researcher');
  assert.equal(chats.find(item => item.title === 'Office').projectId, 'copilot-m365-bot-researcher');

  const work = asker({ 'https://m365.cloud.microsoft/c/api/agents': { body: { agents: [same] } } });
  work.host = 'm365.cloud.microsoft';
  assert.equal((await scanner('copilot-agents').scan(work, nothing)).length, 1);
  assert.ok(work.seen.every(url => url.startsWith('https://m365.cloud.microsoft/')));
});

test('a Copilot site with no agent list is not called signed out', async () => {
  // copilot.com can answer a path it does not know with its own page.
  const ask = makeAsker(async () => ({ status: 200, text: '<html></html>' }), [], SIGN_IN);
  await assert.rejects(() => scanner('copilot-agents').scan(ask, nothing), error =>
    /no Copilot site answered with an agent list/.test(error.message) && !/sign in/i.test(error.message));
});

test('an agent cursor is redacted on every Copilot host', async () => {
  for (const host of ['copilot.com', 'm365.cloud.microsoft', 'copilot.microsoft.com']) {
    const trace = [];
    const ask = makeAsker(async () => ({ status: 200, data: {} }), trace, SIGN_IN);
    await ask(`https://${host}/c/api/agents?api-version=2&cursor=SECRET`);
    assert.equal(trace[0].url, '/c/api/agents?api-version=2&cursor=redacted', host);
  }
});

const importCopilot = options => importOne('copilot', options);

test('the import reads copilot.com in a tab when the worker is signed out, and drops the stale sign-in note', async () => {
  const run = await importCopilot({
    worker: () => ({ status: 411 }),
    inTab: href => (href === COPILOT_SHELL ? { body: HISTORY.page }
      : href === 'https://copilot.com/c/api/user' ? { body: { id: 'acct-personal' } }
      : { status: href.includes('m365') ? 411 : 404 }),
  });
  const chats = run.state.counts.find(row => row.label === 'Copilot chats');
  assert.equal(chats.found, 1);
  const [chat] = run.saved;
  assert.equal(chat.url, 'https://copilot.com/chat/conversation/11111111-1111-4111-8111-111111111111');
  assert.equal(chat.accountId, 'acct-personal', 'the miss the worker cached does not outlive the tab');
  const problems = run.state.problems.filter(line => line.startsWith('Copilot chats')).join(' ');
  assert.doesNotMatch(problems, /Open copilot\.com/);
  assert.match(problems, /Open m365\.cloud\.microsoft, sign in/);
  assert.equal(run.opened.some(url => url.includes('copilot.microsoft.com')), false);
  assert.equal(run.removed.length, run.opened.length);
});

test('a Copilot tab is read as the site it landed on, once', async () => {
  const run = await importCopilot({
    worker: () => ({ status: 411 }),
    inTab: href => (href === COPILOT_SHELL ? { body: HISTORY.page } : { status: 404 }),
    landing: { 'https://m365.cloud.microsoft/chat/': 'https://copilot.com/home' },
    granted: origin => origin !== 'https://copilot.microsoft.com/*',
  });
  assert.equal(run.state.counts.find(row => row.label === 'Copilot chats').found, 1);
  const requests = run.state.trace.find(entry => entry.scanner === 'copilot-chats').requests.map(row => row.held);
  assert.ok(requests.includes('skipped: m365.cloud.microsoft opens copilot.com, which was already tried'));
  assert.ok(requests.includes('skipped: no permission for copilot.microsoft.com'));
  assert.equal(run.removed.length, run.opened.length);
});

test('a Copilot tab sent to the Microsoft login asks the person to sign in', async () => {
  const run = await importCopilot({
    worker: () => ({ status: 500 }),
    inTab: () => ({ status: 404 }),
    landing: {
      'https://copilot.com/': 'https://login.microsoftonline.com/common/oauth2/authorize',
      'https://m365.cloud.microsoft/chat/': 'https://login.microsoftonline.com/common/oauth2/authorize',
    },
  });
  const problems = run.state.problems.join(' ');
  assert.match(problems, /Copilot chats: Open copilot\.com, sign in/);
  assert.match(problems, /Copilot agents: Open copilot\.com, sign in/);
  assert.equal(signedOutFromImport(run.state)?.host, 'copilot.com');
});

const WORK_AGENTS = 'https://m365.cloud.microsoft/c/api/agents';
const HOME_AGENTS = 'https://copilot.com/c/api/agents';
const homeRoster = { body: { agents: [{ id: 'home', name: 'Home agent' }] } };
const workRoster = { body: { agents: [{ id: 'office', name: 'Office agent' }] } };
const agentRequests = run => run.state.trace.find(entry => entry.scanner === 'copilot-agents').requests;
const problemsOf = (run, label) => run.state.problems.filter(line => line.startsWith(label)).join(' ');

test('a Copilot sign-in the worker could not read is retried alone in a tab, and its chats are filed', async () => {
  for (const [name, answered, missed] of [
    ['work', HOME_AGENTS, WORK_AGENTS],
    ['personal', WORK_AGENTS, HOME_AGENTS],
  ]) {
    const roster = { [HOME_AGENTS]: homeRoster, [WORK_AGENTS]: workRoster };
    const run = await importCopilot({
      worker: href => {
        if (href.startsWith(answered)) return roster[answered];
        if (href === COPILOT_SHELL) return { body: page([{ conversationId: 'c1', chatName: 'Home chat', agentId: 'home' }]) };
        if (href === M365_HISTORY) return { body: page([{ conversationId: 'w1', chatName: 'Office chat', agentId: 'office' }]) };
        return { status: href.startsWith(new URL(missed).origin) ? 403 : 404 };
      },
      inTab: href => (href.startsWith(missed) ? roster[missed] : { status: 404 }),
    });
    const byTitle = Object.fromEntries(run.saved.map(item => [item.title, item]));
    assert.ok(byTitle['Home agent'] && byTitle['Office agent'], name);
    assert.equal(byTitle['Home chat'].projectId, 'copilot-bot-home', name);
    assert.equal(byTitle['Office chat'].projectId, 'copilot-m365-bot-office', name);
    assert.deepEqual(run.opened.map(url => new URL(url).origin), [new URL(missed).origin], `${name}: only the missed site gets a tab`);
    assert.equal(run.removed.length, 1);
    assert.equal(problemsOf(run, 'Copilot'), '', name);
  }
});

test('a Copilot sign-in no tab could read is still named, and the agents already read are kept', async () => {
  const worker = href => (href.startsWith(HOME_AGENTS) ? homeRoster : { status: href.includes('m365') ? 403 : 404 });
  const refused = await importCopilot({ worker, inTab: () => ({ status: 403 }) });
  assert.deepEqual(refused.saved.map(item => item.title), ['Home agent']);
  assert.match(problemsOf(refused, 'Copilot agents'), /Open m365\.cloud\.microsoft, sign in/);

  // The tab is signed in, so what went wrong there is the news.
  const broken = await importCopilot({ worker, inTab: () => ({ status: 500 }) });
  assert.match(problemsOf(broken, 'Copilot agents'), /could not read every Copilot agent list .*500/);
  assert.doesNotMatch(problemsOf(broken, 'Copilot agents'), /sign in/);
  assert.match(problemsOf(broken, 'Copilot chats'), /agent list was incomplete|sign in/);

  // A work tab that lands on the site the worker already read is not a second read of it.
  const landed = await importCopilot({
    worker, inTab: () => ({ status: 500 }), landing: { 'https://m365.cloud.microsoft/chat/': 'https://copilot.com/home' },
  });
  assert.ok(agentRequests(landed).some(row => /already tried/.test(row.held)));
  assert.match(problemsOf(landed, 'Copilot agents'), /Open m365\.cloud\.microsoft, sign in/);
});

test('a tab that reads one Copilot sign-in does not hide the one it could not', async () => {
  const run = await importCopilot({
    worker: () => ({ status: 403 }),
    inTab: href => (href.startsWith(HOME_AGENTS) ? homeRoster : { status: 403 }),
  });
  assert.ok(run.saved.some(item => item.title === 'Home agent'));
  const problems = problemsOf(run, 'Copilot agents');
  assert.match(problems, /Open m365\.cloud\.microsoft, sign in/);
  assert.doesNotMatch(problems, /Open copilot\.com/);
});

test('a throttled Copilot agent read opens no tab, and one throttled in a tab stops the provider', async () => {
  const worker = await importCopilot({
    worker: href => (href.startsWith(HOME_AGENTS) ? homeRoster : { status: href.includes('m365') ? 429 : 404 }),
    inTab: () => workRoster,
  });
  assert.deepEqual(worker.saved.map(item => item.title), ['Home agent']);
  assert.deepEqual(worker.opened, []);
  assert.match(problemsOf(worker, 'Copilot agents'), /asked to slow down/);

  const tab = await importCopilot({
    worker: href => (href.startsWith(HOME_AGENTS) ? homeRoster : { status: 403 }),
    inTab: () => ({ status: 429 }),
  });
  assert.deepEqual(tab.saved.map(item => item.title), ['Home agent']);
  assert.match(problemsOf(tab, 'Copilot agents'), /slow down/);
  const chats = tab.state.trace.find(entry => entry.scanner === 'copilot-chats').requests;
  assert.match(chats[0].held, /asked to slow down/, 'the chat list is not read after a throttle');
});

test('a refused Copilot agent path still tries the next path and the next host', async () => {
  const custom = { body: { gpts: [{ id: 'gpt-one', name: 'Custom GPT' }] } };
  for (const status of [401, 403]) {
    const nextPath = asker({ [HOME_AGENTS]: { status }, 'https://copilot.com/c/api/customgpts': custom });
    assert.deepEqual((await scanner('copilot-agents').scan(nextPath, nothing)).map(item => item.url), ['https://copilot.com/agents/gpt-one']);

    const nextHost = asker({ 'https://copilot.com/c/api/': { status }, [COPILOT_GPTS]: custom });
    assert.deepEqual((await scanner('copilot-agents').scan(nextHost, nothing)).map(item => item.url), ['https://copilot.microsoft.com/agents/gpt-one']);

    // Nothing answered: the refusal is what gets reported, not the 404 or 500 that came after it.
    const none = asker({ [HOME_AGENTS]: { status }, [COPILOT_AGENTS]: { status: 500 } });
    await assert.rejects(() => scanner('copilot-agents').scan(none, nothing), error =>
      error.signedOut === true && error.message === SIGN_IN);
    assert.equal(none.seen.filter(url => /agents|customgpts/.test(url)).length, 6);
  }

  const slow = asker({
    [HOME_AGENTS]: { status: 403 },
    'https://copilot.com/c/api/customgpts': () => { throw Error('that service asked us to slow down. Try again in a minute.'); },
  });
  await assert.rejects(() => scanner('copilot-agents').scan(slow, nothing), /slow down/);
  assert.equal(slow.seen.length, 2);
});
