import test from 'node:test';
import assert from 'node:assert/strict';
import { searchPath } from '../browser-extension/orbit.js';
import { NEW_CHATS } from '../browser-extension/providers.js';

test('the search route asks for matches and names the provider filter', () => {
  const path = searchPath({ q: 'robot arm', provider: 'grok', type: 'chat' });
  const query = new URLSearchParams(path.slice(path.indexOf('?') + 1));
  assert.equal(path.startsWith('/search?'), true);
  assert.equal(query.get('q'), 'robot arm');
  assert.equal(query.get('provider'), 'grok');
  assert.equal(query.get('type'), 'chat');
  assert.equal(query.get('limit'), null);
  const limited = new URLSearchParams(searchPath({ q: '', provider: 'grok', limit: 1 }).slice(8));
  assert.equal(limited.get('limit'), '1');
  assert.equal(limited.get('provider'), 'grok');
});

test('a new chat is a link to the provider, including Grok', () => {
  assert.deepEqual(NEW_CHATS.map(provider => [provider.id, provider.url]), [
    ['claude', 'https://claude.ai/new'],
    ['chatgpt', 'https://chatgpt.com/'],
    ['grok', 'https://grok.com/'],
    ['gemini', 'https://gemini.google.com/app'],
    ['copilot', 'https://copilot.microsoft.com/'],
  ]);
});
