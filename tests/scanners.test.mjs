// Offline parity fixtures. Each scanner is run against a synthetic list whose field names
// match the provider, and a renamed field fails a test that names the provider and dimension.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { readSource } from './_source.mjs';
import { GROK_BOT_URL, SCANNERS, isIncomplete, newContext } from '../browser-extension/providers.js';
import { scanner, nothing, asker, geminiBody } from './providers/_helpers.mjs';

const ROOT = new URL('./fixtures/providers/', import.meta.url);
const load = path => JSON.parse(readSource(new URL(path, ROOT)));

const OFFICIAL_HOSTS = [
  'claude.ai',
  'chatgpt.com',
  'grok.com',
  'gemini.google.com',
  'copilot.microsoft.com',
  'copilot.com',
  'm365.cloud.microsoft',
];

const CLAUDE_ORG = '11111111-1111-4111-8111-111111111111';
const CLAUDE_API = '22222222-2222-4222-8222-222222222222';
const GROK_PROJECT = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
const GROK_BOT = 'b0b0b0b0-b0b0-4b0b-8b0b-b0b0b0b0b0b0';
const COPILOT = 'https://copilot.microsoft.com/c/api/conversations';
const COPILOT_SHELL = 'https://copilot.com/resources/app-shell-action';
const M365_HISTORY = 'https://m365.cloud.microsoft/chat';

const fixtures = {
  claude: {
    organizations: load('claude/organizations.json'),
    projects: load('claude/projects.json'),
    coordinators: load('claude/coordinators.json'),
    chats: load('claude/chats.json'),
  },
  chatgpt: {
    session: load('chatgpt/session.json'),
    projects: load('chatgpt/projects.json'),
    bots: load('chatgpt/bots.json'),
    chats: load('chatgpt/chats.json'),
    projectChats: load('chatgpt/project-chats.json'),
  },
  grok: {
    user: load('grok/user.json'),
    workspaces: load('grok/workspaces.json'),
    shared: load('grok/shared.json'),
    bots: load('grok/bots.json'),
    chats: load('grok/chats.json'),
    projectChats: load('grok/project-chats.json'),
    botChats: load('grok/bot-chats.json'),
  },
  gemini: {
    session: load('gemini/session.json'),
    gems: load('gemini/gems.json'),
    chats: load('gemini/chats.json'),
    pinned: load('gemini/pinned.json'),
  },
  copilot: {
    user: load('copilot/user.json'),
    agents: load('copilot/agents.json'),
    legacy: load('copilot/legacy-chats.json'),
    history: load('copilot/history.json'),
    m365: load('copilot/m365-history.json'),
  },
};

const clone = value => structuredClone(value);

function renameKeys(value, from, to) {
  if (Array.isArray(value)) return value.map(item => renameKeys(item, from, to));
  if (!value || typeof value !== 'object') return value;
  const next = {};
  for (const [key, child] of Object.entries(value)) {
    next[key === from ? to : key] = renameKeys(child, from, to);
  }
  return next;
}

function moveGeminiId(rows) {
  const next = clone(rows);
  const list = Array.isArray(next?.[2]) ? next[2] : next;
  for (const row of list) {
    if (Array.isArray(row) && typeof row[0] === 'string') {
      row[9] = row[0];
      row[0] = null;
    }
  }
  return next;
}

function official(url) {
  const parsed = new URL(url);
  return parsed.protocol === 'https:' && !parsed.username && !parsed.password && !parsed.port
    && OFFICIAL_HOSTS.includes(parsed.hostname);
}

function storedId(id) {
  return typeof id === 'string' && id.length >= 1 && id.length <= 64 && /^[A-Za-z0-9-]+$/.test(id);
}

function secretsOf(found) {
  const text = JSON.stringify(found);
  return ['DO NOT STORE', 'fixture@example.invalid', 'fixture-chatgpt-session', 'fixture-gemini-session']
    .filter(secret => text.includes(secret));
}

