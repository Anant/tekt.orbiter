import assert from 'node:assert/strict';
import test from 'node:test';
import { advanceGlance, chestLamp, glanceAngle, robotPose } from '../src/glance.mjs';

test('opening the panel changes the glance speed without jumping the head', () => {
  const phase = advanceGlance(0, 3, 0.9);
  const before = glanceAngle(phase, 0.22);
  const held = advanceGlance(phase, 0, 1.6);
  assert.equal(glanceAngle(held, 0.22), before);
  const moved = advanceGlance(held, 1 / 60, 1.6);
  assert.ok(Math.abs(glanceAngle(moved, 0.22) - before) < 0.03);
});

test('reduced motion holds one pose with the head still', () => {
  for (const t of [0, 0.4, 1.7, 10, 100]) {
    const pose = robotPose(t * 2, t, true);
    assert.equal(pose.body, -0.15);
    assert.equal(pose.head, 0);
  }
});

test('the idle sway stays a small orbit around the rest pose', () => {
  for (let i = 0; i < 64; i++) {
    const pose = robotPose(i / 10, i / 10, false);
    assert.ok(pose.body > -0.26 && pose.body < -0.04, pose.body);
    assert.ok(Math.abs(pose.head) <= 0.22 + 1e-9);
  }
  assert.deepEqual(robotPose(0, 0, false), robotPose(0, 0, true));
});

test('the open panel brightens the chest lamp and does not pulse', () => {
  const idle = chestLamp(false);
  const open = chestLamp(true);
  assert.ok(open.emissive > idle.emissive);
  assert.ok(open.light > idle.light);
  assert.deepEqual(chestLamp(true), open);
  assert.deepEqual(chestLamp(false), idle);
});
