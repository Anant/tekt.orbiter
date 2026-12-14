import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { MOUNTED_ROBOT, generations } from '../src/robots/generations.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const src = join(root, 'src');

async function sourceFiles(dir) {
  const found = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === 'cast') continue;
      found.push(...await sourceFiles(path));
    } else if (/\.(tsx|ts|mjs|js|css)$/.test(entry.name)) found.push(path);
  }
  return found;
}

test('the button still mounts the early mascot', () => {
  assert.equal(MOUNTED_ROBOT, 'early');
  assert.equal(generations.early.module, '../Robot.tsx');
  assert.equal(generations.cast.mounted, false);
});

test('the cast meshes are not imported, so they stay out of the robot chunk', async () => {
  const files = await sourceFiles(src);
  const hits = [];
  for (const path of files) {
    const text = await readFile(path, 'utf8');
    if (text.includes('.glb') || text.includes('robots/cast') || text.includes("from './robots") || text.includes('from "./robots')) {
      hits.push(path.slice(src.length + 1));
    }
  }
  assert.deepEqual(hits, []);
});

test('the original can is still the eight-lens robot', async () => {
  const text = await readFile(join(src, 'robots/original.tsx'), 'utf8');
  assert.match(text, /function OriginalRobot/);
  assert.match(text, /for \(let i=0;i<8;i\+\+\)/);
  assert.doesNotMatch(text, /buildMascot/);
});

test('cast ships s, m, l and xl glb files, unused and growing', async () => {
  const manifest = JSON.parse(await readFile(join(src, 'robots/cast/manifest.json'), 'utf8'));
  assert.equal(manifest.mounted, false);
  assert.deepEqual(manifest.sizes.map(size => size.id), ['s', 'm', 'l', 'xl']);
  let previous = 0;
  for (const size of manifest.sizes) {
    const bytes = await readFile(join(src, 'robots/cast', size.file));
    assert.equal(bytes.subarray(0, 4).toString('utf8'), 'glTF', size.id);
    assert.equal(bytes.length, size.bytes, size.id);
    assert.ok(bytes.length > previous, `${size.id} is not larger than the size below it`);
    previous = bytes.length;
  }
});