function routesFor(data) {
  return {
    'https://claude.ai/api/organizations': { body: data.claude.organizations },
    [`https://claude.ai/api/organizations/${CLAUDE_API}/projects`]: { status: 403 },
    [`https://claude.ai/api/organizations/${CLAUDE_API}/chat_conversations`]: { status: 403 },
    [`https://claude.ai/api/organizations/${CLAUDE_ORG}/projects`]: { body: data.claude.projects },
    [`https://claude.ai/api/organizations/${CLAUDE_ORG}/chat_conversations`]: { body: data.claude.chats },
    'https://claude.ai/v1/code/channels': { body: data.claude.coordinators },
    'https://chatgpt.com/api/auth/session': { body: data.chatgpt.session },
    'https://chatgpt.com/backend-api/gizmos/snorlax/sidebar': { body: data.chatgpt.projects },
    'https://chatgpt.com/backend-api/gizmos/discovery/mine': { body: data.chatgpt.bots },
    'https://chatgpt.com/backend-api/gizmos/g-p-fixtureproj1/conversations': { body: data.chatgpt.projectChats },
    'https://chatgpt.com/backend-api/conversations': { body: data.chatgpt.chats },
    'https://grok.com/rest/auth/get-user': { body: data.grok.user },
    'https://grok.com/rest/workspaces/shared': { body: data.grok.shared },
    'https://grok.com/rest/workspaces': { body: data.grok.workspaces },
    [GROK_BOT_URL]: { body: data.grok.bots },
    'https://grok.com/rest/app-chat/conversations': url => {
      const parsed = new URL(url);
      if (parsed.searchParams.get('botAgentId') === GROK_BOT) return { body: data.grok.botChats };
      if (parsed.searchParams.get('botAgentId')) return { body: { conversations: [] } };
      if (parsed.searchParams.get('workspaceId') === GROK_PROJECT) return { body: data.grok.projectChats };
      if (parsed.searchParams.get('workspaceId')) return { body: { conversations: [] } };
      return { body: data.grok.chats };
    },
    'https://gemini.google.com/app': { body: data.gemini.session },
    'https://gemini.google.com/_/BardChatUi/data/batchexecute': (url, _headers, posted) => {
      const { rpc, payload } = geminiBody(posted);
      if (rpc === 'CNgdBe') return { body: payload[0] === 2 ? data.gemini.gems : [null, '', []] };
      if (rpc === 'MaZiqc') {
        const pinned = Array.isArray(payload?.[2]) && payload[2][0] === 1;
        return { body: pinned ? data.gemini.pinned : data.gemini.chats };
      }
      return { status: 404 };
    },
    'https://copilot.com/c/api/user': { body: data.copilot.user },
    'https://copilot.microsoft.com/c/api/user': { body: data.copilot.user },
    'https://m365.cloud.microsoft/c/api/user': { body: data.copilot.user },
    'https://copilot.com/c/api/agents': { body: data.copilot.agents },
    'https://m365.cloud.microsoft/c/api/agents': { body: { agents: [] } },
    [COPILOT]: { body: data.copilot.legacy },
    [COPILOT_SHELL]: { status: 404 },
    [M365_HISTORY]: { body: data.copilot.m365 },
  };
}

async function scanAll(data = fixtures) {
  const ask = asker(routesFor(data));
  const context = newContext();
  const found = {};
  const failed = {};
  for (const entry of SCANNERS) {
    try {
      found[entry.id] = await scanner(entry.id).scan(ask, nothing, context);
    } catch (failure) {
      failed[entry.id] = failure;
      found[entry.id] = [];
    }
  }
  return { found, failed, context, ask };
}

function assertRows(provider, dimension, rows, expect) {
  assert.equal(rows.length, expect.length, `${provider} ${dimension} count`);
  for (const want of expect) {
    const item = rows.find(row => row.title === want.title);
    assert.ok(item, `${provider} ${dimension} missing ${want.title}`);
    assert.equal(storedId(item.id), true, `${provider} ${dimension} id ${item.id}`);
    assert.equal(official(item.url), true, `${provider} ${dimension} link ${item.url}`);
    assert.equal(item.provider, provider === 'grok-bot' ? 'grok' : provider, `${provider} ${dimension} provider`);
    assert.equal(item.type, want.type, `${provider} ${dimension} type`);
    if (want.url) assert.equal(item.url, want.url, `${provider} ${dimension} url`);
    if (want.projectId !== undefined) assert.equal(item.projectId ?? '', want.projectId, `${provider} ${dimension} filing`);
    if (want.bot) assert.deepEqual(item.tags, ['bot'], `${provider} ${dimension} bot tag`);
    else assert.equal(item.tags?.includes('bot') ?? false, false, `${provider} ${dimension} not a bot`);
  }
  assert.deepEqual(secretsOf(rows), [], `${provider} ${dimension} stored a decoy`);
}

