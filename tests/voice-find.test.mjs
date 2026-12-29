import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { chosenRows, findRequest, retyped, spokenFind } from '../src/voice-find.mjs';
import { parseCommand } from '../src/voice-routing.mjs';
import { searchItems } from '../src/providers.mjs';

const row = (id, type, title, tags) => ({ id, type, title, provider: 'chatgpt', url: '', note: '', pinned: false, updated: 1, ...(tags && { tags }) });
const items = [
  row('b1', 'project', 'Go To Market GPT', ['bot']), row('b2', 'project', 'Go To Market GPT', ['bot']),
  row('a', 'chat', 'Apollo'), row('l', 'chat', 'Latency > 100ms'), row('l2', 'chat', 'Latency budget'),
];
const ids = rows => rows?.map(item => item.id);

test('bots that share a spoken alias are listed, though no search finds the alias', () => {
  assert.deepEqual(searchItems(items, 'GTM', 'all', 'bot'), []);
  const spoken = spokenFind({ scope: 'bot', prompt: 'list the risks', ids: ['b1', 'b2', 'gone'] });
  assert.deepEqual(ids(chosenRows(items, spoken, 'all', 'bot')), ['b1', 'b2']);
  assert.equal(chosenRows(items, spoken, 'all', 'all'), null, 'another scope searches again');
  assert.equal(chosenRows(items, spoken, 'claude', 'bot'), null, 'another tool searches again');
  assert.equal(chosenRows(items, retyped(spoken), 'all', 'bot'), null, 'typing searches again');
  assert.equal(chosenRows(items, spokenFind({}), 'all', 'all'), null, 'no ids is a search, not an empty list');
});

test('a ">" in a saved title stays in the title, and the prompt stays whole', () => {
  const spoken = spokenFind({ prompt: 'explain why p95 > p50', ids: ['l'] });
  const asked = findRequest('Latency > 100ms', spoken);
  assert.deepEqual(asked, { query: 'Latency > 100ms', prompt: 'explain why p95 > p50' });
  assert.deepEqual(ids(searchItems(items, asked.query)), ['l']);
  assert.deepEqual(findRequest('Latency > 100ms', spokenFind({})), { query: 'Latency > 100ms', prompt: '' });
  assert.deepEqual(findRequest('Latency > why', null), { query: 'Latency', prompt: 'why' }, 'typing still splits');
});

test('a prompt outlives a miss while the name is corrected', () => {
  const missed = spokenFind({ prompt: 'summarize the week' });
  assert.deepEqual(findRequest('Apolo', missed), { query: 'Apolo', prompt: 'summarize the week' });
  assert.deepEqual(findRequest('Apollo', retyped(missed)), { query: 'Apollo', prompt: 'summarize the week' });
  assert.equal(retyped(spokenFind({})), null, 'with no prompt, typing returns to the typed syntax');
  assert.equal(retyped({ ...missed, prompt: null }), null, 'so does a discarded prompt');
});

test('a named browser is kept for the matches it was said about, and no longer', () => {
  const tied = spokenFind({ ids: ['b1', 'b2'], scope: 'bot', browser: 'Firefox' });
  assert.equal(tied.browser, 'Firefox');
  assert.deepEqual(ids(chosenRows(items, tied, 'all', 'bot')), ['b1', 'b2']);
  assert.equal(retyped(tied), null);
  assert.equal(retyped({ ...tied, prompt: 'plan' }).browser, '', 'typing keeps the prompt and drops the browser');
  assert.equal(spokenFind({}).browser, '');
});

test('a miss is searched in the kind that was asked for', () => {
  assert.deepEqual(ids(searchItems(items, 'Apollo')), ['a']);
  assert.deepEqual(searchItems(items, 'Apollo', 'all', 'project'), []);
});

test('a spoken prompt keeps a leading minus sign', () => {
  assert.equal(parseCommand('New chat in Claude about -5 degrees').prompt, '-5 degrees');
  assert.equal(parseCommand('New chat in Claude -5 degrees').prompt, '-5 degrees');
  assert.equal(parseCommand('New chat in Claude, about - pricing').prompt, 'pricing');
});

test('App hands every part of a spoken search over apart', () => {
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.ok(app.includes("payload.scope||'all',payload.prompt,payload.ids,payload.browser||'')"), 'voice-find drops the scope, the prompt, the ids or the browser');
  const show = app.slice(app.indexOf('const showFound='), app.indexOf('const drawer=useVoiceDrawer'));
  assert.ok(show.includes('setScope(target)'), 'a spoken search leaves the previous scope tab selected');
  assert.ok(app.includes('findRequest(query,spoken)') && app.includes('chosenRows(data.items,spoken,filter,scope)'));
  assert.ok(!app.includes('> ${prompt}'), 'a title and a prompt are joined with ">" again');
});

test('a spoken prompt is handed to Orbiter Link like a typed one, and it is the spoken one', () => {
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  const voice = app.slice(app.indexOf('onVoice.current={'), app.indexOf('const showAdd='));
  assert.ok(voice.includes('placePrimed(provider,url,composed,go,say)'), 'voice-open drops the prompt when typing into a chat is on');
  const launch = app.slice(app.indexOf('const launchPrimed='), app.indexOf('onVoice.current={'));
  assert.ok(launch.includes('placePrimed(provider.id,provider.url,composed'), 'a spoken new chat hands over the typed box instead');
  assert.ok(app.includes("decision.mode==='handoff'?handOff(decision.url,provider,prompt,open,say)"), 'the shared prime path no longer hands the prompt to Orbiter Link');
});
