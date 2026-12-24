import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const { env, platform } = process;
const chrome = platform === 'win32'
  ? [env.ProgramFiles, env['ProgramFiles(x86)'], env.LOCALAPPDATA].filter(Boolean)
    .map(root => join(root, 'Google', 'Chrome', 'Application', 'chrome.exe')).find(existsSync)
  : platform === 'darwin'
    ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'].find(existsSync)
    : ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser'].find(name => spawnSync('which', [name]).status === 0);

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
test('a view voice opened stays up, and a summon shows Find unless Drive is waiting', { skip: !chrome && !env.CI }, async t => {
  assert.ok(chrome, 'Google Chrome is not where this test looks for it on ' + platform);
  const { build, preview } = await import('vite');
  const temp = mkdtempSync(join(tmpdir(), 'summon-voice-'));
  let report, page;
  const seen = new Promise(done => { report = done; });
  const config = {
    configFile: false, logLevel: 'error', esbuild: { jsx: 'automatic' },
    build: { outDir: join(temp, 'app'), emptyOutDir: true },
    preview: { host: '127.0.0.1' },
    plugins: [{
      name: 'summon-voice',
      load: id => /\/src\/Robot\.tsx$/.test(id) ? 'export default () => null;' : null,
      configurePreviewServer: ({ middlewares }) => { middlewares.use('/seen', (request, response) => {
        let body = '';
        request.on('data', part => { body += part; });
        request.on('end', () => { response.end(); report(JSON.parse(body)); });
      }); },
      transformIndexHtml: () => [{ tag: 'script', injectTo: 'head-prepend', children: `(${play})()` }],
    }],
  };
  await build(config);
  const server = await preview(config);
  t.after(async () => {
    if (page?.pid && page.exitCode === null) { page.kill(); await new Promise(done => page.once('exit', done)); }
    await server.close();
    // Chrome's helpers can hold the profile open for a moment after it exits.
    try { rmSync(temp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch { /* the system clears its temp folder */ }
  });
  const failed = new Promise((_, fail) => {
    page = spawn(chrome, ['--headless', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-first-run', '--no-proxy-server',
      '--use-mock-keychain', '--password-store=basic', '--user-data-dir=' + join(temp, 'profile'), '--window-size=620,540', server.resolvedUrls.local[0]], { stdio: 'ignore' });
    page.once('error', fail);
    setTimeout(fail, 90_000, new Error('the page never reported')).unref();
  });
  const result = await Promise.race([seen, failed]);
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
