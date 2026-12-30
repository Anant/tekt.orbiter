import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

test('Link groups same-named projects and opens the chats filed under them', async () => {
  const projects = [
    { id: 'claude-inbox', type: 'project', title: '.inbox', provider: 'claude', url: 'https://claude.ai/project/a', updated: 2 },
    { id: 'chatgpt-inbox', type: 'project', title: '.Inbox', provider: 'chatgpt', url: 'https://chatgpt.com/project/b', updated: 3 },
  ];
  const chats = [
    { id: 'c1', type: 'chat', title: 'Standup notes', provider: 'claude', url: 'https://claude.ai/chat/c1', projectId: 'claude-inbox', updated: 4 },
    { id: 'c2', type: 'chat', title: 'Vendor mail', provider: 'chatgpt', url: 'https://chatgpt.com/c/c2', projectId: 'chatgpt-inbox', updated: 5 },
  ];
  const page = await loadPage('panel.html', {
    store: { token: 'paired', port: 41479 },
    desktop: url => {
      if (url.pathname === '/health') return json({ orbit: true });
      if (url.pathname === '/apps') return json({ apps: { claude: true, chatgpt: true }, defaultApp: 'claude', insertDraft: false });
      if (url.pathname !== '/search') return new Response('{}', { status: 404 });
      if (url.searchParams.get('limit') && url.searchParams.get('type') !== 'chat') return json({ matches: [], total: 0 });
      const type = url.searchParams.get('type');
      if (type === 'project') return json({ matches: projects, total: 2 });
      if (type === 'chat') return json({ matches: chats, total: 2 });
      return json({ matches: chats, total: 2 });
    },
  });
  page.tabs.projects.click();
  await settle();
  assert.equal(page.els.results.children.length, 1);
  assert.equal(page.els.results.children[0].children[1].textContent, '.Inbox');
  page.els.results.children[0].click();
  await settle();
  const labels = page.els.results.children.map(row => row.textContent || row.children[1]?.textContent);
  assert.equal(labels[0], 'All projects');
  assert.ok(labels.includes('.inbox') || labels.includes('.Inbox'));
  assert.ok(labels.includes('Standup notes'));
  assert.ok(labels.includes('Vendor mail'));
});
