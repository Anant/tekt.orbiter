import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { emptyData, sanitizeData } from '../src/storage.ts';

test('insertDraft defaults to off in emptyData and sanitizeData', () => {
  assert.equal(emptyData.settings.insertDraft, false);
  assert.equal(sanitizeData({}).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: {} }).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: { insertDraft: 'true' } }).settings.insertDraft, false);
  assert.equal(sanitizeData({ settings: { insertDraft: true } }).settings.insertDraft, true);
});

test('updateChannel is kept only when it is Stable or Dev', () => {
  assert.equal(sanitizeData({ settings: {} }).settings.updateChannel, undefined);
  assert.equal(sanitizeData({ settings: { updateChannel: 'dev' } }).settings.updateChannel, 'dev');
  assert.equal(sanitizeData({ settings: { updateChannel: 'stable' } }).settings.updateChannel, 'stable');
  assert.equal(sanitizeData({ settings: { updateChannel: 'nightly' } }).settings.updateChannel, undefined);
});

test('Preferences selects set color-scheme: dark and explicit option colors for WebKitGTK', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  assert.match(css, /\.pill-place select,\.choice-row select[^{]*\{[^}]*color-scheme:\s*dark/);
  assert.match(css, /\.pill-place select option,\.choice-row select option\{[^}]*background:#[0-9a-f]+;[^}]*color:#[0-9a-f]+/i);
});

test('footer Settings link has at least a 32x24 hit target and toasts sit above the footer', () => {
  const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
  const buttonRule = css.match(/\.panel-footer button\{[^}]*min-width:(\d+)px;[^}]*min-height:(\d+)px/);
  assert.ok(buttonRule, 'expected explicit min-width and min-height on .panel-footer button');
  assert.ok(Number(buttonRule[1]) >= 32, `min-width ${buttonRule[1]} < 32`);
  assert.ok(Number(buttonRule[2]) >= 24, `min-height ${buttonRule[2]} < 24`);
  assert.match(css, /\.panel-footer button:focus-visible\{[^}]*outline:/);
  assert.match(css, /\.toast-stack\{[^}]*pointer-events:none/);
  assert.match(css, /\.toast-stack \.toast\{[^}]*pointer-events:auto/);

  const app = readFileSync(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const toastsAt = app.indexOf('<div className="panel-toasts">');
  const footerAt = app.indexOf('<footer className="panel-footer">');
  assert.ok(toastsAt > 0 && footerAt > toastsAt, 'panel toasts must render above the panel footer');
});