const CASES = [
  {
    provider: 'claude',
    dimension: 'projects',
    scanner: 'claude-projects',
    expect: [
      { title: 'Fixture project 1', type: 'project', url: 'https://claude.ai/project/aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' },
      { title: 'Fixture coordinator project', type: 'project', url: 'https://claude.ai/project/cccccccc-cccc-4ccc-8ccc-cccccccccccc', bot: true },
      { title: 'Fixture coordinator 1', type: 'project', url: 'https://claude.ai/code/project/chan_fixturecoord0001', bot: true },
    ],
    moved: data => { data.claude.projects = renameKeys(data.claude.projects, 'uuid', 'uuid_moved'); },
    gone: 'Fixture project 1',
  },
  {
    provider: 'claude',
    dimension: 'bots',
    scanner: 'claude-projects',
    expect: [
      { title: 'Fixture coordinator 1', type: 'project', url: 'https://claude.ai/code/project/chan_fixturecoord0001', bot: true },
    ],
    moved: data => { data.claude.coordinators = renameKeys(data.claude.coordinators, 'id', 'id_moved'); },
    gone: 'Fixture coordinator 1',
  },
  {
    provider: 'claude',
    dimension: 'threads',
    scanner: 'claude-chats',
    expect: [
      { title: 'Fixture chat 1', type: 'chat', url: 'https://claude.ai/chat/dddddddd-dddd-4ddd-8ddd-dddddddddddd', projectId: 'claude-project-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' },
      { title: 'Fixture chat 2', type: 'chat', url: 'https://claude.ai/chat/eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee', projectId: 'claude-project-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa' },
      { title: 'Fixture coordinator chat', type: 'chat', url: 'https://claude.ai/chat/ffffffff-ffff-4fff-8fff-ffffffffffff', projectId: 'claude-bot-chan-fixturecoord0001' },
      { title: 'Fixture loose chat', type: 'chat', url: 'https://claude.ai/chat/99999999-9999-4999-8999-999999999999', projectId: '' },
    ],
    moved: data => { data.claude.chats = renameKeys(data.claude.chats, 'uuid', 'uuid_moved'); },
    gone: 'Fixture chat 1',
  },
  {
    provider: 'chatgpt',
    dimension: 'projects',
    scanner: 'chatgpt-projects',
    expect: [
      { title: 'Fixture project 1', type: 'project', url: 'https://chatgpt.com/g/g-p-fixtureproj1/project' },
    ],
    moved: data => {
      data.chatgpt.projects = renameKeys(data.chatgpt.projects, 'id', 'id_moved');
    },
    gone: 'Fixture project 1',
  },
  {
    provider: 'chatgpt',
    dimension: 'bots',
    scanner: 'chatgpt-projects',
    expect: [
      { title: 'Fixture bot 1', type: 'project', url: 'https://chatgpt.com/g/g-fixturebot1', bot: true },
      { title: 'Fixture bot 2', type: 'project', url: 'https://chatgpt.com/g/g-fixturebot2', bot: true },
    ],
    moved: data => { data.chatgpt.bots = renameKeys(data.chatgpt.bots, 'id', 'id_moved'); },
    gone: 'Fixture bot 2',
  },
  {
    provider: 'chatgpt',
    dimension: 'threads',
    scanner: 'chatgpt-chats',
    expect: [
      { title: 'Fixture chat 1', type: 'chat', url: 'https://chatgpt.com/c/fixture-chat-1', projectId: 'chatgpt-g-p-fixtureproj1' },
      { title: 'Fixture chat 2', type: 'chat', url: 'https://chatgpt.com/c/fixture-chat-2', projectId: 'chatgpt-g-fixturebot1' },
      { title: 'Fixture chat 3', type: 'chat', url: 'https://chatgpt.com/c/fixture-chat-3', projectId: 'chatgpt-g-fixturebot2' },
      { title: 'Fixture loose chat', type: 'chat', url: 'https://chatgpt.com/c/fixture-chat-4', projectId: '' },
      { title: 'Fixture project-only chat', type: 'chat', url: 'https://chatgpt.com/c/fixture-chat-5', projectId: 'chatgpt-g-p-fixtureproj1' },
    ],
    moved: data => {
      data.chatgpt.chats = renameKeys(data.chatgpt.chats, 'id', 'id_moved');
      data.chatgpt.projectChats = renameKeys(data.chatgpt.projectChats, 'id', 'id_moved');
    },
    gone: 'Fixture chat 1',
  },
  {
    provider: 'grok',
    dimension: 'projects',
    scanner: 'grok-projects',
    expect: [
      { title: 'Fixture project 1', type: 'project', url: `https://grok.com/project/${GROK_PROJECT}` },
    ],
    moved: data => { data.grok.workspaces = renameKeys(data.grok.workspaces, 'workspaceId', 'workspace_moved'); },
    gone: 'Fixture project 1',
  },
  {
    provider: 'grok',
    dimension: 'bots',
    scanner: 'grok-bots',
    expect: [
      { title: 'Fixture bot 1', type: 'project', url: `https://grok.com/bot/${GROK_BOT}`, bot: true },
    ],
    moved: data => { data.grok.bots = renameKeys(data.grok.bots, 'agentId', 'agent_moved'); },
    gone: 'Fixture bot 1',
  },
  {
    provider: 'grok',
    dimension: 'threads',
    scanner: 'grok-chats',
    expect: [
      { title: 'Fixture loose chat', type: 'chat', url: 'https://grok.com/c/11111111-1111-4111-8111-111111111111', projectId: '' },
      { title: 'Fixture project chat', type: 'chat', url: 'https://grok.com/c/22222222-2222-4222-8222-222222222222', projectId: `grok-project-${GROK_PROJECT}` },
      { title: 'Fixture bot chat', type: 'chat', url: 'https://grok.com/c/33333333-3333-4333-8333-333333333333', projectId: `grok-bot-${GROK_BOT}` },
      { title: 'Fixture project-only chat', type: 'chat', url: 'https://grok.com/c/44444444-4444-4444-8444-444444444444', projectId: `grok-project-${GROK_PROJECT}` },
      { title: 'Fixture bot-only chat', type: 'chat', url: 'https://grok.com/c/55555555-5555-4555-8555-555555555555', projectId: `grok-bot-${GROK_BOT}` },
    ],
    moved: data => {
      data.grok.chats = renameKeys(data.grok.chats, 'conversationId', 'conversation_moved');
      data.grok.projectChats = renameKeys(data.grok.projectChats, 'conversationId', 'conversation_moved');
      data.grok.botChats = renameKeys(data.grok.botChats, 'conversationId', 'conversation_moved');
    },
    gone: 'Fixture loose chat',
  },
  {
    provider: 'gemini',
    dimension: 'bots',
    scanner: 'gemini-gems',
    expect: [
      { title: 'Fixture gem 1', type: 'project', url: 'https://gemini.google.com/gem/gemfixture01', bot: true },
      { title: 'Fixture gem 2', type: 'project', url: 'https://gemini.google.com/gem/gemfixture02', bot: true },
    ],
    moved: data => { data.gemini.gems = moveGeminiId(data.gemini.gems); },
    gone: 'Fixture gem 1',
  },
  {
    provider: 'gemini',
    dimension: 'threads',
    scanner: 'gemini-chats',
    expect: [
      { title: 'Fixture chat 1', type: 'chat', url: 'https://gemini.google.com/app/aaaafixture0001', projectId: 'gemini-gem-gemfixture01' },
      { title: 'Fixture loose chat', type: 'chat', url: 'https://gemini.google.com/app/aaaafixture0002', projectId: '' },
    ],
    moved: data => { data.gemini.chats = moveGeminiId(data.gemini.chats); },
    gone: 'Fixture chat 1',
  },
  {
    provider: 'copilot',
    dimension: 'bots',
    scanner: 'copilot-agents',
    expect: [
      { title: 'Fixture agent 1', type: 'project', url: 'https://copilot.com/agents/agent-fixture-1', bot: true },
    ],
    moved: data => { data.copilot.agents = renameKeys(data.copilot.agents, 'id', 'id_moved'); },
    gone: 'Fixture agent 1',
  },
  {
    provider: 'copilot',
    dimension: 'threads',
    scanner: 'copilot-chats',
    expect: [
      { title: 'Fixture chat 1', type: 'chat', url: 'https://copilot.microsoft.com/chats/chat_fixture_1', projectId: 'copilot-bot-agent-0fixture-01' },
      { title: 'Fixture loose chat', type: 'chat', url: 'https://copilot.microsoft.com/chats/chat-fixture-2', projectId: '' },
      { title: 'Fixture work chat', type: 'chat', url: 'https://m365.cloud.microsoft/chat/conversation/66666666-6666-4666-8666-666666666666', projectId: '' },
    ],
    moved: data => {
      data.copilot.legacy = renameKeys(data.copilot.legacy, 'id', 'id_moved');
      data.copilot.m365 = renameKeys(data.copilot.m365, 'conversationId', 'conversation_moved');
    },
    gone: 'Fixture chat 1',
  },
];

