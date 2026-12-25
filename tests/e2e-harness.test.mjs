import test from 'node:test';
import assert from 'node:assert/strict';
import { readSource } from './_source.mjs';

test('package.json names the E2E scripts', () => {
  const pkg = JSON.parse(readSource(new URL('../package.json', import.meta.url)));
  assert.equal(pkg.scripts['test:e2e:chrome'], 'pnpm build:extension && node tests/e2e/chrome.mjs');
  assert.equal(pkg.scripts['test:e2e:os'], 'node tests/e2e/os.mjs');
  assert.equal(pkg.scripts['test:e2e'], 'pnpm test:e2e:os && pnpm test:e2e:chrome');
  assert.equal(pkg.scripts.test.includes('tests/e2e'), false, 'ordinary pnpm test must not run the E2E suites');
});

test('the E2E workflow stays off CI Gate and names both suites', () => {
  const e2e = readSource(new URL('../.github/workflows/e2e.yml', import.meta.url));
  const ci = readSource(new URL('../.github/workflows/ci.yml', import.meta.url));
  assert.match(e2e, /workflow_dispatch/);
  assert.match(e2e, /ORBITER_E2E_OS/);
  assert.match(e2e, /test:e2e:chrome/);
  assert.doesNotMatch(ci, /test:e2e/);
  assert.match(ci, /name: CI Gate/);
});

test('the Windows E2E suite is gated and the Chrome suite pairs through /pair and /proof', () => {
  const os = readSource(new URL('../src-tauri/src/os/windows/e2e.rs', import.meta.url));
  const chrome = readSource(new URL('./e2e/chrome.mjs', import.meta.url));
  const companion = readSource(new URL('./e2e/companion.mjs', import.meta.url));
  const docs = readSource(new URL('../docs/e2e.md', import.meta.url));
  assert.match(os, /ORBITER_E2E_OS/);
  assert.match(os, /ApplicationFrameHost/);
  assert.match(chrome, /panel\.html/);
  assert.match(chrome, /\/pair/);
  assert.match(companion, /\/proof\?nonce=/);
  assert.match(companion, /orbiter-workspace-proof/);
  assert.match(docs, /pnpm test:e2e:chrome/);
  assert.match(docs, /ORBITER_E2E_OS=1/);
});

test('source reads used by E2E wiring accept a CRLF checkout', () => {
  const unix = readSource(new URL('../docs/e2e.md', import.meta.url));
  const windows = unix.replace(/\n/g, '\r\n');
  assert.equal(windows.replace(/\r\n/g, '\n'), unix);
  assert.match(windows.replace(/\r\n/g, '\n'), /^# End-to-end harness$/m);
});
