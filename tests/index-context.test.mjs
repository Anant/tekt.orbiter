import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import {
  DISCLOSURE, NEED_APPROVAL, composeWithContext, contextFields, contextItems, pickedContext,
  previewContext, previewLines, releaseContext, toggleContext, togglePicked,
} from '../browser-extension/index-context.js';
import { PROMPT_LIMIT } from '../browser-extension/prime.js';

const gtm = {
  id: 'gtm', title: 'GTM launch', url: 'https://claude.ai/chat/gtm', note: 'pricing draft',
  provider: 'claude', tags: ['secret-tag'], folder: '/secret', messages: ['do not leave'],
};
const apollo = {
  id: 'apollo', title: 'Apollo risks', url: 'https://chatgpt.com/c/apollo', note: '',
  provider: 'chatgpt',
};

test('context copies title, link and note, and nothing else from the row', () => {
  assert.deepEqual(contextFields(gtm), {
    id: 'gtm', title: 'GTM launch', url: 'https://claude.ai/chat/gtm', note: 'pricing draft',
  });
  assert.equal('messages' in contextFields(gtm), false);
  assert.equal('tags' in contextFields(gtm), false);
  assert.equal('folder' in contextFields(gtm), false);
});

test('the preview lists every title, link and note, and names the recipient', () => {
  const preview = previewContext({
    items: [gtm, apollo], recipient: 'ChatGPT', destination: 'Apollo risks', prompt: 'summarise risks',
  });
  assert.equal(preview.recipient, 'ChatGPT');
  assert.equal(preview.submitted, false);
  assert.deepEqual(preview.items.map(item => [item.title, item.url, item.note]), [
    ['GTM launch', 'https://claude.ai/chat/gtm', 'pricing draft'],
    ['Apollo risks', 'https://chatgpt.com/c/apollo', ''],
  ]);
  const lines = previewLines(preview).join('\n');
  assert.match(lines, /Recipient: ChatGPT/);
  assert.match(lines, /Prompt: summarise risks/);
  assert.match(lines, /Title: GTM launch/);
  assert.match(lines, /Link: https:\/\/claude.ai\/chat\/gtm/);
  assert.match(lines, /Note: pricing draft/);
  assert.match(lines, /Title: Apollo risks/);
  assert.match(lines, /Link: https:\/\/chatgpt.com\/c\/apollo/);
  assert.match(lines, /Note: \(none\)/);
  assert.match(lines, new RegExp(DISCLOSURE.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')));
  assert.doesNotMatch(lines, /do not leave|secret-tag|\/secret/);
});

test('nothing from the index is released without approval of this use', () => {
  const blocked = releaseContext({ prompt: 'summarise risks', items: [gtm] });
  assert.equal(blocked.ok, false);
  assert.equal(blocked.prompt, '');
  assert.equal(blocked.submitted, false);
  assert.equal(blocked.report, NEED_APPROVAL);
  const again = releaseContext({ approved: false, prompt: 'summarise risks', items: [gtm] });
  assert.equal(again.ok, false);
  const released = releaseContext({ approved: true, prompt: 'summarise risks', items: [gtm] });
  assert.equal(released.ok, true);
  assert.equal(released.submitted, false);
  assert.match(released.prompt, /summarise risks/);
  assert.match(released.prompt, /GTM launch/);
  assert.match(released.prompt, /https:\/\/claude.ai\/chat\/gtm/);
  assert.match(released.prompt, /pricing draft/);
  assert.doesNotMatch(released.prompt, /do not leave/);
});

test('approval is for one use: a later call without approved still refuses', () => {
  assert.equal(releaseContext({ approved: true, prompt: 'one', items: [gtm] }).ok, true);
  assert.equal(releaseContext({ prompt: 'two', items: [gtm] }).ok, false);
});

test('a prompt with no index context is unchanged and needs no approval', () => {
  const released = releaseContext({ prompt: '  hello  ', items: [] });
  assert.deepEqual(released, { ok: true, needed: false, prompt: 'hello', submitted: false, report: '' });
});

test('context that would pass the prompt limit is refused rather than shortened', () => {
  const long = { id: 'long', title: 'x'.repeat(PROMPT_LIMIT), url: 'https://claude.ai/chat/long', note: '' };
  const released = releaseContext({ approved: true, prompt: 'ask', items: [long] });
  assert.equal(released.ok, false);
  assert.equal(released.prompt, '');
  assert.match(released.report, /does not shorten/);
  assert.match(released.report, /Nothing was sent/);
});

test('the destination row is not copied into its own composer', () => {
  assert.deepEqual(contextItems([gtm, apollo], ['gtm', 'apollo'], 'apollo').map(item => item.id), ['gtm']);
  assert.deepEqual(pickedContext([gtm, apollo], 'gtm').map(item => item.id), ['apollo']);
});

test('selecting context is a toggle, and a row with no id is known by its link', () => {
  assert.deepEqual(toggleContext(['gtm'], 'apollo'), ['gtm', 'apollo']);
  assert.deepEqual(toggleContext(['gtm', 'apollo'], 'gtm'), ['apollo']);
  const linked = { title: 'No id', url: 'https://claude.ai/chat/noid', note: 'n' };
  assert.equal(togglePicked([], linked)[0].url, linked.url);
  assert.deepEqual(togglePicked([linked], linked), []);
});

test('composed context names title, link and note for every item', () => {
  const text = composeWithContext('go', [gtm, apollo]);
  assert.match(text, /^go\n\nContext from the Orbiter index:/);
  assert.match(text, /Title: GTM launch/);
  assert.match(text, /Note: \(none\)/);
});

test('Find and Link both wait for approval before placing index context', () => {
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  const popup = readSource(new URL('../browser-extension/popup.js', import.meta.url));
  const search = readSource(new URL('../browser-extension/search.js', import.meta.url));
  for (const source of [app, popup, search]) {
    assert.match(source, /releaseContext/);
    assert.match(source, /previewContext/);
  }
  for (const page of ['../src/App.tsx', '../browser-extension/popup.html', '../browser-extension/panel.html', '../browser-extension/search.html']) {
    assert.match(readSource(new URL(page, import.meta.url)), /Approve this use/);
  }
  assert.match(app, /approved:true/);
  assert.match(popup, /approved: true/);
  assert.match(search, /approved: true/);
});