test('every scanner has a fixture case', () => {
  const covered = new Set(CASES.map(entry => entry.scanner));
  for (const entry of SCANNERS) assert.equal(covered.has(entry.id), true, entry.id);
});

test('provider fixtures stay synthetic', () => {
  const root = fileURLToPath(ROOT);
  const files = [];
  const walk = dir => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (entry.name.endsWith('.json')) files.push(path);
    }
  };
  walk(root);
  assert.ok(files.length >= 20, `only ${files.length} fixture files`);
  for (const path of files) {
    const text = readFileSync(path, 'utf8');
    assert.doesNotMatch(text, /sk-[A-Za-z0-9]{10,}/, path);
    assert.doesNotMatch(text, /Bearer [A-Za-z0-9._-]{12,}/, path);
    assert.doesNotMatch(text, /@(gmail|outlook|yahoo|icloud)\./i, path);
  }
});

for (const entry of CASES) {
  test(`${entry.provider} ${entry.dimension}: fixture ids, links, filing and bot tags`, async () => {
    const { found, failed } = await scanAll();
    assert.equal(failed[entry.scanner], undefined, `${entry.provider} ${entry.dimension} ${failed[entry.scanner]?.message ?? ''}`);
    const rows = found[entry.scanner].filter(item => entry.expect.some(want => want.title === item.title));
    assertRows(entry.provider, entry.dimension, rows, entry.expect);
    assert.equal(isIncomplete(found[entry.scanner]), false, `${entry.provider} ${entry.dimension} unfinished`);
  });

  test(`${entry.provider} ${entry.dimension}: a moved field fails this provider and dimension`, async () => {
    const data = clone(fixtures);
    entry.moved(data);
    const { found, failed } = await scanAll(data);
    if (failed[entry.scanner]) return;
    assert.equal(
      found[entry.scanner].some(item => item.title === entry.gone),
      false,
      `${entry.provider} ${entry.dimension} still indexed after the recorded field moved`,
    );
  });
}

