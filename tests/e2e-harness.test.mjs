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

test('the harness names the live workspace Tauri uses on each OS', async () => {
  const { liveWorkspace } = await import('./e2e/companion.mjs');
  const { join } = await import('node:path');
  assert.equal(liveWorkspace({ platform: 'win32', env: { APPDATA: 'C:\Users\a\AppData\Roaming' }, home: 'C:\Users\a' }), join('C:\Users\a\AppData\Roaming', 'md.tekt.orbit'));
  assert.equal(liveWorkspace({ platform: 'darwin', env: {}, home: '/Users/a' }), join('/Users/a', 'Library', 'Application Support', 'md.tekt.orbit'));
  assert.equal(liveWorkspace({ platform: 'linux', env: {}, home: '/home/a' }), join('/home/a', '.local', 'share', 'md.tekt.orbit'));
  assert.equal(liveWorkspace({ platform: 'linux', env: { XDG_DATA_HOME: '/x' }, home: '/home/a' }), join('/x', 'md.tekt.orbit'));
});

test('the throwaway workspace is marked, and one inside the live workspace is refused by path', async () => {
  const { E2E_MARKER, UnsafeWorkspace, throwawayWorkspace } = await import('./e2e/companion.mjs');
  const { existsSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const dir = throwawayWorkspace(join(tmpdir(), 'no-such-live-orbiter', 'md.tekt.orbit'));
  try {
    assert.ok(existsSync(join(dir, E2E_MARKER)));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  assert.throws(() => throwawayWorkspace(tmpdir()), error => error instanceof UnsafeWorkspace && error.message.includes(tmpdir()));
});

test('the harness pairs only with an orbit that wrote back the folder it was given', async () => {
  const { E2E_READY, UnsafeWorkspace, readReady } = await import('./e2e/companion.mjs');
  const { mkdtempSync, rmSync, writeFileSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const data = mkdtempSync(join(tmpdir(), 'orbiter-e2e-test-'));
  const other = mkdtempSync(join(tmpdir(), 'orbiter-e2e-other-'));
  try {
    assert.equal(readReady(data), null);
    writeFileSync(join(data, E2E_READY), JSON.stringify({ workspace: other, companion: 41479, api: 41489 }));
    assert.throws(() => readReady(data), error => error instanceof UnsafeWorkspace && error.message.includes(other));
    writeFileSync(join(data, E2E_READY), JSON.stringify({ workspace: data, companion: 41479, api: 41489 }));
    assert.deepEqual(readReady(data), { workspace: data, companion: 41479, api: 41489 });
  } finally {
    rmSync(data, { recursive: true, force: true });
    rmSync(other, { recursive: true, force: true });
  }
});

test('a change to the live index fails the run and names it', async () => {
  const { UnsafeWorkspace, assertUntouched, fingerprint } = await import('./e2e/companion.mjs');
  const { mkdtempSync, rmSync, writeFileSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const live = mkdtempSync(join(tmpdir(), 'orbiter-e2e-live-'));
  try {
    const before = fingerprint(live);
    assertUntouched(live, before);
    writeFileSync(join(live, 'orbit.sqlite'), 'synthetic chat');
    assert.throws(() => assertUntouched(live, before), error => error instanceof UnsafeWorkspace && error.message.includes(live));
  } finally {
    rmSync(live, { recursive: true, force: true });
  }
});

test('a running Orbiter stops the harness instead of being paired with', async () => {
  const { UnsafeWorkspace, refuseRunningOrbiter } = await import('./e2e/companion.mjs');
  const none = { findCompanion: async () => null, findWorkspace: async () => null };
  await refuseRunningOrbiter('/live/md.tekt.orbit', none);
  const running = { findCompanion: async () => 41479, findWorkspace: async () => 41489 };
  await assert.rejects(
    refuseRunningOrbiter('/live/md.tekt.orbit', running),
    error => error instanceof UnsafeWorkspace && /41479/.test(error.message) && error.message.includes('/live/md.tekt.orbit'),
  );
});

test('a refusal to touch a real workspace never falls back to the stand-in', () => {
  const companion = readSource(new URL('./e2e/companion.mjs', import.meta.url));
  assert.match(companion, /error instanceof UnsafeWorkspace \|\| process\.env\.ORBITER_E2E_REQUIRE_BINARY/);
  assert.doesNotMatch(companion, /APPDATA: data|XDG_DATA_HOME: data/);
});
