import test from 'node:test';
import assert from 'node:assert/strict';
import { inApp, skip } from './_app.mjs';

/** Runs in the page: the real App in a window the user has put somewhere, and what it asks of that window. */
function play() {
  const callbacks = new Map(), listeners = [], errors = [], moves = [];
  // `floating` in the address picks the closed robot; without it, the panel.
  const floating = location.hash === '#floating';
  const at = { x: 100, y: 100 }, size = floating ? { width: 318, height: 205 } : { width: 700, height: 600 };
  const up = { visible: true, focused: false, maximized: false };
  let next = 1, session = 0;
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const status = (phase, fields) => ({ consent: 'granted', microphone: true, listening: phase === 'listening', phase, error: null, session, ...fields });
  const area = { position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 } };
  const monitor = { name: 'test', scaleFactor: 1, ...area, workArea: area };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    'plugin:window|is_visible': () => up.visible,
    'plugin:window|is_minimized': () => false,
    'plugin:window|is_maximized': () => up.maximized,
    'plugin:window|is_focused': () => up.focused,
    'plugin:window|scale_factor': () => 1,
    'plugin:window|outer_position': () => ({ ...at }),
    'plugin:window|outer_size': () => ({ ...size }),
    'plugin:window|inner_size': () => ({ ...size }),
    'plugin:window|current_monitor': () => monitor,
    'plugin:window|primary_monitor': () => monitor,
    'plugin:window|available_monitors': () => [monitor],
    'plugin:window|cursor_position': () => ({ x: 500, y: 500 }),
    load_data: () => JSON.stringify({ items: [], settings: { microphoneConsent: 'granted', robot: true, floatingRobot: floating } }),
    capabilities: () => ({ os: 'windows', session: 'native', tray: true, shortcut: true }),
    voice_status: () => status(null),
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) {
      if (/^plugin:window\|(set_size|set_position|unmaximize|maximize|center)$/.test(command)) moves.push(command.slice(14));
      return answers[command]?.(args) ?? null;
    },
  };
  localStorage.setItem('orbiter.wizard.seen', 'true');

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + '. The page shows: ' + (document.body.innerText.slice(0, 600) || 'nothing') + '\nPage errors: ' + (errors.join('\n') || 'none'));
  };
  const phase = () => document.querySelector('.companion')?.dataset.voice;
  const focus = async focused => { up.focused = focused; emit(focused ? 'tauri://focus' : 'tauri://blur'); await wait(300); };
  const asked = () => moves.splice(0);

  window.addEventListener('load', async () => {
    const seen = {};
    try {
      await until('the companion', () => document.querySelector('.companion'));
      await until('the focus listener', () => listeners.some(l => l.event === 'tauri://focus'));
      await wait(800);

      // Mostly off the right edge, and maximised as far as the window system says: the two things a
      // rescue and a sizing pass would each put right.
      Object.assign(at, { x: 1880, y: 100 });
      up.maximized = true;
      asked();

      session = 1;
      emit('voice-status', status('listening'));
      await until('listening', () => phase() === 'listening');
      const row = await until('the voice row', () => document.querySelector('.voice-row')?.getBoundingClientRect());
      seen.rowInSight = row.top >= 0 && row.bottom <= size.height && row.height > 40;
      const pill = document.querySelector('nav.pill').getBoundingClientRect();
      seen.pillInSight = pill.top >= 0 && pill.bottom <= size.height;
      await wait(300);
      seen.started = asked();
      await focus(true);
      seen.focusTaken = asked();
      await focus(false);
      emit('voice-status', status('working'));
      await until('transcribing', () => phase() === 'transcribing');
      await wait(300);
      emit('voice-status', status(null, { last_stop: 'focus_moved', error: 'Focus moved, so the dictation was copied. Paste it with Ctrl+V.' }));
      await until('the message', () => document.body.innerText.includes('Paste it with Ctrl+V.'));
      await until('voice to be idle', () => phase() === 'idle');
      await wait(300);
      seen.ended = asked();

      // The same focus with the microphone off is the user coming back, and the rescue still works.
      await focus(true);
      seen.withoutVoice = asked().length > 0;
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

// The rail's place is kept from src-tauri/src/dock.rs, so the page has no rescue for it.
for (const [look, rescued, options] of [['the docked rail', false, {}], ['the closed robot', true, { hash: '#floating', size: '318,205' }]]) {
  test(`${look} is not moved or resized by the voice shortcut, whatever gets the focus`, { skip }, async t => {
    const seen = await inApp(t, play, options);
    assert.equal(seen.error, undefined);
    assert.deepEqual(seen, { rowInSight: true, pillInSight: true, started: [], focusTaken: [], ended: [], withoutVoice: rescued });
  });
}
