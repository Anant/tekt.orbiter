import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

// panel.html runs popup.js. This drives its real handlers against a paired, answering desktop.
test('the rail: tabs, projects, a new chat, and keeping up with the browser', async () => {
  const store = { token: 'paired', port: 41479 };
  const searches = [];
  let running = true;
  const page = await loadPage('panel.html', {
    store,
    tab: { url: 'https://claude.ai/chat/one', title: 'One' },
    desktop: url => {
      if (!running) throw TypeError('fetch failed');
      if (url.pathname === '/health') return json({ orbit: true });
      if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true, grok: false, gemini: false, copilot: false }, defaultApp: 'chatgpt', insertDraft: true });
      if (url.pathname !== '/search') return new Response('{}', { status: 404 });
      if (url.searchParams.get('limit')) return json({ matches: [], total: 0 });
      const type = url.searchParams.get('type');
      searches.push([type, url.searchParams.get('q')]);
      const item = type === 'project'
        ? { type, title: 'Apollo', provider: 'claude', url: 'https://claude.ai/project/a' }
        : { type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' };
      return json({ matches: [item], total: 1 });
    },
  });
  const { els, sent, tabs, key, onActivated, onUpdated, onChanged } = page;
  const rowName = () => page.titles()[0];

  assert.deepEqual(els.tabs.children.map(button => button.textContent), ['Voice', 'New chat', 'Find', 'Projects']);
  assert.equal(tabs.find['aria-selected'], 'true');
  assert.deepEqual(searches, [['all', '']]);
  assert.equal(rowName(), 'Budget');
  assert.equal(els['status-text'].textContent, 'Connected to Orbiter.');
  assert.equal(els.current.hidden, false);
  assert.equal(els.title.value, 'One');
  // No panel API in this browser, so there is no choice to offer.
  assert.equal(els['surface-choice'].hidden, undefined);

  tabs.projects.click();
  await settle();
  assert.deepEqual(searches.at(-1), ['project', '']);
  assert.equal(rowName(), 'Apollo');
  assert.equal(store.findCache.matches[0].title, 'Budget', 'projects must not replace the cached recent chats');

  tabs.new.click();
  assert.equal(els.find.value, '> ');
  assert.equal(els['new-view'].hidden, false);
  assert.equal(els['list-view'].hidden, true);
  els.find.value = '> outline a talk';
  els.find.listeners.input();
  key('Enter');
  await settle();
  const primed = sent.filter(message => message.type === 'prime');
  assert.equal(primed.length, 1);
  assert.equal(primed[0].provider, 'chatgpt');
  assert.equal(primed[0].prompt, 'outline a talk');

  // Deleting the mark is a search again.
  els.find.value = 'outline';
  els.find.listeners.input();
  assert.equal(tabs.find['aria-selected'], 'true');
  key('Escape');
  key('Escape');
  assert.equal(els.find.value, '');
  assert.equal(page.closed, false, 'Escape must not close a docked panel');
  // A bare prompt has no chat to go to, so it is a new one.
  els.find.value = '> hi';
  els.find.listeners.input();
  assert.equal(tabs.new['aria-selected'], 'true');

  tabs.voice.click();
  assert.equal(els['voice-view'].hidden, false);
  assert.equal(els.compose.hidden, true);
  key('Escape', { target: els['voice-text'] });
  assert.equal(els.find.value, '> hi', 'keys on Voice must not reach the hidden field');

  // The person renames the chat, then the site changes its own title, then they change tab.
  els.title.value = 'Mine';
  page.tab = { ...page.tab, title: 'One, renamed by the site' };
  onUpdated.fire(1, { title: page.tab.title }, { active: true });
  await settle();
  assert.equal(els.title.value, 'Mine');
  page.tab = { url: 'https://chatgpt.com/c/two', title: 'Two' };
  onActivated.fire({});
  await settle();
  assert.equal(els.title.value, 'Two');
  page.tab = {};
  onActivated.fire({});
  await settle();
  assert.equal(els.current.hidden, true);

  // An import that finishes reads the list again. Orbiter has quit by then, and the panel says so.
  running = false;
  onChanged.fire({ import: { oldValue: { running: true }, newValue: { running: false, added: 1, skipped: 0 } } }, 'local');
  await settle();
  assert.match(els['find-hint'].textContent, /isn't running/);
  assert.equal(els.retry.hidden, false);
  running = true;
  els.retry.click();
  await settle();
  assert.equal(els['status-text'].textContent, 'Connected to Orbiter.');
});
