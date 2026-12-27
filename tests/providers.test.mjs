import test from 'node:test';
import assert from 'node:assert/strict';
import { appSettings, changeApp, chatSort, filterApps, isBot, keptTags, launchApps, searchItems, validateChatUrl } from '../src/providers.mjs';
test('accepts an official conversation URL only for its provider',()=>{
  assert.equal(validateChatUrl('https://claude.ai/chat/123','claude'),'https://claude.ai/chat/123');
  assert.equal(validateChatUrl('https://chatgpt.com/c/123','chatgpt'),'https://chatgpt.com/c/123');
  assert.equal(validateChatUrl('https://claude.ai/chat/123','chatgpt'),null);
  assert.equal(validateChatUrl('https://gemini.google.com/app/c_abc','gemini'),'https://gemini.google.com/app/c_abc');
  assert.equal(validateChatUrl('https://gemini.google.com/gem/da23325c2fca','gemini'),'https://gemini.google.com/gem/da23325c2fca');
  assert.equal(validateChatUrl('https://gemini.google.com/app/c_abc','claude'),null);
  assert.equal(validateChatUrl('https://copilot.microsoft.com/chats/abc','copilot'),'https://copilot.microsoft.com/chats/abc');
  assert.equal(validateChatUrl('https://copilot.com/chat/conversation/abc','copilot'),'https://copilot.com/chat/conversation/abc');
  assert.equal(validateChatUrl('https://m365.cloud.microsoft/chat/conversation/abc','copilot'),'https://m365.cloud.microsoft/chat/conversation/abc');
  assert.equal(validateChatUrl('https://copilot.microsoft.com/chats/abc','gemini'),null);
  assert.equal(validateChatUrl('https://copilot.com/chat/conversation/abc','gemini'),null);
});
test('rejects lookalike domains, executable schemes, credentials and custom ports',()=>{
  for(const url of ['javascript:alert(1)','http://claude.ai/chat/123','https://claude.ai.evil.com','https://evil.com/?claude.ai','https://user:pass@claude.ai/chat/123','https://claude.ai:8443/chat/123','file:///C:/Windows']) assert.equal(validateChatUrl(url,'claude'),null);
});
test('an older workspace keeps every launcher app on, and one app stays on', () => {
  assert.deepEqual(appSettings(undefined), { apps: { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true }, defaultApp: '', grok: true });
  assert.equal(appSettings({ grok: false }).apps.grok, true);
  assert.equal(appSettings({ apps: { claude: true, chatgpt: true, grok: false } }).apps.grok, false);
  assert.equal(appSettings({ apps: { claude: true, chatgpt: true, grok: false } }).apps.gemini, true);
  assert.equal(appSettings({ apps: { claude: true, chatgpt: true, grok: false } }).apps.copilot, true);
  assert.equal(appSettings({ apps: { claude: false, chatgpt: false, grok: false, gemini: false, copilot: false } }).apps.claude, true);
  assert.equal(appSettings({ apps: { claude: true, chatgpt: false, grok: true }, defaultApp: 'chatgpt' }).defaultApp, '');
  assert.equal(appSettings({ apps: { claude: false, chatgpt: true, grok: false }, defaultApp: 'chatgpt' }).defaultApp, 'chatgpt');
  assert.equal(appSettings({ apps: { claude: true, chatgpt: true, grok: true }, defaultApp: 'constructor' }).defaultApp, '');
});

test('turning apps on and off refuses the last one and can set a default', () => {
  const on = changeApp({ grok: true }, 'grok', 'toggle');
  assert.equal(on.ok, true);
  assert.equal(on.apps.grok, false);
  const claudeOff = changeApp({ apps: on.apps }, 'claude', 'toggle');
  assert.equal(claudeOff.ok, true);
  assert.equal(claudeOff.apps.claude, false);
  const chatgptOff = changeApp({ apps: claudeOff.apps }, 'chatgpt', 'toggle');
  assert.equal(chatgptOff.ok, true);
  const geminiOff = changeApp({ apps: chatgptOff.apps }, 'gemini', 'toggle');
  assert.equal(geminiOff.ok, true);
  const refused = changeApp({ apps: geminiOff.apps }, 'copilot', 'toggle');
  assert.equal(refused.ok, false);
  assert.match(refused.reason, /At least one app stays on/);
  assert.equal(refused.apps.copilot, true);
  const unnamed = changeApp({ apps: { claude: true, chatgpt: true, grok: false } }, 'grok', 'default');
  assert.equal(unnamed.ok, false);
  const chosen = changeApp({ apps: { claude: true, chatgpt: true, grok: true } }, 'grok', 'default');
  assert.equal(chosen.defaultApp, 'grok');
  const cleared = changeApp({ apps: chosen.apps, defaultApp: 'grok' }, 'grok', 'default');
  assert.equal(cleared.defaultApp, '');
  const dropped = changeApp({ apps: chosen.apps, defaultApp: 'grok' }, 'grok', 'toggle');
  assert.equal(dropped.defaultApp, '');
  assert.deepEqual(launchApps({ apps: chosen.apps, defaultApp: 'grok' }).map(provider => provider.id), ['grok', 'claude', 'chatgpt', 'gemini', 'copilot']);
  const saved = [{ provider: 'grok', type: 'chat' }];
  assert.deepEqual(filterApps({ apps: { claude: true, chatgpt: true, grok: false } }, saved).map(provider => provider.id), ['claude', 'chatgpt', 'gemini', 'copilot', 'grok']);
  assert.equal(isBot({ tags: ['bot'] }), true);
  assert.equal(isBot({ tags: [] }), false);
  assert.deepEqual(keptTags([' bot ', 'finance', 'finance', 'bot', 1, '']), ['bot', 'finance']);
});

