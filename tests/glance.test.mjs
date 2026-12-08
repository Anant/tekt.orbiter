import assert from 'node:assert/strict';
import test from 'node:test';
import { advanceGlance, glanceAngle } from '../src/glance.mjs';

test('opening the panel changes the glance speed without jumping the head', () => {
  const phase = advanceGlance(0, 3, 0.9);
  const before = glanceAngle(phase, 0.22);
  const held = advanceGlance(phase, 0, 1.6);
  assert.equal(glanceAngle(held, 0.22), before);
  const moved = advanceGlance(held, 1 / 60, 1.6);
  assert.ok(Math.abs(glanceAngle(moved, 0.22) - before) < 0.03);
});
