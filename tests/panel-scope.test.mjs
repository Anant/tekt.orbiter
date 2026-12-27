import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

// #396: the desktop's Find has All, Chats, Projects and Bots. Orbiter Link had only Projects.
test('the panel offers the desktop scopes, and Bots asks Orbiter for bots', async () => {
  const types = [];
  const page = await loadPage('panel.html', {
    store: { token: 'paired', port: 41479 },
    desktop: url => {
      if (url.pathname === '/health') return json({ orbit: true });
      if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true, grok: true }, defaultApp: 'claude', insertDraft: false });
      if (url.pathname !== '/search') return new Response('{}', { status: 404 });
      if (url.searchParams.get('limit')) return json({ matches: [], total: 0 });
      const type = url.searchParams.get('type');
      types.push(type);
      const item = type === 'bot'
        ? { type: 'project', title: 'Research bot', provider: 'grok', url: 'https://grok.com/project/r', tags: ['bot'] }
        : { type: 'chat', title: 'Budget', provider: 'claude', url: 'https://claude.ai/chat/b' };
      return json({ matches: [item], total: 1 });
    },
  });
  const { els, tabs } = page;
  const scopes = () => els['find-scope'].children;
  const pressed = () => scopes().filter(button => button['aria-pressed'] === 'true').map(button => button.children.at(-1));

  assert.deepEqual(scopes().map(button => button.children.at(-1)), ['All', 'Chats', 'Projects', 'Bots']);
  assert.deepEqual(pressed(), ['All']);

  await scopes()[3].click();
  await settle();
  assert.equal(types.at(-1), 'bot');
  assert.deepEqual(pressed(), ['Bots']);
  assert.equal(els.heading.textContent, 'Bots');
  // A bot is stored as a project. In its own list it is not labelled as one.
  assert.equal(page.titles()[0], 'Research bot');

  // Projects is the rail's own tab, so the chip goes there and the others come back from it.
  await scopes()[2].click();
  await settle();
  assert.equal(tabs.projects['aria-selected'], 'true');
  assert.equal(types.at(-1), 'project');
  assert.deepEqual(pressed(), ['Projects']);

  await scopes()[1].click();
  await settle();
  assert.equal(tabs.find['aria-selected'], 'true');
  assert.equal(types.at(-1), 'chat');
  assert.deepEqual(pressed(), ['Chats']);
});
