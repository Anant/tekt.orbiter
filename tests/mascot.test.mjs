import assert from 'node:assert/strict';
import test from 'node:test';
import * as THREE from 'three';
import { buildMascot } from '../src/mascot.mjs';

function partsOf(robot) {
  const parts = [];
  robot.traverse(object => { if (object.userData.part) parts.push(object.userData.part); });
  return parts;
}

test('the mascot keeps the parts that have to read at a tiny stage', () => {
  const { robot } = buildMascot(THREE);
  const parts = partsOf(robot);
  for (const part of ['body', 'chest-lamp', 'wheel', 'wheel-ring', 'lens', 'dome', 'hand']) {
    assert.ok(parts.includes(part), part);
  }
  assert.equal(parts.filter(part => part === 'lens').length, 5);
  assert.equal(parts.filter(part => part === 'wheel').length, 2);
  assert.equal(parts.filter(part => part === 'hand').length, 2);
});

test('the silhouette stays squat enough to read inside the stage', () => {
  const { robot } = buildMascot(THREE);
  robot.updateMatrixWorld(true);
  const size = new THREE.Box3().setFromObject(robot).getSize(new THREE.Vector3());
  assert.ok(size.y > size.x * 0.85 && size.y < size.x * 1.45, `${size.x.toFixed(2)} x ${size.y.toFixed(2)}`);
});

test('the mesh stays a small constant draw', () => {
  const { robot } = buildMascot(THREE);
  let triangles = 0;
  robot.traverse(object => {
    if (!object.isMesh) return;
    const geometry = object.geometry;
    triangles += geometry.index ? geometry.index.count / 3 : geometry.attributes.position.count / 3;
  });
  assert.ok(triangles < 20000, triangles);
});

test('shared geometries survive the unmount dispose', () => {
  const { robot, materials } = buildMascot(THREE);
  const geometries = new Set();
  let meshes = 0;
  robot.traverse(object => {
    if (!object.isMesh) return;
    meshes += 1;
    geometries.add(object.geometry);
  });
  assert.ok(geometries.size < meshes);
  for (const geometry of geometries) geometry.dispose();
  for (const geometry of geometries) geometry.dispose();
  for (const material of materials) material.dispose();
});

test('every material on the mascot is in the dispose list', () => {
  const { robot, materials } = buildMascot(THREE);
  const used = new Set();
  robot.traverse(object => {
    if (!object.isMesh) return;
    const list = Array.isArray(object.material) ? object.material : [object.material];
    list.forEach(material => used.add(material));
  });
  for (const material of used) assert.ok(materials.includes(material));
  assert.equal(new Set(materials).size, materials.length);
});
