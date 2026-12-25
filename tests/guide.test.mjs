import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { guideQuestion, routeCommand } from '../src/voice-routing.mjs';

// A Windows checkout can have CRLF line ends.
const source = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8').replaceAll('\r\n', '\n');

/** SSR in a child process, so vite's server cannot keep this one open. */
function rendered() {
  const script = `
    import { createServer } from 'vite';
    import React from 'react';
    import { renderToStaticMarkup as html } from 'react-dom/server';
    const server = await createServer({ configFile: false, logLevel: 'error', appType: 'custom', esbuild: { jsx: 'automatic' }, server: { middlewareMode: true, hmr: false, ws: false } });
    try {
      const { GuidePanel, GUIDE_IDLE } = await server.ssrLoadModule('/src/GuidePanel.tsx');
      const none = () => {};
      const panel = view => html(React.createElement(GuidePanel, { view: { ...GUIDE_IDLE, ...view }, change: none, ask: none, approve: none, cancel: none, show: none, hide: none }));
      const look = { id: 1, app: 'Notepad', disclosure: 'One picture goes to Example.' };
      const reply = { id: 1, text: ['Use <b>File</b>.'], cues: ['File', 'Save'], notes: ['Nothing was done.'], escape: true };
      console.log(JSON.stringify({
        ask: panel({}),
        approve: panel({ phase: 'approve', look }),
        up: panel({ phase: 'answer', look, reply }),
        down: panel({ phase: 'answer', look, reply, lowered: 'The window moved.' }),
      }));
    } finally { await server.close(); }`;
  const run = spawnSync(process.execPath, ['--input-type=module', '-e', script], { cwd: new URL('..', import.meta.url), encoding: 'utf8' });
  assert.equal(run.status, 0, run.stderr);
  return JSON.parse(run.stdout.trim().split('\n').at(-1));
}

test('Guide asks before it looks, and an answer never looks like an action', () => {
  const seen = rendered();
  assert.match(seen.ask, /never clicks, types or opens anything/);
  assert.match(seen.ask, /<button[^>]*disabled[^>]*>Ask Guide/);
  assert.match(seen.approve, /Let Guide look at Notepad\?.*One picture goes to Example\..*Cancel.*Take one picture/);
  assert.doesNotMatch(seen.approve, /Ask Guide/);
  assert.match(seen.up, /aria-current="step"[^>]*>File</);
  assert.match(seen.up, /Next step/);
  assert.match(seen.up, /Nothing was done\./);
  assert.match(seen.up, /&lt;b&gt;File/, 'the model\'s text is text, not markup');
  assert.match(seen.down, /The window moved\./);
  assert.doesNotMatch(seen.down, /Next step|Hide pointer|aria-current/);
});

test('whatever opens Guide leaves the question and nothing else', () => {
  const said = {
    'guide me how do I save': 'how do I save', 'Guide, where is File': 'where is File', 'guide me': '', 'please guide me.': '',
    'please guide me how do I save': 'how do I save', 'Orbiter, please guide me, how do I save?': 'how do I save?',
    'Hey Orbiter guide where is File': 'where is File',
  };
  for (const [words, question] of Object.entries(said)) {
    assert.equal(routeCommand(words).kind, 'guide', words);
    assert.equal(guideQuestion(words), question, words);
  }
  for (const words of ['guidelines for GTM', 'find chat', '']) assert.equal(guideQuestion(words), '', words);
});

test('the window calls only Guide commands that are registered, and none that act', () => {
  const panel = source('src/GuidePanel.tsx');
  const called = [...panel.matchAll(/invoke(?:<[^>]+>)?\('([^']+)'/g)].map(match => match[1]);
  assert.deepEqual([...new Set(called)].sort(), ['guide_hide', 'guide_look', 'guide_show', 'guide_start']);
  const registered = source('src-tauri/src/main.rs').match(/generate_handler!\[([^\]]+)\]/)[1];
  for (const command of called) assert.ok(registered.includes('voice_host::guide::' + command), command);
});

test('Guide is called a preview wherever it is named (#318)', () => {
  assert.match(source('src/VoiceDrawer.tsx'), /\(\['Guide','Drive'\] as const\)[^]*?\{tab\} Preview</);
  assert.match(source('src/settings/VoiceSection.tsx'), /label="Guide mode \(Preview\)"/);
  for (const file of ['src/VoiceDrawer.tsx', 'src/settings/VoiceSection.tsx', 'src/GuidePanel.tsx']) {
    assert.doesNotMatch(source(file), /Guide[^'"<]*\((Beta|Alpha)\)/i, file);
  }
});
