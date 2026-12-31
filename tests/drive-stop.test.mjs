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
const REPORT = 'Drive stopped. Stopped by you. Steps that ran: open "Notepad". They were not undone.';

/** Runs in the page: the real App on a Tauri bridge that only plays the Drive and Guide workers. */
function drive(report) {
  const callbacks = new Map(), listeners = [];
  let next = 1, worker = null, entry = null, looks = 0, looking = null;
  const calls = [], errors = [], shown = [];
  window.addEventListener('error', event => errors.push(String(event.error?.stack ?? event.message)));
  window.addEventListener('unhandledrejection', event => errors.push(String(event.reason?.stack ?? event.reason)));
  const emit = (event, payload) => listeners.filter(l => l.event === event).forEach(l => callbacks.get(l.handler)({ event, id: 0, payload }));
  const row = fields => emit('drive:action', entry = { id: 7, session_id: 1, step: 2, total: 0, countdown_ms: null, description: 'type "milk"', escape: true, ...fields });
  const answers = {
    'plugin:event|listen': ({ event, handler }) => listeners.push({ event, handler }),
    drive_start: () => new Promise((_, reject) => { worker = reject; row({ phase: 'pending' }); }),
    guide_look: ({ request }) => ({ id: ++looks, app: 'Notepad', disclosure: 'One picture goes to Example for: ' + request }),
    guide_start: ({ id }) => new Promise((done, reject) => {
      looking = { answer: () => done({ id, text: ['Use the File menu.'], cues: ['File menu', 'Save as'], notes: ['Guide only points and explains.'], escape: true }), reject };
    }),
    guide_hide: () => { if (looking) looking.reject('Guide mode was cancelled.'); else emit('guide:pointer', { id: looks, why: 'The pointer is hidden.' }); looking = null; return null; },
    // Nothing is saved here, so Rust leaves "open Gmail in Chrome" to the open Drive panel.
    voice_run: () => true,
    guide_show: ({ cue }) => { shown.push(cue); return null; },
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
    for (const end = Date.now() + 15_000; Date.now() < end; await wait(25)) { const found = find(); if (found) return found; }
    throw new Error('never saw ' + what + '. The page shows: ' + (document.body.innerText.slice(0, 600) || 'nothing') + '\nPage errors: ' + (errors.join('\n') || 'none'));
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

      // A routine step counts down with Cancel and Now. A risky one says why and has no countdown.
      await say('drive open Notepad and type milk');
      button('Start Drive').click();
      await until('the pending step', () => button('Approve'));
      row({ id: 8, phase: 'pending', countdown_ms: 3000 });
      await until('the countdown', () => button('Now'));
      const choices = () => [...drawer().querySelectorAll('.drive-log button')].map(b => b.textContent);
      seen.countdown = { bar: !!drawer().querySelector('.drive-countdown'), choices: choices(), stops: text('.drive-log > small') };
      row({ id: 9, phase: 'pending', risk: 'This may send something.' });
      await until('the risk', () => text('.drive-risk'));
      seen.risky = { bar: !!drawer().querySelector('.drive-countdown'), choices: choices(), risk: text('.drive-risk') };
      // A paste is safe to answer with Enter, even with the keyboard left on the last step's Approve.
      const first = () => ({ focus: document.activeElement?.textContent, lit: [...drawer().querySelectorAll('.drive-log button')].filter(b => getComputedStyle(b).fontWeight === '700').map(b => b.textContent) });
      button('Approve').focus();
      seen.riskyFirst = first();
      row({ id: 10, phase: 'pending', paste: true, risk: 'This may paste.' });
      await until('the paste', () => text('.drive-risk') === 'This may paste.');
      await wait(50);
      seen.paste = { bar: !!drawer().querySelector('.drive-countdown'), choices: choices(), ...first() };
      const cancelled = calls.filter(c => c === 'plugin:drive|drive_cancel').length;
      document.activeElement.click();
      seen.paste.cancels = calls.filter(c => c === 'plugin:drive|drive_cancel').length - cancelled;
      button('Stop', drawer().querySelector('.panel-footer')).click();
      await until('the report after the countdown', () => text('[role=alert]') === report);

      // Spoken: Rust starts Drive itself, so nothing here presses the button or calls drive_start.
      const started = calls.filter(c => c === 'drive_start').length;
      const spoken = seen.spoken = {};
      emit('drive:asked', 'open Blender and add a cube');
      await until('the spoken request', () => text('.spoken') === 'open Blender and add a cube');
      spoken.stop = !!await until('a Drive to stop', () => button('Stop Drive'));
      emit('drive:ended', { ok: false, message: 'Choose a Guide & Drive model in Settings first.' });
      spoken.refused = await until('why it did not run', () => text('[role=alert]'));
      spoken.again = drawer().querySelector('#drive-request').value;
      emit('drive:asked', 'switch to Slack');
      await until('the next request', () => text('.spoken') === 'switch to Slack' && button('Stop Drive'));
      spoken.cleared = !text('[role=alert]');
      emit('drive:ended', { ok: true, message: 'Drive finished.' });
      spoken.report = await until('the report', () => text('.drive-report[role=status]'));
      spoken.button = !!button('Start Drive');
      spoken.called = calls.filter(c => c === 'drive_start').length - started;

      button('Stop', drawer().querySelector('.panel-footer')).click();
      await until('an idle Stop to close the drawer', () => !drawer());
      await say('drive open Notepad and type milk');
      button('Start Drive').click();
      await until('the pending step', () => button('Approve'));
      const before = stops();
      button('← Back to Orbiter').click();
      await until('Back to close the drawer', () => !drawer());
      seen.back = { stopped: stops() > before };

      const asked = name => calls.filter(c => c === name).length;
      const guide = seen.guide = {};
      await say('guide me how do I save');
      guide.question = drawer().querySelector('#guide-request').value;
      button('Ask Guide').click();
      await until('the approval', () => button('Take one picture'));
      guide.approval = text('.guide-approve');
      guide.startedUnasked = asked('guide_start');
      button('Cancel').click();
      await until('the question again', () => button('Ask Guide'));
      button('Ask Guide').click();
      (await until('the approval', () => button('Take one picture'))).click();
      (await until('a turn to stop', () => button('Stop Guide'))).click();
      guide.stopped = await until('the last word of a stopped turn', () => text('[role=alert]'));
      button('Ask Guide').click();
      (await until('the approval', () => button('Take one picture'))).click();
      await until('the turn', () => button('Stop Guide'));
      looking.answer(); looking = null;
      (await until('the first step', () => button('Next step'))).click();
      await until('the second step', () => text('[aria-current]') === 'Save as');
      guide.shown = shown.slice();
      guide.next = !!button('Next step');
      button('Hide pointer').click();
      guide.lowered = await until('the pointer to come down', () => text('.guide-answer').includes('The pointer is hidden.'));
      guide.answer = text('.guide-answer [role=status]');

      // The native event is heard by a listener installed on the first render.
      const point = async () => {
        button('Ask Guide').click();
        (await until('the approval', () => button('Take one picture'))).click();
        await until('the turn', () => button('Stop Guide'));
        looking.answer(); looking = null;
        await until('the pointer', () => button('Hide pointer'));
      };
      await say('please guide me how do I save');
      guide.polite = drawer().querySelector('#guide-request').value;
      await point();
      const hidden = asked('guide_hide');
      emit('voice-find', { query: 'budget', provider: null, scope: 'all', prompt: '', ids: [] });
      await until('the results to replace Guide', () => !drawer());
      guide.find = asked('guide_hide') - hidden;

      // Typed from Find, with no speech and no microphone consent.
      const search = await until('the search box', () => document.querySelector('.find-row textarea'));
      guide.searched = search.value;
      (await until('nothing saved', () => button('Do it in Chrome', document))).click();
      (await until('the Guide tab', () => button('Guide Preview'))).click();
      const box = await until('the question box', () => document.querySelector('#guide-request'));
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(box, 'where is File');
      box.dispatchEvent(new Event('input', { bubbles: true }));
      await until('the typed question', () => !button('Ask Guide').disabled);
      await point();
      guide.typed = text('.guide-answer [role=status]');
      guide.microphone = calls.filter(c => ['voice_ptt', 'set_microphone_consent', 'voice_consent_set'].includes(c));
      guide.drove = asked('drive_start') - 5;
    } catch (error) { seen.error = String(error?.stack ?? error); }
    await fetch('/seen', { method: 'POST', body: JSON.stringify(seen) });
  });
}

