import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { matchedLine, messageTextLine, offNeedsConfirm, offWarning, providerName } from '../src/message-text.mjs';
import { providers } from '../src/providers.mjs';
import { emptyData, sanitizeData } from '../src/storage.ts';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const row = change => ({ provider: 'claude', on: true, enabledAt: 1, chats: 1240, chatsWithText: 2, messages: 31, ...change });

test('a provider that is on but empty does not read as if its chats were searched', () => {
  assert.equal(messageTextLine(row({ on: false, messages: 0 })), 'Off. No message text is stored.');
  assert.equal(messageTextLine(row({ messages: 0, chatsWithText: 0 })), 'On. No message text has been saved yet.');
  assert.equal(messageTextLine(row()), 'On. 31 messages from 2 of 1,240 saved chats.');
  assert.equal(messageTextLine(row({ messages: 1, chatsWithText: 1, chats: 1 })), 'On. 1 message from 1 of 1 saved chat.');
});

test('turning off asks first only when it would delete something', () => {
  assert.equal(offNeedsConfirm(row()), true);
  assert.equal(offNeedsConfirm(row({ messages: 0 })), false);
  assert.equal(offNeedsConfirm(row({ on: false })), false);
  assert.equal(offWarning(row()), 'This deletes 31 messages of Claude text from this computer. The saved chats stay.');
});

test('a title match is not presented as something that was said', () => {
  assert.equal(matchedLine({ matchedIn: ['title'] }), 'Found in the title, link, note or tags');
  assert.equal(matchedLine({ matchedIn: ['text', 'title'] }), 'Found in the messages');
});

test('every provider the database can turn on has a name here', () => {
  const hosts = read('../src-tauri/src/providers.rs').split('PROVIDER_HOSTS')[1].split('];')[0];
  const ids = [...hosts.matchAll(/\(\s*"([a-z-]+)",\s*&\[/g)].map(match => match[1]);
  assert.deepEqual(ids.toSorted(), providers.map(provider => provider.id).toSorted());
  for (const id of ids) assert.notEqual(providerName(id), id);
});

test('the choice is not a workspace setting, so a restored backup cannot turn it on', () => {
  assert.equal(JSON.stringify(emptyData).includes('messageText'), false);
  const restored = sanitizeData({ items: [], settings: { messageText: { claude: true } } });
  assert.equal('messageText' in restored.settings, false);
});

test('Settings has one switch per provider and says what turning it on means', () => {
  const panel = read('../src/Preferences.tsx');
  assert.match(panel, /sections:\['providers','sync','message-text','behavior'\]/);
  const section = read('../src/settings/MessageTextSection.tsx');
  assert.match(section, /aria-label=\{`Message text for \$\{name\}`\}/);
  assert.equal((section.match(/role="switch"/g) || []).length, 1, 'no switch for every provider at once');
  for (const said of ['Off for every provider', 'not encrypted', 'left out of backups', 'MCP', 'does not send message text yet']) {
    assert.ok(section.includes(said), said);
  }
  assert.match(section, /\{answer\.note\}/);
});
