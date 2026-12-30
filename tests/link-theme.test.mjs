import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';

const TOKENS = [
  '--ol-bg', '--ol-surface', '--ol-surface-2', '--ol-text', '--ol-muted', '--ol-border',
  '--ol-accent', '--ol-accent-text', '--ol-focus', '--ol-danger', '--ol-radius', '--ol-radius-sm',
  '--ol-space-1', '--ol-space-2', '--ol-space-3', '--ol-space-4', '--ol-font', '--ol-font-size',
  '--ol-font-size-sm',
];

function block(css, pattern, label) {
  const match = css.match(pattern);
  assert.ok(match, `${label} is missing from theme.css`);
  return match[0];
}

function definesEveryToken(source, label) {
  for (const name of TOKENS) assert.match(source, new RegExp(`${name}\\s*:`), `${label} is missing ${name}`);
}

function hex(source, name) {
  const match = source.match(new RegExp(`${name}:\\s*(#[0-9a-fA-F]{6})`));
  assert.ok(match, `${name} is not a hex colour`);
  return match[1];
}

function channel(value) {
  const c = value / 255;
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

function luminance(colour) {
  const n = colour.slice(1);
  const r = channel(parseInt(n.slice(0, 2), 16));
  const g = channel(parseInt(n.slice(2, 4), 16));
  const b = channel(parseInt(n.slice(4, 6), 16));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

function assertAa(source, label) {
  const bg = hex(source, '--ol-bg');
  const surface = hex(source, '--ol-surface');
  const text = hex(source, '--ol-text');
  const muted = hex(source, '--ol-muted');
  const accent = hex(source, '--ol-accent');
  const accentText = hex(source, '--ol-accent-text');
  for (const [fg, ground, pair] of [
    [text, bg, 'text on bg'], [text, surface, 'text on surface'],
    [muted, bg, 'muted on bg'], [muted, surface, 'muted on surface'],
    [accentText, accent, 'accent-text on accent'],
  ]) {
    const ratio = contrast(fg, ground);
    assert.ok(ratio >= 4.5, `${label} ${pair} is ${ratio.toFixed(2)}:1`);
  }
}

test('theme.css defines every token in light, dark, and data-theme overrides', () => {
  const css = readSource('browser-extension/theme.css');
  const light = block(css, /^:root \{[\s\S]*?\n\}/m, 'light :root');
  const dark = block(css, /@media \(prefers-color-scheme: dark\) \{\s*:root \{[\s\S]*?\n {2}\}\n\}/, 'dark media');
  const forcedLight = block(css, /:root\[data-theme=light\] \{[\s\S]*?\n\}/, 'data-theme=light');
  const forcedDark = block(css, /:root\[data-theme=dark\] \{[\s\S]*?\n\}/, 'data-theme=dark');
  definesEveryToken(light, 'light');
  definesEveryToken(dark, 'dark');
  definesEveryToken(forcedLight, 'data-theme=light');
  definesEveryToken(forcedDark, 'data-theme=dark');
  const names = [...css.matchAll(/--ol-[a-z0-9-]+/g)].map(match => match[0]);
  assert.deepEqual([...new Set(names)].sort(), [...TOKENS].sort());
  assertAa(light, 'light');
  assertAa(dark, 'dark');
  assertAa(forcedLight, 'data-theme=light');
  assertAa(forcedDark, 'data-theme=dark');
});

test('panel, popup and search load theme.css before their own CSS', () => {
  for (const [page, own] of [
    ['browser-extension/panel.html', 'popup.css'],
    ['browser-extension/popup.html', 'popup.css'],
    ['browser-extension/search.html', 'search.css'],
  ]) {
    const html = readSource(page);
    const theme = html.indexOf('href="theme.css"');
    const next = html.indexOf(`href="${own}"`);
    assert.ok(theme >= 0, `${page} does not link theme.css`);
    assert.ok(next > theme, `${page} does not load theme.css before ${own}`);
  }
  // The rail still paints dark surfaces. Light --ol-text on those surfaces is unreadable.
  assert.doesNotMatch(readSource('browser-extension/panel.css'), /body\.rail \{[^}]*--ol-text/);
});
