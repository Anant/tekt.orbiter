import test from 'node:test';
import assert from 'node:assert/strict';
import { renameSummary } from '../browser-extension/renames.js';

test('a queued rename is described as waiting, not as done', () => {
  assert.equal(renameSummary(0), '');
  assert.match(renameSummary(1), /1 rename is queued/);
  assert.match(renameSummary(1), /Nothing has been renamed yet/);
  assert.match(renameSummary(3), /3 renames are queued/);
  assert.doesNotMatch(renameSummary(3), /applied/);
});
