import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { controlEnabled, copiedValue, groups } from '../src/preference-groups.mjs';

const token = 'ab'.repeat(32);
const url = 'http://127.0.0.1:41479/mcp';
const connection = JSON.stringify({
  mcpServers: {
    Orbiter: { url, headers: { Authorization: `Bearer ${token}` } },
  },
}, null, 2);
const link = { url, connection };

test('preferences are Connect Link, MCP, and Save', () => {
  assert.deepEqual(groups.map(group => group.title), ['Connect Link', 'MCP', 'Save']);
  assert.deepEqual(groups[0].controls.map(control => control.label), ['Install Orbiter Link', 'Pair a browser', 'Forget pairing']);
  assert.deepEqual(groups[1].controls.map(control => control.label), ['Connect with Claude', 'Copy connection JSON', 'Copy MCP URL']);
  assert.deepEqual(groups[2].controls.map(control => [control.label, control.note].filter(Boolean)), [
    ['Backup'],
    ['Sync', 'Coming soon'],
    ['Restore'],
  ]);
});

test('sync cannot be activated, and the other controls follow the service', () => {
  const states = [{}, { native: true }, { native: true, service: true }, { native: true, service: true, paired: true, ready: true }];
  for (const state of states) assert.equal(controlEnabled('sync', state), false);
  assert.equal(controlEnabled('copy-url', {}), false);
  assert.equal(controlEnabled('copy-connection', { native: true }), false);
  assert.equal(controlEnabled('copy-url', { native: true, service: true }), true);
  assert.equal(controlEnabled('copy-connection', { native: true, service: true }), true);
  assert.equal(controlEnabled('connect-claude', { native: true }), true);
  assert.equal(controlEnabled('connect-claude', {}), false);
  assert.equal(controlEnabled('forget-pairing', { native: true, service: true }), true);
  assert.equal(controlEnabled('forget-pairing', { native: true, paired: true }), false);
  assert.equal(controlEnabled('forget-pairing', {}), false);
  assert.equal(controlEnabled('backup', {}), true);
  assert.equal(controlEnabled('restore', {}), false);
  assert.equal(controlEnabled('restore', { ready: true }), true);
  assert.equal(controlEnabled('install-link', { native: true, service: true }), true);
});

test('the URL copy has no token and the connection copy is the only one that does', () => {
  assert.equal(copiedValue(link, 'copy-url'), url);
  assert.equal(copiedValue(link, 'copy-connection'), connection);
  assert.equal(copiedValue(link, 'copy-url').includes(token), false);
  assert.equal(copiedValue({ url: `${url}?token=${token}`, connection }, 'copy-url'), null);
  assert.equal(copiedValue({ url: `http://127.0.0.1:41479/mcp/${token}`, connection: connection.replace(url, `http://127.0.0.1:41479/mcp/${token}`) }, 'copy-connection'), null);
  assert.equal(copiedValue({ url, connection: connection.replace(token, `${token}${token}`) }, 'copy-connection'), null);
  assert.equal(copiedValue(link, 'sync'), null);
});

test('local setup names the streamable HTTP transport for each client', () => {
  const guide = readFileSync(new URL('../INSTALL.md', import.meta.url), 'utf8');
  for (const heading of ['### Claude', '### ChatGPT', '### Grok', '### Grok Bot', '### Cursor']) {
    assert.equal(guide.includes(heading), true, heading);
  }
  assert.match(guide, /Streamable HTTP/);
  assert.match(guide, /POST \/mcp/);
  assert.match(guide, /127\.0\.0\.1/);
  assert.match(guide, /<pairing token>/);
  assert.match(guide, /no event stream|There is no event stream|405/);
  assert.equal(/[0-9a-f]{64}/.test(guide), false);
  assert.match(guide, /does not listen on the LAN|not on the LAN|loopback only/i);
});
