import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const chrome = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser']
  .find(name => !spawnSync('which', [name]).status);
const REPORT = 'Drive stopped. Stopped by you. Steps that ran: open "Notepad". They were not undone.';

/** Runs in the page: the real App on a Tauri bridge that only plays the Drive worker. */
function drive(report) {
  const callbacks = new Map(), listeners = [];
  let next = 1, worker = null, entry = null;
  const calls = [];
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const row = fields => emit('drive:action', entry = { id: 7, session_id: 1, step: 2, total: 0, countdown_ms: null, description: 'type "milk"', escape: true, ...fields });
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    drive_start: () => new Promise((_, reject) => { worker = reject; row({ phase: 'pending' }); }),
    voice_stop: () => {
      if (!worker) return null;
      row({ ...entry, phase: 'stopped' });
      setTimeout(worker, 60, report);
      worker = null;
      return null;
    },
  };
  window.isTauri = true;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(callback) { callbacks.set(next, callback); return next++; },
    unregisterCallback(id) { callbacks.delete(id); },
    convertFileSrc: path => path,
    async invoke(command, args) { calls.push(command); return answers[command]?.(args) ?? null; },
  };

  const wait = ms => new Promise(done => setTimeout(done, ms));
  const until = async (what, find) => {
    for (let i = 0; i < 200; i++, await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + ': ' + document.body.innerText.slice(0, 600));
  };
  const drawer = () => document.querySelector('.voice-panel');
  const button = (name, root = drawer()) => [...root?.querySelectorAll('button') ?? []].find(b => b.textContent.trim() === name);
  const text = selector => drawer()?.querySelector(selector)?.textContent ?? '';
  const say = async words => { emit('voice-command', words); await until('the drawer', () => text('.spoken') === words); await wait(50); };
  const stops = () => calls.filter(c => c === 'voice_stop').length;

  window.addEventListener('load', async () => {
    const seen = {};
    try {
      await until('the voice listener', () => listeners.some(l => l.event === 'voice-command'));
      const offers = () => ({ start: !!button('Start Drive'), provider: /provider/i.test(text('.panel-body')) });
      for (const words of ['open Chrome', 'open Claude in Chrome', 'open Gmail in Chrome']) { await say(words); seen[words] = offers(); }

      for (const from of ['footer', 'row', 'escape']) {
        await say('drive open Notepad and type milk');
        button('Start Drive').click();
        await until('the pending step', () => button('Approve'));
        const before = stops();
        if (from === 'footer') button('Stop', drawer().querySelector('.panel-footer')).click();
        else if (from === 'row') button('Stop', document.querySelector('.voice-row')).click();
        else for (let i = 0; i < 2; i++) for (const type of ['keydown', 'keyup']) window.dispatchEvent(new KeyboardEvent(type, { key: 'Escape' }));
        await until('the report after ' + from, () => text('[role=alert]') === report);
        seen[from] = { stopped: stops() - before, again: !!button('Start Drive') };
      }

      button('Stop', drawer().querySelector('.panel-footer')).click();
      await until('an idle Stop to close the drawer', () => !drawer());
      await say('drive open Notepad and type milk');
      button('Start Drive').click();
      await until('the pending step', () => button('Approve'));
      const before = stops();
      button('← Back to Orbiter').click();
      await until('Back to close the drawer', () => !drawer());
      seen.back = { stopped: stops() > before };
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

test('Stop keeps the drawer until Drive says what ran, and "open Chrome" is Drive\'s', { skip: !chrome }, async t => {
  const { createServer } = await import('vite');
  let report;
  const seen = new Promise(done => { report = done; });
  const server = await createServer({
    configFile: false, logLevel: 'error', server: { port: 0, host: '127.0.0.1', hmr: false, watch: null },
    esbuild: { jsx: 'automatic' },
    plugins: [{
      name: 'drive-stop',
      configureServer: ({ middlewares }) => { middlewares.use('/seen', (request, response) => {
        let body = '';
        request.on('data', part => { body += part; });
        request.on('end', () => { response.end(); report(JSON.parse(body)); });
      }); },
      transformIndexHtml: () => [{ tag: 'script', injectTo: 'head-prepend', children: `(${drive})(${JSON.stringify(REPORT)})` }],
    }],
  });
  t.after(() => server.close());
  await server.listen();
  const page = spawn(chrome, ['--headless', '--no-sandbox', '--disable-gpu', '--disable-dev-shm-usage', '--no-first-run', '--no-proxy-server',
    '--user-data-dir=' + mkdtempSync(join(tmpdir(), 'drive-stop-')), '--window-size=800,800', server.resolvedUrls.local[0]], { stdio: 'ignore' });
  t.after(() => page.kill());
  const result = await Promise.race([seen, new Promise((_, fail) => setTimeout(fail, 90_000, new Error('the page never reported')).unref())]);
  assert.equal(result.error, undefined);
  assert.deepEqual(result, {
    'open Chrome': { start: true, provider: false },
    'open Claude in Chrome': { start: false, provider: true },
    'open Gmail in Chrome': { start: true, provider: false },
    footer: { stopped: 1, again: true },
    row: { stopped: 1, again: true },
    escape: { stopped: 1, again: true },
    back: { stopped: true },
  });
});