test('search uses every query word and respects provider and item type',()=>{
  const items=[{title:'Robot Camera',provider:'claude',type:'chat',note:'Panoramic',pinned:false,updated:3},{title:'Robot firmware',provider:'codex',type:'project',note:'Camera driver',pinned:true,updated:1},{title:'Design sketches',provider:'chatgpt',type:'chat',note:'Robot',pinned:false,updated:4}];
  assert.deepEqual(searchItems(items,'robot camera').map(i=>i.title),['Robot firmware','Robot Camera']);
  assert.deepEqual(searchItems(items,'robot','claude','chat').map(i=>i.title),['Robot Camera']);
  assert.equal(searchItems(items,'nonexistent').length,0);
  const bots=[{title:'Helper',provider:'chatgpt',type:'project',note:'',folder:'',pinned:false,updated:1,tags:['bot']}];
  assert.deepEqual(searchItems(bots,'bot').map(item=>item.title),['Helper']);
});

test('the bots filter lists cataloged bots and leaves them out of projects', () => {
  const items = [
    { title: 'Helper', provider: 'chatgpt', type: 'project', note: '', pinned: false, updated: 2, tags: ['bot'] },
    { title: 'Field bot', provider: 'grok', type: 'project', note: '', pinned: true, updated: 1, tags: ['bot'] },
    { title: 'Field guide', provider: 'gemini', type: 'project', note: '', pinned: false, updated: 3, tags: ['bot'] },
    { title: 'Firmware', provider: 'grok', type: 'project', note: '', pinned: false, updated: 4 },
    { title: 'A chat', provider: 'claude', type: 'chat', note: 'bot mention', pinned: false, updated: 5 },
    { title: 'Bot planning', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 6, tags: ['bot'] },
  ];
  assert.deepEqual(searchItems(items, '', 'all', 'bot').map(item => item.title), ['Field bot', 'Field guide', 'Helper']);
  assert.deepEqual(searchItems(items, '', 'all', 'project').map(item => item.title), ['Firmware']);
  assert.deepEqual(searchItems(items, '', 'all', 'chat').map(item => item.title), ['Bot planning', 'A chat']);
  assert.deepEqual(searchItems(items, 'helper', 'chatgpt', 'bot').map(item => item.title), ['Helper']);
  assert.deepEqual(searchItems(items, '', 'all', 'all').map(item => item.title), ['Field bot', 'Bot planning', 'A chat', 'Firmware', 'Field guide', 'Helper']);
});

test('search sorts by recency unless alphabetical is chosen, and pins stay first', () => {
  const items = [
    { title: 'Gamma', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 30 },
    { title: 'alpha', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 10 },
    { title: 'Beta', provider: 'claude', type: 'chat', note: '', pinned: true, updated: 5 },
    { title: 'Alpha', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 20 },
  ];
  assert.equal(chatSort(undefined), 'recent');
  assert.equal(chatSort('nope'), 'recent');
  assert.equal(chatSort('alpha'), 'alpha');
  assert.deepEqual(searchItems(items, '', 'all', 'chat').map(item => item.title), ['Beta', 'Gamma', 'Alpha', 'alpha']);
  assert.deepEqual(searchItems(items, '', 'all', 'chat', 'recent').map(item => item.title), ['Beta', 'Gamma', 'Alpha', 'alpha']);
  assert.deepEqual(searchItems(items, '', 'all', 'chat', 'alpha').map(item => item.title), ['Beta', 'Alpha', 'alpha', 'Gamma']);
  const accented = [
    { title: 'Zebra', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 1 },
    { title: 'Éclair', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 2 },
    { title: 'echo', provider: 'claude', type: 'chat', note: '', pinned: false, updated: 3 },
  ];
  assert.deepEqual(searchItems(accented, '', 'all', 'chat', 'alpha').map(item => item.title), ['echo', 'Éclair', 'Zebra']);
  assert.deepEqual(searchItems(items, '', 'all', 'chat', 'sideways').map(item => item.title), ['Beta', 'Gamma', 'Alpha', 'alpha']);
});

// #31: two accounts on one provider are told apart; one account is not worth a filter.
test('accounts appear only when a provider has two to tell apart, and never as an email', async () => {
  const { accountsOf, accountLabel, inAccount } = await import('../src/providers.mjs');
  const row = (provider, accountId) => ({ provider, ...(accountId === undefined ? {} : { accountId }) });
  const items = [row('claude', 'org-aaaa1111'), row('claude', 'org-aaaa1111'), row('claude', 'org-bbbb2222'), row('claude'),
    row('chatgpt', 'acct-1'), row('chatgpt', ''), row('grok')];
  assert.deepEqual(accountsOf(items, 'claude'), [
    { id: 'org-aaaa1111', label: 'Account …1111', count: 2 },
    { id: 'org-bbbb2222', label: 'Account …2222', count: 1 },
    { id: '', label: 'Account not recorded', count: 1 },
  ]);
  assert.deepEqual(accountsOf(items, 'chatgpt'), [], 'one known account and some unrecorded rows is not two accounts');
  assert.deepEqual(accountsOf(items, 'grok'), []);
  assert.equal(accountLabel(''), 'Account not recorded');
  assert.equal(inAccount(items[0], 'all'), true);
  assert.equal(inAccount(items[0], 'org-bbbb2222'), false);
  assert.equal(inAccount(items[3], ''), true, 'a row with no account is found under "not recorded"');
  assert.equal(inAccount(items[0], ''), false);
});
