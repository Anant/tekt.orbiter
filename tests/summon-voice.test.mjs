import test from 'node:test';
import assert from 'node:assert/strict';
import { chrome, inApp } from './_app.mjs';

/** Runs in the page: the real App on a Tauri bridge with a window that can be hidden, shown and focused. */
function play() {
  const callbacks = new Map(), listeners = [], errors = [], opened = [];
  const shown = { visible: false, focused: false };
  let next = 1, session = 0, allOpen = null;
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const status = (phase, fields) => ({ consent: 'granted', microphone: true, listening: phase === 'listening', phase, error: null, session, ...fields });
  const monitor = { name: 'test', scaleFactor: 1, position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 }, workArea: { position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 } } };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    'plugin:window|is_visible': () => shown.visible,
    'plugin:window|is_minimized': () => false,
    'plugin:window|is_focused': () => shown.focused,
    'plugin:window|scale_factor': () => 1,
    'plugin:window|outer_position': () => ({ x: 100, y: 100 }),
    'plugin:window|outer_size': () => ({ width: 620, height: 540 }),
    'plugin:window|inner_size': () => ({ width: 620, height: 540 }),
    'plugin:window|current_monitor': () => monitor,
    'plugin:window|primary_monitor': () => monitor,
    'plugin:window|available_monitors': () => [monitor],
    load_data: () => JSON.stringify({ items: [{ id: 'a', type: 'chat', title: 'Robot camera', provider: 'claude', url: 'https://claude.ai/chat/a' }], settings: { microphoneConsent: 'granted' } }),
    capabilities: () => ({ os: 'linux', session: 'x11', tray: true, shortcut: true }),
    voice_status: () => status(null),
    open_url: args => { opened.push(args.url); },
    reveal_pill: () => { shown.visible = true; },
    hide_window: () => { shown.visible = shown.focused = false; },
    set_all_search_open: ({ open }) => { allOpen = open; },
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { return answers[command]?.(args) ?? null; },
  };

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + '. The page shows: ' + (document.body.innerText.slice(0, 600) || 'nothing') + '\nPage errors: ' + (errors.join('\n') || 'none'));
  };
  const drawer = () => document.querySelector('.voice-panel');
  const finding = () => !!document.querySelector('.list-panel .search-box');
  const hide = async () => { document.querySelector('.rail-hide').click(); await until('the window to hide', () => !shown.visible); };
  const summon = async () => { shown.visible = shown.focused = true; emit('open-launcher'); await wait(150); };
  /** From a hidden window: hold the chord, say something, and wait out everything that ends voice. */
  const speak = async heard => {
    session += 1;
    emit('voice-status', status('listening'));
    await until('the window to come up for the microphone', () => shown.visible);
    emit('voice-status', status('working'));
    heard?.();
    await wait(50);
    emit('voice-status', status(null, { last_stop: 'finished', transcript: 'new chat' }));
    await until('voice to be idle', () => document.querySelector('.rail-header').dataset.voice === 'idle' || !document.querySelector('.voice-row'));
    await wait(5_000);
    return shown.visible;
  };

  window.addEventListener('load', async () => {
    const seen = {};
    try {
      await until('the summon listener', () => listeners.some(l => l.event === 'open-launcher'));
      await until('the saved chats', () => document.querySelector('.rail-header'));
      await wait(500);

      seen.nothing = await speak();
      seen.launched = await speak(() => emit('voice-new-chat', { provider: 'claude', prompt: '' }));
      seen.opened = opened.length;
      seen.chooser = await speak(() => emit('voice-new-chat', { provider: null, prompt: '' }));
      seen.choices = !!document.querySelector('.launch-grid,.provider-grid') || /Where shall we begin/.test(document.body.innerText);
      seen.unfocused = !shown.focused;

      await summon();
      emit('voice-command', 'guide me');
      await until('the drawer', drawer);
      await wait(50);
      seen.idleCountsAsAll = allOpen;
      await hide();
      await summon();
      seen.idle = { drawer: !!drawer(), finding: finding(), allOpen };

      emit('drive:action', { id: 7, session_id: 1, step: 1, total: 2, countdown_ms: null, description: 'open "Notepad"', escape: true, risk: 'low', phase: 'pending' });
      const approve = () => [...document.querySelectorAll('.voice-panel button')].some(b => b.textContent.trim() === 'Approve');
      await until('the approval', approve);
      await hide();
      await summon();
      seen.drive = { approve: approve(), allOpen };
      emit('drive:action', { id: 7, session_id: 1, step: 2, total: 2, countdown_ms: null, description: 'open "Notepad"', escape: true, risk: 'low', phase: 'done' });
      await wait(100);
      await summon();
      seen.driveDone = { drawer: !!drawer(), finding: finding() };
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

// Skipping is for a developer without Chrome. On CI it would pass a platform nobody tested.
test('a view voice opened stays up, and a summon shows Find unless Drive is waiting', { skip: !chrome && !process.env.CI }, async t => {
  const result = await inApp(t, play);
  assert.equal(result.error, undefined);
  assert.deepEqual(result, {
    // Up only for the microphone: gone again with nothing to show, or once the chat is in the browser.
    nothing: false, launched: false, opened: 1,
    // The provider still has to be chosen.
    chooser: true, choices: true, unfocused: true,
    idleCountsAsAll: false,
    idle: { drawer: false, finding: true, allOpen: true },
    drive: { approve: true, allOpen: true },
    driveDone: { drawer: false, finding: true },
  });
});
