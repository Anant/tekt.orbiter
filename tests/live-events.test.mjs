import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';
import { livePartialText, nextTranscript, updateLog, voiceBarLine } from '../src/live-events.ts';

test('live text rejects stale sessions, reordered previews and updates after final', () => {
  const first = { session_id: 3, seq: 1, text: 'one', is_final: false, elapsed_ms: 500 };
  const final = { ...first, seq: 2, text: 'one two', is_final: true };
  assert.equal(nextTranscript(null, first, 3), first);
  assert.equal(nextTranscript(first, final, 4), first);
  assert.equal(nextTranscript(first, { ...first, seq: 0 }, 3), first);
  assert.equal(nextTranscript(first, final, 3), final);
  assert.equal(nextTranscript(final, { ...first, seq: 3 }, 3), final);
});

test('a partial that arrives before the session is named is kept', () => {
  const first = { session_id: 4, seq: 1, text: 'find the robot', is_final: false, elapsed_ms: 420 };
  assert.equal(nextTranscript(null, first, null), first);
  const previous = { session_id: 3, seq: 2, text: 'old', is_final: true, elapsed_ms: 900 };
  assert.equal(nextTranscript(previous, first, null), first);
  assert.equal(livePartialText(first, 'arming', 3, 3), 'find the robot');
  assert.equal(livePartialText(first, 'listening', 4, 3), 'find the robot');
  assert.equal(livePartialText(first, 'listening', 5, 3), '');
  assert.equal(livePartialText(first, 'ready', 4, 4), '');
});

test('the Voice bar keeps the full live line, even when the Guide drawer is open', () => {
  const words = 'find the saved conversation about the docked rail and open it in Claude';
  assert.equal(voiceBarLine({ phase: 'listening', liveText: words, drawerMode: true, drawerStatus: 'Guide Preview', line: 'Listening · release to send' }), words);
  assert.equal(voiceBarLine({ phase: 'transcribing', liveText: words, line: 'Transcribing…' }), words);
  assert.equal(voiceBarLine({ phase: 'listening', liveText: '', line: 'Listening · release to send' }), 'Listening · release to send');
  assert.equal(voiceBarLine({ phase: 'transcribing', liveText: '', line: 'Transcribing…' }), 'Transcribing…');
  assert.equal(voiceBarLine({ phase: 'listening', liveText: '', drawerMode: true, drawerStatus: 'Guide Preview', line: 'Listening · release to send' }), 'Listening · release to send');
  assert.equal(voiceBarLine({ phase: 'transcribing', liveText: '', drawerMode: true, drawerStatus: 'Guide Preview', line: 'Transcribing…' }), 'Transcribing…');
  assert.equal(voiceBarLine({ phase: 'idle', drawerMode: true, drawerStatus: 'Guide Preview' }), 'Guide Preview');
  const chrome = readSource(new URL('../src/VoiceChrome.tsx', import.meta.url));
  const app = readSource(new URL('../src/App.tsx', import.meta.url));
  assert.equal(chrome.includes('previewWords.length > 86'), false);
  assert.match(app, /voiceBarLine\(\{phase:voice\.view\.phase,liveText:voice\.liveText/);
  assert.match(app, /rowHeight=capturing\|\|drawer\.clarify\?52/);
  assert.match(readSource(new URL('../src/voice-ui.css', import.meta.url)), /white-space: pre-wrap/);
  const main = readSource(new URL('../src-tauri/src/main.rs', import.meta.url));
  assert.equal(main.match(/set_always_on_top\(/g).length, 1);
  assert.match(main, /#\[cfg\(windows\)\]\s*return quiet\(window\)\?\.set_topmost\(on\);/);
});

test('Drive updates the current step, ignores late replies and resets session history', () => {
  const entry = { id: 1, session_id: 7, phase: 'pending' };
  const done = { ...entry, phase: 'done' };
  assert.deepEqual(updateLog([done], entry), [done]);
  const second = { ...entry, id: 2 };
  const log = updateLog(updateLog([entry], done), second);
  assert.deepEqual(log, [done, second]);
  assert.equal(updateLog(log, done), log);
  assert.equal(updateLog(log, { ...entry, id: 3, session_id: 8 }).length, 1);
});

test('a finished planning row leaves no trace once the step it chose appears', () => {
  const row = (id, phase) => ({ id, session_id: 7, phase });
  let log = [];
  for (const entry of [row(1, 'pending'), row(1, 'done'), row(2, 'planning'), row(3, 'pending'), row(3, 'executing'), row(3, 'done'), row(4, 'planning')])
    log = updateLog(log, entry);
  assert.deepEqual(log, [row(1, 'done'), row(3, 'done'), row(4, 'planning')]);
  assert.deepEqual(updateLog(log, row(4, 'stopped')).at(-1), row(4, 'stopped'));
});
