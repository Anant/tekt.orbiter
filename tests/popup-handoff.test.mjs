import assert from 'node:assert/strict';
import test from 'node:test';
import { json, loadPage, settle } from './_panel.mjs';

test('Open in side panel addresses the text to its own window, and takes it back when no panel opens', async () => {
  const opened = [];
  let refuse = false;
  const { els, session, ...page } = await loadPage('popup.html', {
    store: {},
    desktop: () => json({}),
    extra: {
      windows: { getCurrent: async () => ({ id: 7 }) },
      sidePanel: {
        setPanelBehavior: async () => {},
        open: async options => { opened.push(options); if (refuse) throw Error('no gesture'); },
      },
    },
  });
  assert.equal(els['open-panel'].hidden, false);
  page.type('budget');
  refuse = true;
  await els['open-panel'].click();
  await settle();
  assert.match(els.message.textContent, /no gesture/);
  assert.deepEqual(session, {});
  refuse = false;
  await els['open-panel'].click();
  assert.deepEqual(session, { 'panelDraft:7': 'budget' });
  assert.deepEqual(opened, [{ windowId: 7 }, { windowId: 7 }]);
});