// Skipping is for a developer without Chrome. On CI it would pass a platform nobody tested.
test('Stop keeps the drawer until Drive says what ran, "open Chrome" is Drive\'s, and Guide asks before it looks', { skip: !chrome && !env.CI }, async t => {
  assert.ok(chrome, 'Google Chrome is not where this test looks for it on ' + platform);
  const { build, preview } = await import('vite');
  const temp = mkdtempSync(join(tmpdir(), 'drive-stop-'));
  let report, page;
  const seen = new Promise(done => { report = done; });
  // A build, because the dev server prepares dependencies while the page runs, and a lazy import that
  // fails there takes the whole App with it. No robot either: it needs WebGL and has no part in this.
  const config = {
    configFile: false, logLevel: 'error', esbuild: { jsx: 'automatic' },
    build: { outDir: join(temp, 'app'), emptyOutDir: true },
    preview: { host: '127.0.0.1' },
    plugins: [{
      name: 'drive-stop',
      load: id => /\/src\/Robot\.tsx$/.test(id) ? 'export default () => null;' : null,
      configurePreviewServer: ({ middlewares }) => { middlewares.use('/seen', (request, response) => {
        let body = '';
        request.on('data', part => { body += part; });
        request.on('end', () => { response.end(); report(JSON.parse(body)); });
      }); },
      transformIndexHtml: () => [{ tag: 'script', injectTo: 'head-prepend', children: `(${drive})(${JSON.stringify(REPORT)})` }],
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
      '--use-mock-keychain', '--password-store=basic', '--user-data-dir=' + join(temp, 'profile'), '--window-size=800,800', server.resolvedUrls.local[0]], { stdio: 'ignore' });
    page.once('error', fail);
    setTimeout(fail, 90_000, new Error('the page never reported')).unref();
  });
  const result = await Promise.race([seen, failed]);
  assert.equal(result.error, undefined);
  assert.deepEqual(result, {
    'open Chrome': { start: true, provider: false },
    'open Claude in Chrome': { start: false, provider: true },
    'open Gmail in Chrome': { start: true, provider: false },
    footer: { stopped: 1, again: true },
    row: { stopped: 1, again: true },
    escape: { stopped: 1, again: true },
    countdown: {
      bar: true,
      choices: ['Cancel', 'Now'],
      stops: 'Runs when the bar ends. Any key, or a click outside Orbiter, stops Drive. Esc twice to stop',
    },
    risky: { bar: false, choices: ['Cancel', 'Deny', 'Approve'], risk: 'This may send something.' },
    riskyFirst: { focus: 'Approve', lit: ['Approve'] },
    paste: { bar: false, choices: ['Cancel', 'Deny', 'Approve'], focus: 'Cancel', lit: ['Cancel'], cancels: 1 },
    back: { stopped: true },
    spoken: {
      stop: true,
      refused: 'Choose a Guide & Drive model in Settings first.',
      again: 'open Blender and add a cube',
      cleared: true,
      report: 'Drive finished.',
      button: true,
      called: 0,
    },
    guide: {
      question: 'how do I save',
      approval: 'Let Guide look at Notepad?One picture goes to Example for: how do I saveCancelTake one picture',
      startedUnasked: 0,
      stopped: 'Guide mode was cancelled.',
      shown: [1],
      next: false,
      lowered: true,
      answer: 'Use the File menu.',
      polite: 'how do I save',
      find: 1,
      searched: 'budget',
      typed: 'Use the File menu.',
      microphone: [],
      drove: 0,
    },
  });
});
