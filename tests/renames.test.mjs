import test from 'node:test';
import assert from 'node:assert/strict';
import { bodyOf, renameSummary } from '../browser-extension/renames.js';

test('a body that hits the deadline stays a timeout, and bad JSON stays an empty body', async () => {
  const timedOut = new Error('The operation was aborted due to timeout');
  timedOut.name = 'TimeoutError';
  await assert.rejects(bodyOf({ json: async () => { throw timedOut; } }), error => error.name === 'TimeoutError');
  assert.deepEqual(await bodyOf({ json: async () => { throw new SyntaxError('Unexpected token'); } }), {});
});

test('a queued rename is described as waiting, not as done', () => {
  assert.equal(renameSummary(0), '');
  assert.match(renameSummary(1), /1 rename is queued/);
  assert.match(renameSummary(1), /Nothing has been renamed yet/);
  assert.match(renameSummary(3), /3 renames are queued/);
  assert.doesNotMatch(renameSummary(3), /applied/);
});
