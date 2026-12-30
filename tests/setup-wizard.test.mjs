import test from 'node:test';
import assert from 'node:assert/strict';
import { chrome, inApp } from './_app.mjs';

/** Runs in the page and again in a frame: the companion and the Settings window of one app, on a
 *  Tauri bridge whose database is this page's `disk`. */
function play() {
  const settings = window !== window.top;
  const callbacks = new Map(), listeners = [];
  let next = 1;
  if (!settings) Object.assign(window, { disk: { dismissed: false, plugged: [{ id: 'usb', name: 'USB microphone', is_default: false }] }, calls: [], saves: [], windows: new Map(), errors: [] });
  const { disk, calls, saves, windows, errors } = window.top;
  windows.set(settings ? 'settings' : 'main', (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload })));
  const emit = (event, payload) => windows.forEach(send => send(event, payload));
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  const monitor = { name: 'test', scaleFactor: 1, position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 }, workArea: { position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 } } };
  const voice = { enabled: false, consent: null, dictation: false, guide: false, guide_excluded: [], microphone: null, stt: { engine: 'none', openrouter_model: 'openai/gpt-transcribe', local_model: 'moonshine-tiny-en', language: 'en', confirmed_recipient: null } };
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    'plugin:window|is_visible': () => true,
    'plugin:window|is_minimized': () => false,
    'plugin:window|is_focused': () => true,
    'plugin:window|scale_factor': () => 1,
    'plugin:window|outer_position': () => ({ x: 100, y: 100 }),
    'plugin:window|outer_size': () => ({ width: 620, height: 540 }),
    'plugin:window|inner_size': () => ({ width: 620, height: 540 }),
    'plugin:window|current_monitor': () => monitor,
    'plugin:window|primary_monitor': () => monitor,
    'plugin:window|available_monitors': () => [monitor],
    load_data: () => JSON.stringify({ items: [], settings: {} }),
    capabilities: () => ({ os: 'linux', session: 'x11', tray: true, shortcut: true }),
    voice_status: () => ({ consent: 'unset', microphone: false, listening: false, phase: null, error: null, session: null }),
    settings_snapshot: () => ({ voice, models: { intent: null, guide: null }, lines: [], catalog: { models: [] }, keys: {}, setup_dismissed: disk.dismissed }),
    setup_dismiss: () => { disk.dismissed = true; emit('settings-refreshed'); },
    microphones: () => disk.plugged,
    routines_load: () => ({ version: 1, prompts: [], routines: [] }),
    routines_path: () => '',
    voice_settings_save: ({ settings }) => { saves.push(settings); return Object.assign(voice, settings); },
    disclosure_lines: () => [],
  };
  const label = settings ? 'settings' : 'main';
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { label, windowLabel: label } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { calls.push(command); return answers[command]?.(args) ?? null; },
  };
  if (settings) return;

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + '. Settings shows: ' + (frame?.contentDocument?.body?.innerText.slice(0, 600) || 'nothing') + '\nPage errors: ' + (errors.join('\n') || 'none'));
  };
  let frame;
  const button = text => [...frame.contentDocument.querySelectorAll('button')].find(b => b.textContent.trim().startsWith(text));
  const press = async text => { (await until('the button ' + text, () => button(text))).click(); await wait(60); };
  const page = () => frame.contentDocument.querySelector('nav [aria-current=page]')?.firstChild.textContent;
  /** A new webview, as after a restart. */
  const start = async () => {
    frame?.remove();
    windows.delete('settings');
    frame = Object.assign(document.createElement('iframe'), { src: location.href, width: 900, height: 700 });
    document.body.append(frame);
    await until('Settings', page);
    await wait(300);
  };
  const close = async () => { emit('settings-hidden'); await wait(200); };
  /** One fresh profile: do something in setup, close Settings and open it again, then restart
   *  with only what the database kept. */
  const profile = async act => {
    localStorage.clear();
    disk.dismissed = false;
    await start();
    const seen = { first: page() };
    await act();
    seen.left = page();
    await close();
    seen.reopened = page();
    localStorage.clear();
    await start();
    seen.restarted = page();
    seen.count = /of 4/.test(frame.contentDocument.querySelector('nav').innerText);
    await press('Setup Wizard');
    seen.wizard = !!frame.contentDocument.querySelector('.wizard');
    return seen;
  };

  window.addEventListener('load', async () => {
    const seen = {};
    try {
      await until('the companion', () => document.querySelector('.rail-header'));
      seen.skipped = await profile(async () => { for (let i = 0; i < 4; i++) await press('Skip for now'); });
      seen.finished = await profile(async () => { for (let i = 0; i < 3; i++) await press('Continue'); await press('Finish'); });
      seen.oneSkip = await profile(() => press('Skip for now'));
      seen.otherPage = await profile(() => press('Updates'));
      seen.closed = await profile(() => {});
      const microphone = /microphones|voice_ptt|consent|voice_settings_save|voice_send/;
      seen.setupCalls = [...new Set(calls)].filter(name => microphone.test(name) && name !== 'microphones');
      seen.dialogAtLaunch = !!document.querySelector('.voice-consent');

      await press('AI & Voice');
      const picker = () => frame.contentDocument.querySelector('[aria-label="Microphone input"]');
      const rows = () => [...picker().nextElementSibling.children].map(row => row.textContent);
      await until('the microphones', () => picker() && rows().length === 2);
      seen.picker = { shown: picker().textContent, rows: rows() };
      frame.contentDocument.querySelector('[data-value=usb]').click();
      await until('the pick', () => picker().textContent === 'USB microphone');
      frame.contentDocument.querySelector('[aria-label=Dictation]').click();
      await until('the second save', () => saves.length === 2);
      seen.sent = saves.map(({ microphone }) => microphone ?? null);
      disk.plugged = [];
      frame.contentWindow.dispatchEvent(new Event('focus'));
      seen.unplugged = (await until('the missing microphone', () => frame.contentDocument.querySelector('.vm-picker [role=status]'))).textContent;
      emit('settings-hidden');
      emit('voice-status', { consent: 'unset', microphone: false, listening: false, phase: null, session: null, error: 'Orbiter needs your consent before it uses the microphone. The microphone stays off until you allow it.' });
      await wait(300);
      seen.dialogAtFirstPress = !!document.querySelector('.voice-consent');
      seen.shownForIt = calls.includes('reveal_pill');
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

const options = { skip: !chrome && !process.env.CI };

test('setup that was skipped, finished or left stays away until it is asked for', options, async t => {
  const result = await inApp(t, play);
  assert.equal(result.error, undefined);
  const stays = { first: 'Setup Wizard', reopened: 'AI & Voice', restarted: 'AI & Voice', count: false, wizard: true };
  assert.deepEqual(result.skipped, { ...stays, left: 'AI & Voice' });
  assert.deepEqual(result.finished, { ...stays, left: 'AI & Voice' });
  assert.deepEqual(result.oneSkip, { ...stays, left: 'Setup Wizard' });
  assert.deepEqual(result.otherPage, { ...stays, left: 'Updates' });
  assert.deepEqual(result.closed, { ...stays, left: 'Setup Wizard' });
  // Nothing in launch or setup asks for the microphone. The first press does.
  assert.deepEqual(result.setupCalls, []);
  assert.equal(result.dialogAtLaunch, false);
  assert.equal(result.dialogAtFirstPress, true);
  assert.equal(result.shownForIt, true);
  assert.deepEqual(result.picker, { shown: 'System default', rows: ['System default', 'USB microphone'] });
  // Only the pick sends a microphone. Another change must not put back one this window last saw.
  assert.deepEqual(result.sent, [{ id: 'usb', name: 'USB microphone' }, null]);
  assert.match(result.unplugged, /^USB microphone is not connected\. Orbiter uses the system default/);
});
