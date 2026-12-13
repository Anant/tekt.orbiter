import test from 'node:test';
import assert from 'node:assert/strict';
import { SCAN_ORIGINS, asker as makeAsker, copilotChatUrl, copilotConversationId, isThrottled, newContext, notesOf, isIncomplete, projectSweep, scanOrigins } from '../../browser-extension/providers.js';
import { scanner, nothing, asker, COPILOT, COPILOT_AGENTS, COPILOT_GPTS } from './_helpers.mjs';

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

test('scanOrigins includes m365.cloud.microsoft when Copilot is on and drops it when Copilot is off', () => {
  assert.ok(SCAN_ORIGINS.includes('https://m365.cloud.microsoft/*'));
  assert.ok(scanOrigins().includes('https://m365.cloud.microsoft/*'));
  assert.equal(scanOrigins({ copilot: false }).includes('https://m365.cloud.microsoft/*'), false);
});
