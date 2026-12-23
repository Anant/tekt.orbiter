import test from 'node:test';
import assert from 'node:assert/strict';
import { nextTranscript, updateLog } from '../src/live-events.ts';

test('live text rejects stale sessions, reordered previews and updates after final', () => {
  const first = { session_id: 3, seq: 1, text: 'one', is_final: false, elapsed_ms: 500 };
  const final = { ...first, seq: 2, text: 'one two', is_final: true };
  assert.equal(nextTranscript(null, first, 3), first);
  assert.equal(nextTranscript(first, final, 4), first);
  assert.equal(nextTranscript(first, { ...first, seq: 0 }, 3), first);
  assert.equal(nextTranscript(first, final, 3), final);
  assert.equal(nextTranscript(final, { ...first, seq: 3 }, 3), final);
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
