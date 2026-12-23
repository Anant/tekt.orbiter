import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { matchedLine, messageTextLine, nextStep, offWarning, providerName } from '../src/message-text.mjs';
import { openingBrowser } from '../src/default-browser.mjs';
import { providers } from '../src/providers.mjs';
import { emptyData, messageTextStatus, recall, sanitizeData, setMessageText } from '../src/storage.ts';

const read = path => readFileSync(new URL(path, import.meta.url), 'utf8');
const row = change => ({ provider: 'claude', on: true, enabledAt: 1, chats: 1240, chatsWithText: 2, messages: 31, ...change });

test('a provider that is on but empty does not read as if its chats were searched', () => {
  assert.equal(messageTextLine(row({ on: false, messages: 0 })), 'Off. No message text is stored.');
  assert.equal(messageTextLine(row({ messages: 0, chatsWithText: 0 })), 'On. No message text has been saved yet.');
  assert.equal(messageTextLine(row()), 'On. 31 messages from 2 of 1,240 saved chats.');
  assert.equal(messageTextLine(row({ messages: 1, chatsWithText: 1, chats: 1 })), 'On. 1 message from 1 of 1 saved chat.');
});

test('turning off asks first only when it would delete something', () => {
  assert.deepEqual(nextStep(row()), { kind: 'confirm', on: false });
  assert.deepEqual(nextStep(row({ messages: 0 })), { kind: 'switch', on: false });
  assert.deepEqual(nextStep(row({ on: false, messages: 0 })), { kind: 'switch', on: true });
  assert.equal(offWarning(row()), 'This deletes 31 messages of Claude text from this computer. The saved chats stay.');
});

async function section(t) {
  const { createServer } = await import('vite');
  const server = await createServer({
    // Not URL.pathname: on Windows that is /D:/..., which Vite cannot load from.
    root: fileURLToPath(new URL('..', import.meta.url)), configFile: false, logLevel: 'silent',
    server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, esbuild: { jsx: 'automatic' },
  });
  t.after(() => server.close());
  return server.ssrLoadModule('/src/settings/MessageTextSection.tsx');
}

test('after a blocked purge the only control retries the deletion and never turns text back on', async t => {
  const { ProviderControl } = await section(t);
  const { renderToStaticMarkup } = await import('react-dom/server');
  const blocked = row({ on: false, messages: 0, chatsWithText: 0, purgePending: true });
  const sent = [];
  const control = change => ProviderControl({ row: change, busy: false, onAsk: () => sent.push('ask'), onChange: on => sent.push(on) });
  const html = renderToStaticMarkup(control(blocked));
  assert.match(html, />Retry deletion</);
  assert.doesNotMatch(html, /role="switch"/);
  control(blocked).props.onClick();
  assert.deepEqual(sent, [false]);
  assert.match(messageTextLine(blocked), /copies of the deleted text may remain/);
  // Once the retry has worked, the provider is an ordinary one that is off.
  const cleared = control({ ...blocked, purgePending: false });
  assert.match(renderToStaticMarkup(cleared), /role="switch" aria-checked="false"/);
  cleared.props.onClick();
  control(row()).props.onClick();
  assert.deepEqual(sent, [false, true, 'ask']);
});

test('a Recall result opens in the browser chosen for its provider', async t => {
  const { SourceLink } = await section(t);
  const opened = [];
  const item = { id: 'c1', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/c1' };
  SourceLink({ item, onOpen: (...args) => opened.push(args) }).props.onClick();
  assert.deepEqual(opened, [['https://claude.ai/chat/c1', 'claude']]);
  const settings = { defaultBrowser: 'Google Chrome', providerBrowsers: { claude: 'Firefox' } };
  assert.equal(openingBrowser(settings, opened[0][1]), 'Firefox');
  assert.match(read('../src/App.tsx'), /onOpen=\{\(url,provider\)=>void\(provider\?openLink\(url,provider\):tryOpen\(url\)\)\}/);
});

test('a page outside the desktop app asks nothing over HTTP', async t => {
  const asked = t.mock.method(globalThis, 'fetch', () => { throw Error('fetched'); });
  for (const call of [() => messageTextStatus(), () => setMessageText('claude', true), () => recall('pricing')]) {
    await assert.rejects(call, /only available in the Orbiter desktop app/);
  }
  assert.equal(asked.mock.callCount(), 0);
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