const UNFINISHED = [
  {
    provider: 'chatgpt',
    dimension: 'projects',
    scanner: 'chatgpt-projects',
    routes: data => {
      data.chatgpt.projects = { ...data.chatgpt.projects, cursor: 'again' };
    },
  },
  {
    provider: 'grok',
    dimension: 'projects',
    scanner: 'grok-projects',
    routes: data => {
      data.grok.workspaces = { ...data.grok.workspaces, nextPageToken: 'again' };
    },
  },
  {
    provider: 'grok',
    dimension: 'threads',
    scanner: 'grok-chats',
    routes: data => {
      data.grok.chats = { ...data.grok.chats, nextPageToken: 'again' };
    },
  },
  {
    provider: 'gemini',
    dimension: 'threads',
    scanner: 'gemini-chats',
    routes: data => {
      data.gemini.chats = [null, 'again', data.gemini.chats[2]];
    },
  },
  {
    provider: 'copilot',
    dimension: 'threads',
    scanner: 'copilot-chats',
    routes: data => {
      data.copilot.legacy = { ...data.copilot.legacy, next: '/c/api/conversations?cursor=again' };
    },
  },
  {
    provider: 'claude',
    dimension: 'bots',
    scanner: 'claude-projects',
    routes: data => {
      data.claude.coordinators = { ...data.claude.coordinators, next_cursor: 'again' };
    },
  },
  {
    provider: 'copilot',
    dimension: 'bots',
    scanner: 'copilot-agents',
    routes: data => {
      data.copilot.agents = { ...data.copilot.agents, next: '/c/api/agents?cursor=again' };
    },
  },
];

for (const entry of UNFINISHED) {
  test(`${entry.provider} ${entry.dimension}: a repeated cursor marks the list unfinished`, async () => {
    const data = clone(fixtures);
    entry.routes(data);
    const { found, failed } = await scanAll(data);
    assert.equal(failed[entry.scanner], undefined, `${entry.provider} ${entry.dimension} ${failed[entry.scanner]?.message ?? ''}`);
    assert.equal(isIncomplete(found[entry.scanner]), true, `${entry.provider} ${entry.dimension} finished a repeated cursor`);
  });
}
