import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { relative, resolve } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

test('shared UI depends only on local components and the standalone SVG paths', () => {
  const ui = fileURLToPath(new URL('../src/ui/', import.meta.url));
  const marks = resolve(ui, '../../browser-extension/providers/marks.js');
  for (const file of [...readdirSync(ui, { recursive: true }), marks]) {
    if (!/\.[cm]?[jt]sx?$/.test(file)) continue;
    const path = resolve(ui, file);
    const source = readFileSync(path, 'utf8');
    for (const { fileName } of ts.preProcessFile(source, true, true).importedFiles) {
      const target = resolve(path, '..', fileName);
      assert.ok(target === marks || (fileName.startsWith('.') && !relative(ui, target).startsWith('..')),
        `${file} imports ${fileName}`);
    }
  }
});
