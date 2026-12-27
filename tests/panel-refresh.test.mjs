import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

// What an open panel does on its own while the person works elsewhere (review of #369).
const apps = { claude: true, chatgpt: true, grok: true, gemini: true, copilot: true };
const saved = [
  { type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' },
  { type: 'project', title: 'Apollo', provider: 'claude', url: 'https://claude.ai/project/a' },
];
const calls = [];
let release = null; // While set, a POST waits for it.
const desktop = async (url, options) => {
  if (url.pathname === '/health') return json({ orbit: true });
  if (url.pathname === '/apps') return json({ apps: { ...apps }, defaultApp: 'claude', insertDraft: true });
  if (url.pathname === '/chats') {
    const { items } = JSON.parse(options.body);
    calls.push(`send ${items.map(item => item.title)}`);
    if (release) await release;
    saved.push(...items);
    return json({ added: items.length, skipped: 0 });
  }
  if (url.pathname !== '/search') return new Response('{}', { status: 404 });
  const { type, provider, limit } = Object.fromEntries(url.searchParams);
  calls.push(limit ? `probe ${provider}` : `search ${type} ${provider}`);
  const matches = saved.filter(item => (type === 'all' || item.type === type) && (provider === 'all' || item.provider === provider));
  return json({ matches, total: matches.length });
};

const page = await loadPage('panel.html', { store: { token: 'paired', port: 41479 }, desktop });
const { els, tabs, store, session } = page;
const chat = (id, provider = 'claude') => ({ id, type: 'chat', title: id, provider, url: `https://claude.ai/chat/${id}` });

const realNow = Date.now;
let skipped = 0;
/** The person changes browser tab after the refresh interval. */
async function later() {
  skipped += 16_000;
  Date.now = () => realNow() + skipped;
  page.onActivated.fire({});
  await settle();
}

test('a refresh on Voice keeps the project list it is hiding', async () => {
  tabs.projects.click();
  await settle();
  assert.deepEqual(page.titles(), ['Apollo']);
  tabs.voice.click();
  calls.length = 0;
  await later();
  assert.deepEqual(calls.filter(call => call.startsWith('search')), ['search project all']);
  tabs.projects.click();
  await settle();
  assert.deepEqual(page.titles(), ['Apollo']);
  // Find still gets its own list back.
  tabs.voice.click();
  tabs.find.click();
  await settle();
  assert.deepEqual(page.titles(), ['Budget', 'Project · Apollo']);
});

test('a refresh sends what was waiting, then searches', async () => {
  await chrome.storage.local.set({ queue: [chat('waited')] });
  calls.length = 0;
  await later();
  assert.deepEqual(calls, ['send waited', 'search all all']);
  assert.deepEqual(store.queue, []);
  assert.equal(els.queue.hidden, true);
  assert.ok(page.titles().includes('waited'));
});

test('refreshes that overlap send a waiting chat once', async () => {
  await chrome.storage.local.set({ queue: [chat('once')] });
  calls.length = 0;
  let open;
  release = new Promise(resolve => { open = resolve; });
  const finished = { import: { oldValue: { running: true }, newValue: { running: false, added: 0, skipped: 0 } } };
  page.onChanged.fire(finished, 'local');
  page.onChanged.fire(finished, 'local');
  await settle();
  page.onChanged.fire(finished, 'local');
  await settle();
  open();
  release = null;
  await settle();
  assert.deepEqual(calls.filter(call => call.startsWith('send')), ['send once']);
  assert.equal(calls.at(-1), 'search all all');
  assert.deepEqual(store.queue, []);
});

test('turning an app off keeps its Find filter while its chats are saved', async () => {
  els['find-tools'].children[page.chips().indexOf('Claude')].click();
  await settle();
  apps.claude = false;
  calls.length = 0;
  await later();
  assert.deepEqual(calls, ['probe claude', 'search all claude']);
  assert.ok(page.chips().includes('Claude'));
  assert.equal(els['find-tools'].children[page.chips().indexOf('Claude')]['aria-pressed'], 'true');
  assert.equal(els.launch.children.some(button => /Claude/.test(button.children.at(-1))), false, 'New chat must not offer it');

  // With nothing saved from it, the filter goes and Find shows everything again.
  saved.splice(0, saved.length, { type: 'chat', title: 'Other', provider: 'chatgpt', url: 'https://chatgpt.com/c/1' });
  await later();
  assert.equal(page.chips().includes('Claude'), false);
  assert.deepEqual(page.titles(), ['Other']);
});

test('a refresh overtaken between its two stages still settles the filter', async () => {
  els['find-tools'].children[page.chips().indexOf('ChatGPT')].click();
  await settle();
  apps.chatgpt = false;
  saved.length = 0;
  await chrome.storage.local.set({ queue: [chat('slow')] });
  let open;
  release = new Promise(resolve => { open = resolve; });
  await later();
  assert.ok(page.chips().includes('ChatGPT'), 'kept while the probes are pending');
  await later();
  open();
  release = null;
  await settle();
  assert.equal(page.chips().includes('ChatGPT'), false);
  assert.deepEqual(page.titles(), ['slow']);
});

test('a draft goes only to the panel in the window it was typed in', async () => {
  page.type('');
  await chrome.storage.session.set({ 'panelDraft:2': 'for the other window' });
  await settle();
  assert.equal(els.find.value, '');
  assert.equal(session['panelDraft:2'], 'for the other window', 'it is still there for window 2');
  tabs.voice.click();
  await chrome.storage.session.set({ 'panelDraft:1': 'budget' });
  await settle();
  assert.equal(els.find.value, 'budget');
  assert.equal(tabs.find['aria-selected'], 'true');
  assert.equal('panelDraft:1' in session, false);
});

test('a draft does not replace different text that is already there', async () => {
  page.type('> summarize my notes');
  await chrome.storage.session.set({ 'panelDraft:1': '> outline a talk' });
  await settle();
  assert.equal(els.find.value, '> summarize my notes');
  assert.equal(els['draft-offer'].hidden, false);
  assert.match(els['draft-text'].textContent, /outline a talk/);
  els['draft-keep'].click();
  assert.equal(els['draft-offer'].hidden, true);
  assert.equal(els.find.value, '> summarize my notes');

  await chrome.storage.session.set({ 'panelDraft:1': '> outline a talk' });
  await settle();
  els['draft-use'].click();
  assert.equal(els.find.value, '> outline a talk');
  assert.equal(tabs.new['aria-selected'], 'true');
  assert.equal(els['draft-offer'].hidden, true);

  // The mark New chat puts there is not something the person typed.
  page.type('');
  tabs.new.click();
  assert.equal(els.find.value, '> ');
  await chrome.storage.session.set({ 'panelDraft:1': 'budget > compare' });
  await settle();
  assert.equal(els.find.value, 'budget > compare');
  assert.equal(tabs.find['aria-selected'], 'true');
});
